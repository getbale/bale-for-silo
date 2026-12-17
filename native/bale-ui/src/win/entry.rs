//! Text entry through Windows.UI.Text.Core: the on-screen keyboard, a USB keyboard and input methods all edit the
//! fields here, and whichever page holds them draws what they hold ([`super::fields`] for the host's pages).
//!
//! A page defines its fields ([`define`]), each with an id the host knows it by; one of them at a time is active
//! ([`focus`]) and gets the text services' focus. The host hears about changes through [`Notice`]s, always posted to
//! the UI thread after the call that caused them.
//!
//! The state is apart from the pages, because the system calls back in the middle of a call a page makes, such as
//! entering a field. Nothing here calls the system, a page or the host while the state is borrowed.

use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;
use std::thread;
use std::time::{Duration, Instant};

use windows::Foundation::{Rect, TypedEventHandler};
use windows::System::VirtualKey;
use windows::UI::Core::{CoreVirtualKeyStates, CoreWindow};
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
use super::system::UiThread;
use crate::edit::{Change, Edit, right_to_left};
use crate::log;

/// The button that closed the keyboard can reach the page after it: this long it doesn't also mean Back.
const BACK_GUARD: Duration = Duration::from_millis(400);
/// How long a keyboard that said it would show gets before the other way is tried.
const SHOW_WAIT: Duration = Duration::from_millis(1000);

/// What kind of text a field takes: the on-screen keyboard's layout (XAML's `InputScope`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Scope {
    #[default]
    Text,
    Search,
    Url,
    /// A person's name or a username (XAML `PersonalFullName`).
    Name,
    Number,
    Password,
}

impl Scope {
    pub fn parse(name: &str) -> Self {
        match name {
            "search" => Self::Search,
            "url" => Self::Url,
            "name" => Self::Name,
            "number" => Self::Number,
            "password" => Self::Password,
            _ => Self::Text,
        }
    }

    fn system(self) -> CoreTextInputScope {
        match self {
            Self::Text => CoreTextInputScope::Default,
            Self::Search => CoreTextInputScope::Search,
            Self::Url => CoreTextInputScope::Url,
            Self::Name => CoreTextInputScope::PersonalFullName,
            Self::Number => CoreTextInputScope::Number,
            Self::Password => CoreTextInputScope::Password,
        }
    }
}

/// When Left and Right move the caret; otherwise they are the page's.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Caret {
    /// Always, but at the text's edge (Search: Right at the end goes on to Clear).
    #[default]
    Always,
    /// Only while the on-screen keyboard is up (the sign-in fields: the page moves otherwise).
    WithKeyboard,
}

impl Caret {
    pub fn parse(name: &str) -> Self {
        if name == "keyboard" {
            Self::WithKeyboard
        } else {
            Self::Always
        }
    }
}

/// A field as the host defines it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spec {
    pub id: String,
    pub scope: Scope,
    /// The text shows as dots, and never leaves but to the host.
    pub password: bool,
    /// A password shown as its text (the show-password button).
    pub revealed: bool,
    /// The longest text, in UTF-16 units.
    pub limit: usize,
    pub caret: Caret,
    /// A disabled field takes no text and no keyboard.
    pub enabled: bool,
    /// Select and Enter open the on-screen keyboard (sign-in: not while connecting).
    pub opens: bool,
    /// Keys the field leaves go on to the page (the sign-in pages move their own focus); otherwise the host routes
    /// them (Search).
    pub page_keys: bool,
}

impl Default for Spec {
    fn default() -> Self {
        Self {
            id: String::new(),
            scope: Scope::Text,
            password: false,
            revealed: false,
            limit: crate::edit::LONGEST,
            caret: Caret::Always,
            enabled: true,
            opens: true,
            page_keys: true,
        }
    }
}

/// What the host hears, on the UI thread after the call that caused it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Notice {
    /// The field's text changed: all of it (a password too: the host signs in with it).
    Text { id: String, text: String },
    /// The keyboard's done key, or Enter while it is up.
    Submit { id: String },
    /// The on-screen keyboard showed or hid.
    Keyboard { shown: bool },
}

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

/// The page that holds the fields: how it draws them again and how its host hears.
#[derive(Clone)]
pub struct Hooks {
    pub redraw: Rc<dyn Fn()>,
    pub notify: Rc<dyn Fn(Notice)>,
}

struct Slot {
    /// This slot's own number, which the system's callbacks hold: a page's fields can go while one is on its way.
    key: u64,
    spec: Spec,
    edit: Edit,
    context: Option<CoreTextEditContext>,
    placed: Option<Placed>,
}

#[derive(Default)]
struct State {
    ui: Option<UiThread>,
    pane: Option<InputPane>,
    slots: Vec<Slot>,
    keys: u64,
    /// What an input method marks as the part being converted.
    target: Option<Range<usize>>,
    /// The active slot's key.
    active: Option<u64>,
    /// The text services have been told the active field has focus.
    entered: bool,
    keyboard: bool,
    occluded: Rect,
    hidden_at: Option<Instant>,
    hooks: Option<Hooks>,
    notices: Vec<Notice>,
    posted: bool,
}

impl State {
    fn slot(&self, key: u64) -> Option<&Slot> {
        self.slots.iter().find(|slot| slot.key == key)
    }

    fn slot_mut(&mut self, key: u64) -> Option<&mut Slot> {
        self.slots.iter_mut().find(|slot| slot.key == key)
    }

    fn active_slot(&mut self) -> Option<&mut Slot> {
        let key = self.active?;
        self.slot_mut(key)
    }

    fn by_id(&self, id: &str) -> Option<&Slot> {
        self.slots.iter().find(|slot| slot.spec.id == id)
    }
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}

fn state<R>(work: impl FnOnce(&mut State) -> R) -> R {
    STATE.with_borrow_mut(work)
}

/// A field as a page draws it and the debug server reports it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    pub id: String,
    /// What the field shows: a password is dots (one for each unit, so positions stay the same) unless revealed.
    pub text: String,
    /// The text's length in UTF-16 units.
    pub length: usize,
    pub selection: Range<usize>,
    pub caret: usize,
    pub composition: Option<Range<usize>>,
    pub target: Option<Range<usize>>,
    pub focused: bool,
    pub enabled: bool,
    pub password: bool,
}

/// The fields, in the order the page defined them.
pub fn fields() -> Vec<Shown> {
    state(|s| {
        s.slots
            .iter()
            .map(|slot| {
                let focused = s.active == Some(slot.key);
                Shown {
                    id: slot.spec.id.clone(),
                    text: shown(slot),
                    length: slot.edit.len(),
                    selection: slot.edit.selection(),
                    caret: slot.edit.caret(),
                    composition: slot.edit.composition().filter(|_| focused),
                    target: s.target.clone().filter(|_| focused),
                    focused,
                    enabled: slot.spec.enabled,
                    password: slot.spec.password,
                }
            })
            .collect()
    })
}

fn shown(slot: &Slot) -> String {
    if slot.spec.password && !slot.spec.revealed {
        dots(slot.edit.len())
    } else {
        slot.edit.text().to_owned()
    }
}

fn dots(length: usize) -> String {
    "•".repeat(length)
}

/// The keyboard: whether it is up, and what it covers in window pixels.
pub fn keyboard() -> (bool, Rect) {
    state(|s| (s.keyboard, s.occluded))
}

/// Whether keys the active field leaves go on to the page.
pub fn page_keys() -> bool {
    state(|s| s.active_slot().is_none_or(|slot| slot.spec.page_keys))
}

/// The active field's id.
pub fn active() -> Option<String> {
    state(|s| {
        let key = s.active?;
        s.slot(key).map(|slot| slot.spec.id.clone())
    })
}

/// A field's text, all of it (a password too: for the host only, never a log).
pub fn text(id: &str) -> Option<String> {
    state(|s| s.by_id(id).map(|slot| slot.edit.text().to_owned()))
}

/// Where the page drew a field, for the keyboard and the input method's window.
pub fn set_placed(id: &str, placed: Placed) {
    state(|s| {
        if let Some(slot) = s.slots.iter_mut().find(|slot| slot.spec.id == id) {
            slot.placed = Some(placed);
        }
    });
}

/// The page has drawn the fields: the text services ask again where things are.
pub fn layout_changed() {
    let context = state(|s| {
        s.entered.then_some(())?;
        s.active_slot()?.context.clone()
    });
    if let Some(context) = context {
        report("layout notice", context.NotifyLayoutChanged());
    }
}

/// Connects to the system's keyboard, once for the thread. A part that fails is logged; keys still work without it.
pub fn open(ui: &UiThread) {
    if state(|s| s.ui.is_some()) {
        return;
    }
    state(|s| s.ui = Some(ui.clone()));
    match pane() {
        Ok(pane) => state(|s| s.pane = Some(pane)),
        Err(error) => log::write(&format!("no input pane: {error}")),
    }
}

/// The page that holds the fields from now on, or none (it closed: its fields go too).
pub fn set_hooks(hooks: Option<Hooks>) {
    if hooks.is_none() {
        define(Vec::new());
    }
    state(|s| {
        s.hooks = hooks;
        s.notices.clear();
    });
}

/// The page's fields from now on. A field with an id already there keeps its text and caret; one no longer named
/// goes, and leaves focus if it had it.
pub fn define(specs: Vec<Spec>) {
    let gone = state(|s| {
        s.active
            .and_then(|key| s.slot(key))
            .is_some_and(|slot| !specs.iter().any(|spec| spec.id == slot.spec.id))
    });
    if gone {
        focus(None);
    }
    // Contexts are made and changed outside the borrow: the system may call back.
    let mut made = Vec::new();
    for spec in &specs {
        let existing = state(|s| {
            s.by_id(&spec.id)
                .map(|slot| (slot.key, slot.spec.scope, slot.context.clone()))
        });
        match existing {
            Some((key, scope, context)) => {
                if scope != spec.scope
                    && let Some(context) = context
                {
                    report("input scope", context.SetInputScope(spec.scope.system()));
                }
                made.push((key, None));
            }
            None => {
                let key = state(|s| {
                    s.keys += 1;
                    s.keys
                });
                let context = match context(key, spec.scope) {
                    Ok(context) => Some(context),
                    Err(error) => {
                        log::write(&format!("no text services: {error}"));
                        None
                    }
                };
                made.push((key, Some(context)));
            }
        }
    }
    state(|s| {
        let mut slots = Vec::with_capacity(specs.len());
        for (spec, (key, context)) in specs.into_iter().zip(made) {
            let mut slot = match s.slots.iter().position(|slot| slot.key == key) {
                Some(at) => s.slots.remove(at),
                None => Slot {
                    key,
                    spec: spec.clone(),
                    edit: Edit::default(),
                    context: context.flatten(),
                    placed: None,
                },
            };
            slot.edit.set_limit(spec.limit);
            slot.spec = spec;
            slots.push(slot);
        }
        s.slots = slots;
    });
}

/// Replaces a field's text, as the host has it (a saved username, Clear), with the caret at its end. The host hears
/// nothing back.
pub fn set_text(id: &str, text: &str) -> bool {
    let done = state(|s| {
        let active = s.active;
        let slot = s.slots.iter_mut().find(|slot| slot.spec.id == id)?;
        if slot.edit.text() == text {
            return Some(None);
        }
        let all = 0..slot.edit.len();
        let change = slot.edit.replace(all, text)?;
        let end = slot.edit.len();
        slot.edit.select(end..end);
        let context = slot.context.clone().filter(|_| active == Some(slot.key));
        Some(context.map(|context| (context, change, slot.edit.selection())))
    });
    let Some(done) = done else {
        return false;
    };
    if let Some((context, change, selection)) = done {
        report(
            "text notice",
            context.NotifyTextChanged(range(change.range), change.length as i32, range(selection)),
        );
    }
    refresh_later();
    true
}

fn pane() -> Result<InputPane> {
    let pane = InputPane::GetForCurrentView()?;
    pane.Showing(&TypedEventHandler::new(
        move |_, args: Ref<InputPaneVisibilityEventArgs>| {
            let args = args.ok()?;
            let occluded = args.OccludedRect()?;
            log::write(&format!("keyboard showing: {occluded:?}"));
            keyboard_changed(true, occluded);
            Ok(())
        },
    ))?;
    pane.Hiding(&TypedEventHandler::new(
        move |_, _args: Ref<InputPaneVisibilityEventArgs>| {
            log::write("keyboard hiding");
            keyboard_changed(false, Rect::default());
            Ok(())
        },
    ))?;
    Ok(pane)
}

fn keyboard_changed(shown: bool, occluded: Rect) {
    let changed = state(|s| {
        if s.keyboard && !shown {
            s.hidden_at = Some(Instant::now());
        }
        let changed = s.keyboard != shown;
        s.keyboard = shown;
        s.occluded = occluded;
        changed
    });
    if changed {
        notify(Notice::Keyboard { shown });
    }
    refresh_later();
}

/// Has the page draw the fields again, when the current call is over.
fn refresh_later() {
    if let Some(ui) = state(|s| s.ui.clone()) {
        ui.post(|| {
            if let Some(hooks) = state(|s| s.hooks.clone()) {
                (hooks.redraw)();
            }
        });
    }
}

/// Tells the host, when the current call is over.
fn notify(notice: Notice) {
    let post = state(|s| {
        s.hooks.as_ref()?;
        s.notices.push(notice);
        if s.posted {
            return None;
        }
        s.posted = true;
        s.ui.clone()
    });
    if let Some(ui) = post {
        ui.post(|| {
            let (hooks, notices) = state(|s| {
                s.posted = false;
                (s.hooks.clone(), std::mem::take(&mut s.notices))
            });
            if let Some(hooks) = hooks {
                for notice in notices {
                    (hooks.notify)(notice);
                }
            }
        });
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

fn context(key: u64, scope: Scope) -> Result<CoreTextEditContext> {
    let context = CoreTextServicesManager::GetForCurrentView()?.CreateEditContext()?;
    // Manual: the keyboard shows on Select, not whenever focus passes over the field.
    context.SetInputPaneDisplayPolicy(CoreTextInputPaneDisplayPolicy::Manual)?;
    context.SetInputScope(scope.system())?;
    context.TextRequested(&TypedEventHandler::<
        _,
        windows::UI::Text::Core::CoreTextTextRequestedEventArgs,
    >::new(move |_, args| {
        let request = args.ok()?.Request()?;
        let wanted = units(request.Range()?);
        let text = state(|s| {
            let slot = s.slot(key)?;
            let text = slot.edit.slice(wanted);
            Some(if slot.spec.password {
                dots(text.encode_utf16().count())
            } else {
                text.to_owned()
            })
        });
        request.SetText(&HSTRING::from(text.unwrap_or_default()))
    }))?;
    context.SelectionRequested(&TypedEventHandler::<
        _,
        windows::UI::Text::Core::CoreTextSelectionRequestedEventArgs,
    >::new(move |_, args| {
        let selection = state(|s| s.slot(key).map(|slot| slot.edit.selection()));
        args.ok()?
            .Request()?
            .SetSelection(range(selection.unwrap_or(0..0)))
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
                    changed(key, |edit| edit.replace(old, &text));
                    submit(key);
                });
            }
            return Ok(());
        }
        let taken = state(|s| {
            let slot = s.slot_mut(key).filter(|slot| slot.spec.enabled)?;
            slot.edit.replace(old, &text)?;
            slot.edit.select(selection);
            Some(Notice::Text {
                id: slot.spec.id.clone(),
                text: slot.edit.text().to_owned(),
            })
        });
        args.SetResult(if taken.is_some() {
            CoreTextTextUpdatingResult::Succeeded
        } else {
            CoreTextTextUpdatingResult::Failed
        })?;
        if let Some(notice) = taken {
            notify(notice);
        }
        refresh_later();
        Ok(())
    }))?;
    context.SelectionUpdating(&TypedEventHandler::<
        _,
        windows::UI::Text::Core::CoreTextSelectionUpdatingEventArgs,
    >::new(move |_, args| {
        let args = args.ok()?;
        let selection = units(args.Selection()?);
        state(|s| {
            if let Some(slot) = s.slot_mut(key) {
                slot.edit.select(selection);
            }
        });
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
            if let Some(slot) = s.slot_mut(key) {
                slot.edit.begin_composition();
            }
            s.target = None;
        });
        Ok(())
    }))?;
    context.CompositionCompleted(&TypedEventHandler::new(move |_, _| {
        end_composition(key);
        Ok(())
    }))?;
    context.LayoutRequested(&TypedEventHandler::<
        _,
        windows::UI::Text::Core::CoreTextLayoutRequestedEventArgs,
    >::new(move |_, args| {
        let request = args.ok()?.Request()?;
        let wanted = units(request.Range()?);
        let Some(placed) = state(|s| s.slot(key).and_then(|slot| slot.placed.clone())) else {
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
        state(|s| {
            if s.active == Some(key) {
                s.entered = false;
            }
        });
        end_composition(key);
        Ok(())
    }))?;
    Ok(context)
}

fn end_composition(key: u64) {
    state(|s| {
        if let Some(slot) = s.slot_mut(key) {
            slot.edit.end_composition();
        }
        s.target = None;
    });
    refresh_later();
}

fn report(what: &str, result: Result<()>) {
    if let Err(error) = result {
        log::write(&format!("{what} failed: {error}"));
    }
}

/// Moves typing to the field `id`, or ends it (which closes the keyboard).
pub fn focus(id: Option<&str>) {
    let key = state(|s| id.and_then(|id| s.by_id(id)).map(|slot| slot.key));
    if state(|s| s.active) == key {
        return;
    }
    set_entered(false);
    hide_keyboard();
    state(|s| {
        s.active = key;
        s.target = None;
        s.slots
            .iter_mut()
            .for_each(|slot| slot.edit.end_composition());
    });
    set_entered(true);
    refresh_later();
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
        s.active?;
        if s.entered == enter {
            return None;
        }
        s.entered = enter;
        s.active_slot()?.context.clone()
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

/// The keyboard's done key: the host decides (sign-in moves on, Search does nothing).
fn submit(key: u64) {
    let id = state(|s| s.slot(key).map(|slot| slot.spec.id.clone()));
    if let Some(id) = id {
        log::write(&format!("field {id}: submitted"));
        notify(Notice::Submit { id });
    }
    refresh_later();
}

/// Types `text` into the active field, as a screen reader or the debug server does. False when there is none, or no
/// room.
pub fn type_text(text: &str) -> bool {
    let Some(key) = state(|s| s.active) else {
        return false;
    };
    changed(key, |edit| edit.insert(text))
}

/// Runs an edit on a field, and tells the text services and the host what came of it.
fn changed(key: u64, work: impl FnOnce(&mut Edit) -> Option<Change>) -> bool {
    let done = state(|s| {
        let active = s.active;
        let slot = s.slot_mut(key).filter(|slot| slot.spec.enabled)?;
        let change = work(&mut slot.edit)?;
        Some((
            change,
            slot.edit.selection(),
            slot.context.clone().filter(|_| active == Some(key)),
            Notice::Text {
                id: slot.spec.id.clone(),
                text: slot.edit.text().to_owned(),
            },
        ))
    });
    let Some((change, selection, context, notice)) = done else {
        return false;
    };
    if let Some(context) = context {
        let notified =
            context.NotifyTextChanged(range(change.range), change.length as i32, range(selection));
        report("text notice", notified);
    }
    notify(notice);
    refresh_later();
    true
}

/// Moves the active field's caret; false when it could not move (the text's edge).
fn moved(work: impl FnOnce(&mut Edit) -> bool) -> bool {
    let done = state(|s| {
        let key = s.active?;
        let slot = s.slot_mut(key)?;
        Some(work(&mut slot.edit).then(|| (slot.edit.selection(), slot.context.clone())))
    });
    match done {
        Some(Some((selection, context))) => {
            if let Some(context) = context {
                report(
                    "selection notice",
                    context.NotifySelectionChanged(range(selection)),
                );
            }
            refresh_later();
            true
        }
        _ => false,
    }
}

/// What a key did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// Not the field's: the page's (and the host's).
    NotText,
    /// The field's, with nothing to draw.
    Taken,
    /// The text or the caret changed.
    Edited,
}

fn shift() -> bool {
    CoreWindow::GetForCurrentThread()
        .and_then(|window| window.GetKeyState(VirtualKey::Shift))
        .is_ok_and(|state| (state.0 & CoreVirtualKeyStates::Down.0) != 0)
}

/// Gives a virtual key (XAML's `OriginalKey`, pressed) to the active field. Letters are not among them: those come as
/// text.
pub fn key(key: i32, repeat: bool) -> Key {
    let Some((spec, keyboard, just_hidden, text)) = state(|s| {
        let just_hidden = s.hidden_at.is_some_and(|at| at.elapsed() < BACK_GUARD);
        let keyboard = s.keyboard;
        let slot = s.active_slot()?;
        Some((
            slot.spec.clone(),
            keyboard,
            just_hidden,
            slot.edit.text().to_owned(),
        ))
    }) else {
        return Key::NotText;
    };
    let gamepad = (195..=218).contains(&key);
    match key {
        // Enter or A.
        13 if keyboard => {
            if let Some(active) = state(|s| s.active) {
                submit(active);
            }
        }
        195 if keyboard => {}
        13 | 195 => {
            if !repeat && spec.enabled && spec.opens {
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
            if let Some(active) = state(|s| s.active) {
                changed(active, |edit| edit.delete(key == 46));
            }
            return Key::Edited;
        }
        35 | 36 => {
            moved(|edit| edit.jump(key == 35, shift()));
            return Key::Edited;
        }
        37 | 39 | 205 | 206 | 213 | 214 => {
            if spec.caret == Caret::WithKeyboard && !keyboard {
                return Key::NotText;
            }
            let right = matches!(key, 39 | 206 | 213);
            let reversed = !spec.password && right_to_left(&text);
            // At the text's edge the key is the page's (Search: Right at the end goes on to Clear).
            return if moved(|edit| edit.step(right != reversed, shift())) {
                Key::Edited
            } else {
                Key::NotText
            };
        }
        _ => return Key::NotText,
    }
    Key::Taken
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scopes_and_carets_read_their_names() {
        assert_eq!(Scope::parse("url"), Scope::Url);
        assert_eq!(Scope::parse("password"), Scope::Password);
        assert_eq!(Scope::parse("anything"), Scope::Text);
        assert_eq!(Caret::parse("keyboard"), Caret::WithKeyboard);
        assert_eq!(Caret::parse("always"), Caret::Always);
    }
}
