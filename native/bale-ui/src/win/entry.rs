//! Text entry through Windows.UI.Text.Core: the on-screen keyboard, a USB keyboard and input methods all edit the
//! fields here, and the Search page draws what they hold.
//!
//! The state is apart from the page (`home`), because the system calls back in the middle of a call the page makes,
//! such as entering a field. Nothing here calls the system while the state is borrowed.

use std::cell::RefCell;
use std::ops::Range;
use std::thread;
use std::time::{Duration, Instant};

use windows::Foundation::{Rect, TypedEventHandler};
use windows::UI::Core::CoreWindow;
use windows::UI::Text::Core::{
    CoreTextEditContext, CoreTextFormatUpdatingReason, CoreTextFormatUpdatingResult,
    CoreTextInputPaneDisplayPolicy, CoreTextInputScope, CoreTextRange,
    CoreTextSelectionUpdatingResult, CoreTextServicesManager, CoreTextTextUpdatingResult,
};
use windows::UI::ViewManagement::Core::CoreInputView;
use windows::UI::ViewManagement::{InputPane, InputPaneVisibilityEventArgs};
use windows::Win32::Graphics::DirectWrite::IDWriteTextLayout;
use windows_core::{HSTRING, Ref, Result};

use super::gfx::text_x;
use super::home::{self, HomeView};
use super::system::UiThread;
use crate::edit::{Change, Edit, right_to_left};
use crate::log;

/// The Search page's two fields.
pub const FIELDS: usize = 2;
pub const SEARCH: usize = 0;
pub const PASSWORD: usize = 1;

/// The button that closed the keyboard can reach the page after it: this long it doesn't also mean Back.
const BACK_GUARD: Duration = Duration::from_millis(400);
/// How long a keyboard that said it would show gets before the other way is tried.
const SHOW_WAIT: Duration = Duration::from_millis(1000);

/// Where a field is drawn, in window pixels.
#[derive(Clone)]
pub struct Placed {
    pub field: Rect,
    /// The laid out text and where its left edge is, scrolled.
    pub text: Option<IDWriteTextLayout>,
    pub left: f32,
    pub top: f32,
    pub line: f32,
}

#[derive(Default)]
struct State {
    ui: Option<UiThread>,
    contexts: Vec<CoreTextEditContext>,
    pane: Option<InputPane>,
    edits: [Edit; FIELDS],
    /// What an input method marks as the part being converted.
    target: Option<Range<usize>>,
    placed: [Option<Placed>; FIELDS],
    active: Option<usize>,
    /// The text services have been told the active field has focus.
    entered: bool,
    keyboard: bool,
    occluded: Rect,
    hidden_at: Option<Instant>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}

fn state<R>(work: impl FnOnce(&mut State) -> R) -> R {
    STATE.with_borrow_mut(work)
}

/// The fields as the page draws them and the debug server reports them.
#[derive(Clone, Debug)]
pub struct Fields {
    pub active: Option<usize>,
    /// The search text.
    pub text: String,
    /// The password itself stays here; only its length leaves.
    pub password_length: usize,
    pub selections: [Range<usize>; FIELDS],
    pub carets: [usize; FIELDS],
    pub composition: Option<Range<usize>>,
    pub target: Option<Range<usize>>,
    pub keyboard: bool,
    /// What the keyboard covers, in window pixels.
    pub occluded: Rect,
}

pub fn fields() -> Fields {
    state(|s| Fields {
        active: s.active,
        text: s.edits[SEARCH].text().to_owned(),
        password_length: s.edits[PASSWORD].len(),
        selections: [s.edits[0].selection(), s.edits[1].selection()],
        carets: [s.edits[0].caret(), s.edits[1].caret()],
        composition: s.active.and_then(|field| s.edits[field].composition()),
        target: s.target.clone(),
        keyboard: s.keyboard,
        occluded: s.occluded,
    })
}

impl Fields {
    /// What field `field` shows: a password is dots, one for each unit so that positions stay the same.
    pub fn shown(&self, field: usize) -> String {
        if field == PASSWORD {
            dots(self.password_length)
        } else {
            self.text.clone()
        }
    }
}

fn dots(length: usize) -> String {
    "•".repeat(length)
}

/// Where the page drew a field, for the keyboard and the input method's window.
pub fn set_placed(field: usize, placed: Placed) {
    state(|s| s.placed[field] = Some(placed));
}

/// The page has drawn the fields: the text services ask again where things are.
pub fn layout_changed() {
    let context = state(|s| {
        let field = s.active.filter(|_| s.entered)?;
        s.contexts.get(field).cloned()
    });
    if let Some(context) = context {
        report("layout notice", context.NotifyLayoutChanged());
    }
}

/// Connects the fields to the system, once. A part that fails is logged; keys still work without it.
pub fn open(ui: &UiThread) {
    if state(|s| s.ui.is_some()) {
        return;
    }
    state(|s| s.ui = Some(ui.clone()));
    match [SEARCH, PASSWORD].map(context).into_iter().collect() {
        Ok(contexts) => state(|s| s.contexts = contexts),
        Err(error) => log::write(&format!("no text services: {error}")),
    }
    match pane(ui) {
        Ok(pane) => state(|s| s.pane = Some(pane)),
        Err(error) => log::write(&format!("no input pane: {error}")),
    }
}

fn pane(ui: &UiThread) -> Result<InputPane> {
    let pane = InputPane::GetForCurrentView()?;
    let on_ui = ui.clone();
    pane.Showing(&TypedEventHandler::new(
        move |_, args: Ref<InputPaneVisibilityEventArgs>| {
            let args = args.ok()?;
            let occluded = args.OccludedRect()?;
            // The page keeps its own field in view.
            args.SetEnsuredFocusedElementInView(true)?;
            log::write(&format!("keyboard showing: {occluded:?}"));
            keyboard_changed(true, occluded, &on_ui);
            Ok(())
        },
    ))?;
    let on_ui = ui.clone();
    pane.Hiding(&TypedEventHandler::new(
        move |_, args: Ref<InputPaneVisibilityEventArgs>| {
            args.ok()?.SetEnsuredFocusedElementInView(true)?;
            log::write("keyboard hiding");
            keyboard_changed(false, Rect::default(), &on_ui);
            Ok(())
        },
    ))?;
    Ok(pane)
}

fn keyboard_changed(shown: bool, occluded: Rect, ui: &UiThread) {
    state(|s| {
        if s.keyboard && !shown {
            s.hidden_at = Some(Instant::now());
        }
        s.keyboard = shown;
        s.occluded = occluded;
    });
    refresh(ui);
}

/// Has the page draw the fields again, when the current call is over.
fn refresh(ui: &UiThread) {
    ui.post(|| {
        home::with("text", HomeView::show_fields);
    });
}

fn refresh_later() {
    if let Some(ui) = state(|s| s.ui.clone()) {
        refresh(&ui);
    }
}

fn range(range: Range<usize>) -> CoreTextRange {
    CoreTextRange {
        StartCaretPosition: range.start as i32,
        EndCaretPosition: range.end as i32,
    }
}

fn units(range: CoreTextRange) -> Range<usize> {
    let start = range.StartCaretPosition.max(0) as usize;
    start..(range.EndCaretPosition.max(0) as usize).max(start)
}

fn context(field: usize) -> Result<CoreTextEditContext> {
    let context = CoreTextServicesManager::GetForCurrentView()?.CreateEditContext()?;
    // Manual: the keyboard shows on Select, not whenever focus passes over the field.
    context.SetInputPaneDisplayPolicy(CoreTextInputPaneDisplayPolicy::Manual)?;
    context.SetInputScope(if field == PASSWORD {
        CoreTextInputScope::Password
    } else {
        CoreTextInputScope::Search
    })?;
    context.TextRequested(&TypedEventHandler::<
        _,
        windows::UI::Text::Core::CoreTextTextRequestedEventArgs,
    >::new(move |_, args| {
        let request = args.ok()?.Request()?;
        let wanted = units(request.Range()?);
        let text = state(|s| {
            let text = s.edits[field].slice(wanted);
            if field == PASSWORD {
                dots(text.encode_utf16().count())
            } else {
                text.to_owned()
            }
        });
        request.SetText(&HSTRING::from(text))
    }))?;
    context.SelectionRequested(&TypedEventHandler::<
        _,
        windows::UI::Text::Core::CoreTextSelectionRequestedEventArgs,
    >::new(move |_, args| {
        let selection = state(|s| s.edits[field].selection());
        args.ok()?.Request()?.SetSelection(range(selection))
    }))?;
    context.TextUpdating(&TypedEventHandler::<
        _,
        windows::UI::Text::Core::CoreTextTextUpdatingEventArgs,
    >::new(move |_, args| {
        let args = args.ok()?;
        let text = args.Text()?.to_string_lossy();
        let old = units(args.Range()?);
        let selection = units(args.NewSelection()?);
        // A line end is the keyboard's done key, if it comes as text. Nothing with a control character goes in as it
        // is: the text services would believe it was there.
        if text.contains(char::is_control) {
            args.SetResult(CoreTextTextUpdatingResult::Failed)?;
            if text.contains(['\r', '\n'])
                && let Some(ui) = state(|s| s.ui.clone())
            {
                ui.post(move || {
                    changed(|edit| edit.replace(old, &text));
                    submit();
                });
            }
            return Ok(());
        }
        let taken = state(|s| {
            let taken = s.edits[field].replace(old, &text).is_some();
            if taken {
                s.edits[field].select(selection);
            }
            taken
        });
        args.SetResult(if taken {
            CoreTextTextUpdatingResult::Succeeded
        } else {
            CoreTextTextUpdatingResult::Failed
        })?;
        refresh_later();
        Ok(())
    }))?;
    context.SelectionUpdating(&TypedEventHandler::<
        _,
        windows::UI::Text::Core::CoreTextSelectionUpdatingEventArgs,
    >::new(move |_, args| {
        let args = args.ok()?;
        let selection = units(args.Selection()?);
        state(|s| s.edits[field].select(selection));
        args.SetResult(CoreTextSelectionUpdatingResult::Succeeded)?;
        refresh_later();
        Ok(())
    }))?;
    context.FormatUpdating(&TypedEventHandler::<
        _,
        windows::UI::Text::Core::CoreTextFormatUpdatingEventArgs,
    >::new(|_, args| {
        let args = args.ok()?;
        let reason = args.Reason()?;
        if reason == CoreTextFormatUpdatingReason::CompositionTargetConverted
            || reason == CoreTextFormatUpdatingReason::CompositionTargetUnconverted
        {
            let target = units(args.Range()?);
            state(|s| s.target = Some(target));
        }
        args.SetResult(CoreTextFormatUpdatingResult::Succeeded)?;
        refresh_later();
        Ok(())
    }))?;
    context.CompositionStarted(&TypedEventHandler::new(move |_, _| {
        state(|s| {
            s.edits[field].begin_composition();
            s.target = None;
        });
        Ok(())
    }))?;
    context.CompositionCompleted(&TypedEventHandler::new(move |_, _| {
        end_composition(field);
        Ok(())
    }))?;
    context.LayoutRequested(&TypedEventHandler::<
        _,
        windows::UI::Text::Core::CoreTextLayoutRequestedEventArgs,
    >::new(move |_, args| {
        let request = args.ok()?.Request()?;
        let wanted = units(request.Range()?);
        let Some(placed) = state(|s| s.placed[field].clone()) else {
            return Ok(());
        };
        // The text services want the screen's coordinates; layout scaling is off, so a unit is a pixel.
        let window = CoreWindow::GetForCurrentThread()?.Bounds()?;
        let x = |at| placed.text.as_ref().map_or(0.0, |text| text_x(text, at));
        let (from, to) = (x(wanted.start), x(wanted.end));
        let bounds = request.LayoutBounds()?;
        bounds.SetTextBounds(Rect {
            X: window.X + placed.left + from.min(to),
            Y: window.Y + placed.top,
            Width: (to - from).abs(),
            Height: placed.line,
        })?;
        bounds.SetControlBounds(Rect {
            X: window.X + placed.field.X,
            Y: window.Y + placed.field.Y,
            ..placed.field
        })
    }))?;
    context.FocusRemoved(&TypedEventHandler::new(move |_, _| {
        log::write("the system took the field's focus");
        state(|s| s.entered = false);
        end_composition(field);
        Ok(())
    }))?;
    Ok(context)
}

fn end_composition(field: usize) {
    state(|s| {
        s.edits[field].end_composition();
        s.target = None;
    });
    refresh_later();
}

fn report(what: &str, result: Result<()>) {
    if let Err(error) = result {
        log::write(&format!("{what} failed: {error}"));
    }
}

/// Moves typing to `field`, or ends it.
pub fn focus(field: Option<usize>) {
    if state(|s| s.active) == field {
        return;
    }
    set_entered(false);
    hide_keyboard();
    state(|s| {
        s.active = field;
        s.target = None;
        s.edits.iter_mut().for_each(Edit::end_composition);
    });
    set_entered(true);
}

/// The window came to the front or left it. Leaving changes nothing here: the on-screen keyboard may be what came to
/// the front, and leaving the field would close it. The system takes the field's focus itself when it must.
pub fn window_active(active: bool) {
    log::write(if active {
        "window active"
    } else {
        "window not active"
    });
    if active {
        set_entered(true);
    }
}

fn set_entered(enter: bool) {
    let context = state(|s| {
        let field = s.active?;
        if s.entered == enter {
            return None;
        }
        s.entered = enter;
        s.contexts.get(field).cloned()
    });
    if let Some(context) = context {
        let notified = if enter {
            context.NotifyFocusEnter()
        } else {
            context.NotifyFocusLeave()
        };
        report("focus notice", notified);
    }
}

/// Shows the on-screen keyboard for the active field.
pub fn show_keyboard() {
    set_entered(true);
    let pane = state(|s| s.pane.clone());
    let shown = pane.map(|pane| pane.TryShow());
    log::write(&format!("InputPane.TryShow: {shown:?}"));
    if !matches!(shown, Some(Ok(true))) {
        show_core_keyboard();
        return;
    }
    // It may say yes and show nothing.
    let Some(ui) = state(|s| s.ui.clone()) else {
        return;
    };
    thread::spawn(move || {
        thread::sleep(SHOW_WAIT);
        ui.post(|| {
            let showing = state(|s| {
                s.keyboard
                    || s.active.is_none()
                    || s.hidden_at.is_some_and(|at| at.elapsed() < SHOW_WAIT)
            });
            if !showing {
                log::write("no keyboard yet");
                show_core_keyboard();
            }
        });
    });
}

fn show_core_keyboard() {
    let shown = CoreInputView::GetForCurrentView().and_then(|view| view.TryShow());
    log::write(&format!("CoreInputView.TryShow: {shown:?}"));
}

pub fn hide_keyboard() {
    let pane = state(|s| if s.keyboard { s.pane.clone() } else { None });
    if let Some(pane) = pane {
        let hidden = pane.TryHide();
        log::write(&format!("InputPane.TryHide: {hidden:?}"));
    }
}

/// The keyboard's done key.
fn submit() {
    let what = state(|s| match s.active {
        Some(SEARCH) => format!("search for {:?}", s.edits[SEARCH].text()),
        Some(_) => format!("a password of {} units", s.edits[PASSWORD].len()),
        None => String::new(),
    });
    log::write(&format!("submitted: {what}"));
    hide_keyboard();
    refresh_later();
}

/// Types `text` into the active field. False when there is none, or no room.
pub fn type_text(text: &str) -> bool {
    changed(|edit| edit.insert(text))
}

/// Replaces all of the active field's text.
pub fn set_text(text: &str) -> bool {
    changed(|edit| edit.replace(0..edit.len(), text))
}

/// Runs an edit on the active field, and tells the text services what came of it.
fn changed(work: impl FnOnce(&mut Edit) -> Option<Change>) -> bool {
    let done = state(|s| {
        let field = s.active?;
        let change = work(&mut s.edits[field])?;
        Some((
            change,
            s.edits[field].selection(),
            s.contexts.get(field).cloned(),
        ))
    });
    let Some((change, selection, context)) = done else {
        return false;
    };
    if let Some(context) = context {
        let notified =
            context.NotifyTextChanged(range(change.range), change.length as i32, range(selection));
        report("text notice", notified);
    }
    true
}

fn moved(work: impl FnOnce(&mut Edit) -> bool) {
    let done = state(|s| {
        let field = s.active?;
        work(&mut s.edits[field])
            .then(|| (s.edits[field].selection(), s.contexts.get(field).cloned()))
    });
    if let Some((selection, Some(context))) = done {
        report(
            "selection notice",
            context.NotifySelectionChanged(range(selection)),
        );
    }
}

/// What a key did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// Not the field's: the page's.
    NotText,
    /// The field's, with nothing to draw.
    Taken,
    /// The text or the caret changed.
    Edited,
}

/// Gives a virtual key to the active field. Letters are not among them: those come as text.
pub fn key(key: i32, shift: bool, repeat: bool) -> Key {
    let Some((field, keyboard, just_hidden)) = state(|s| {
        let just_hidden = s.hidden_at.is_some_and(|at| at.elapsed() < BACK_GUARD);
        Some((s.active?, s.keyboard, just_hidden))
    }) else {
        return Key::NotText;
    };
    let gamepad = (195..=218).contains(&key);
    match key {
        // Enter or A.
        13 if keyboard => submit(),
        195 if keyboard => {}
        13 | 195 => {
            if !repeat {
                show_keyboard();
            }
        }
        // Escape or B.
        27 | 196 if keyboard => hide_keyboard(),
        27 | 196 if just_hidden => {}
        // The on-screen keyboard has the gamepad.
        _ if keyboard && gamepad => {}
        // Up and Down, from a USB keyboard beside it.
        38 | 40 if keyboard => {}
        8 | 46 => {
            changed(|edit| edit.delete(key == 46));
            return Key::Edited;
        }
        35 | 36 => {
            moved(|edit| edit.jump(key == 35, shift));
            return Key::Edited;
        }
        37 | 39 | 205 | 206 | 213 | 214 => {
            let right = matches!(key, 39 | 206 | 213);
            let reversed = field == SEARCH && state(|s| right_to_left(s.edits[SEARCH].text()));
            moved(|edit| edit.step(right != reversed, shift));
            return Key::Edited;
        }
        _ => return Key::NotText,
    }
    Key::Taken
}
