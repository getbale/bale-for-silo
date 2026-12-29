//! Runs the layer over every page (`bale_app::overlays`): gives it its events, and carries out what it says. There is one
//! for the window, as long as the app runs.

use std::cell::RefCell;
use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use bale_app::overlays::dialogs::Dialog;
use bale_app::overlays::host::{Ask, Tell};
use bale_app::overlays::{Asked, Asker, Event, Overlays, Step, Timer, Toast, Window};
use bale_core::catalog::address::Address;
use bale_core::picture_folder;
use ui::input::Press;
use ui::log;
use ui::win::UiThread;
use ui::win::detail;
use ui::win::dialog::Event as DialogEvent;
use ui::win::panel::Event as PanelEvent;
use ui::win::shell;
use windows::UI::Composition::{Compositor, ContainerVisual};
use windows::Win32::Foundation::E_UNEXPECTED;

use super::above;
#[cfg(feature = "debug-probes")]
use super::overlay_drawing;
use super::overlay_drawing::{Drawing, Ground, View, with_dialog, with_menu};
use super::overlay_host::LayerHost;
use super::overlay_notices::{Places, StatusLine, Toasts};
use super::run::{self, Common};
use super::timers::Waiting;
use super::window;
use crate::console;

thread_local! {
    static LAYER: RefCell<Option<Layer>> = const { RefCell::new(None) };
}

/// The folder of the fonts in the app's own files.
const FONTS: &str = "Fonts";

struct Layer {
    state: Overlays,
    compositor: Compositor,
    places: Places,
    /// The app's own files.
    assets: PathBuf,
    ui: UiThread,
    host: Rc<dyn LayerHost>,
    timers: HashMap<Timer, Waiting>,
    /// Made for the first one.
    toast: Option<Toasts>,
    /// The one that shows.
    status: Option<StatusLine>,
    /// What is open.
    drawing: Option<Drawing>,
    #[cfg(feature = "debug-probes")]
    failure: Failure,
}

/// What the debug server says of dialogs and menus that didn't open.
#[cfg(feature = "debug-probes")]
#[derive(Default)]
struct Failure {
    /// None opens.
    is_forced: bool,
    /// Why the last one didn't.
    last: Option<String>,
    /// The same of menus.
    last_menu: Option<String>,
}

/// Gives the layer its place in the window. It draws nothing before something is asked for.
pub fn open(
    compositor: Compositor,
    container: ContainerVisual,
    assets: PathBuf,
    host: Rc<dyn LayerHost>,
) -> windows_core::Result<()> {
    let places = Places::new(&compositor, &container)?;
    LAYER.set(Some(Layer {
        state: Overlays::default(),
        compositor,
        places,
        assets,
        ui: UiThread::current()?,
        host,
        timers: HashMap::new(),
        toast: None,
        status: None,
        drawing: None,
        #[cfg(feature = "debug-probes")]
        failure: Failure::default(),
    }));
    Ok(())
}

/// What the host asks. The answer is a number that is asked for or issued, else 0.
pub fn ask(ask: Ask) -> i64 {
    match ask {
        Ask::Window {
            width,
            height,
            scale,
        } => step(Event::Window(Window {
            width,
            height,
            scale,
        })),
        Ask::Toast {
            title,
            detail,
            kind,
        } => {
            let toast = Toast {
                title,
                detail,
                kind,
            };
            return asked(Asker::Window, Asked::Toast(toast));
        }
        Ask::IsShowing { toast } => {
            return with(|layer| layer.state.is_showing(toast)).map_or(0, i64::from);
        }
        Ask::HideToast { toast } => step(Event::HideToast { toast }),
        Ask::Power { is_on } => step(Event::Power(is_on)),
        Ask::IsOpen => return with(|layer| layer.state.is_open()).map_or(0, i64::from),
        Ask::Back => return i64::from(take(Overlays::back)),
        Ask::HasFocus { has_focus } => step(Event::HasFocus(has_focus)),
        #[cfg(feature = "debug-probes")]
        Ask::CardStatus { text } => {
            let page = run::shown_page();
            return page.map_or(0, |app| asked(Asker::Page(app), Asked::Status(text)));
        }
        #[cfg(feature = "debug-probes")]
        Ask::FailDialogs { is_on } => _ = with(|layer| layer.failure.is_forced = is_on),
    }
    0
}

/// What a page asks.
pub fn of_page(app: u64, asked: Asked) {
    self::asked(Asker::Page(app), asked);
}

/// The window can ask something: the layer is there.
pub fn is_there() -> bool {
    with(|_| ()).is_some()
}

/// Asks this for the window, which hears the answer with [`window::answered`]. None: it is open already, or can't be.
pub fn ask_for_window(dialog: Dialog) -> Option<u64> {
    let number = guarded(|| asked(Asker::Window, Asked::Dialog(dialog)))?;
    u64::try_from(number).ok().filter(|number| *number > 0)
}

/// What the window asked closes without an answer.
pub fn close_question(number: u64) {
    guarded(|| step(Event::QuestionLeft { number }));
}

/// This page left the screen, or is about to.
pub fn page_left(app: u64) {
    guarded(|| step(Event::PageLeft(app)));
}

/// A press while the layer has the focus. False: nothing here has a use for it.
pub fn key(press: Press) -> bool {
    take(|layer| layer.key(press))
}

/// A key while the page has the focus. True: it was for a menu of the page's that is on its way.
pub fn key_of_page(press: Press) -> bool {
    guarded(|| take(|layer| layer.key_of_page(press))).unwrap_or_default()
}

/// Does what is asked, and gives its number; 0 when it does nothing.
fn asked(asker: Asker, asked: Asked) -> i64 {
    let Some(number) = with(|layer| layer.state.number()) else {
        log::write("something is asked of the layer before it is there");
        return 0;
    };
    tell(&Tell::Look);
    if let Some(accent) = window::mark() {
        step(Event::Accent(accent));
    }
    let event = Event::Asked {
        number,
        asker,
        asked,
    };
    let steps = with(|layer| layer.state.step(event)).unwrap_or_default();
    let does_nothing = steps.is_empty();
    all(steps);
    if does_nothing {
        0
    } else {
        number.cast_signed()
    }
}

/// A panic ends here: neither the host nor the page under the layer has to suffer for it.
pub fn guarded<T>(work: impl FnOnce() -> T) -> Option<T> {
    let done = catch_unwind(AssertUnwindSafe(work));
    done.inspect_err(|_| log::write("the layer over the pages panicked"))
        .ok()
}

fn with<T>(work: impl FnOnce(&mut Layer) -> T) -> Option<T> {
    LAYER.with_borrow_mut(|layer| layer.as_mut().map(work))
}

/// What follows is carried out in its order; the layer isn't borrowed meanwhile, because the host may ask it something.
fn step(event: Event) {
    all(with(|layer| layer.state.step(event)).unwrap_or_default());
}

/// The same for a question to the layer, which says whether it took it.
fn take(ask: impl FnOnce(&mut Overlays) -> (bool, Vec<Step>)) -> bool {
    let (is_taken, steps) = with(|layer| ask(&mut layer.state)).unwrap_or_default();
    all(steps);
    is_taken
}

fn all(steps: Vec<Step>) {
    for step in steps {
        carry_out(step);
    }
}

/// [`step`] once this turn is over.
fn step_soon(event: Event) {
    if let Some(ui) = with(|layer| layer.ui.clone()) {
        ui.post(move || _ = guarded(|| step(event)));
    }
}

fn carry_out(step: Step) {
    match step {
        Step::FindRoom { toast } => {
            let room = above::toast_room();
            self::step(Event::Room { toast, room });
        }
        Step::DrawToast {
            toast,
            content,
            scale,
        } => {
            let drawn = with(|layer| layer.draw_toast(&content, scale));
            let is_drawn = is_done("toast", drawn);
            tell_shell(is_drawn);
            self::step(Event::ToastDrawn { toast, is_drawn });
        }
        Step::ClearToast => {
            let cleared = with(|layer| match &mut layer.toast {
                Some(toast) => toast.clear(),
                None => Ok(()),
            });
            is_done("toast", cleared);
            tell_shell(false);
        }
        Step::DrawStatus { text, window } => {
            let drawn = with(|layer| layer.draw_status(&text, window));
            is_done("status line", drawn);
        }
        // Dropped outside the borrow, as whatever draws.
        Step::ClearStatus => drop(with(|layer| layer.status.take())),
        Step::Announce { text, is_urgent } => tell(&Tell::Announce { text, is_urgent }),
        Step::OpenDialog {
            number,
            content,
            window,
        } => {
            let opened = with(|layer| layer.open_dialog(number, *content, window));
            let is_drawn = is_done("dialog", opened);
            self::step(Event::Drawn { number, is_drawn });
        }
        Step::OpenMenu {
            number,
            content,
            window,
        } => {
            let opened = with(|layer| layer.open_menu(number, *content, window));
            let is_drawn = is_done("menu", opened);
            self::step(Event::Drawn { number, is_drawn });
        }
        Step::DrawMenu(content) => with_menu("menu update", |view| view.update(*content)),
        Step::FindButton { number, button } => {
            let find = |view: &mut detail::DetailView| Ok(view.action_rect(button));
            let place = detail::installed().then(|| detail::with("action rect", find));
            let place = place.flatten().flatten();
            self::step(Event::Button { number, place });
        }
        Step::FindCard { number } => {
            let asker = with(|layer| layer.state.asker_of_card(number)).flatten();
            let art = asker.and_then(run::focused_art);
            self::step(Event::Card { number, art });
        }
        Step::DrawDialog(content) => {
            let content = with(|layer| layer.with_files(*content));
            if let Some(content) = content {
                with_dialog("dialog set", |view| view.set(content));
            }
        }
        Step::Press(action) => on_view(|view| view.press(action)),
        Step::SetActive(is_active) => on_view(|view| view.set_active(is_active)),
        Step::Resize(window) => {
            let resized = with(|layer| match &layer.drawing {
                Some(drawing) => drawing.resize(window),
                None => Ok(()),
            });
            is_done("resize", resized);
        }
        Step::Power(is_on) => on_view(|view| view.power(is_on)),
        Step::TakeFocus { name } => tell(&Tell::TakeFocus { name }),
        Step::GiveFocusBack => tell(&Tell::GiveFocusBack),
        Step::Erase => {
            // Dropped outside the borrow, as whatever draws.
            drop(with(|layer| layer.drawing.take()));
        }
        Step::Closed => tell(&Tell::Closed),
        Step::Focused { index, name } => tell(&Tell::Focused { index, name }),
        Step::Tell { app, told } => {
            run::guarded(app, || run::tell(app, Common::Told(told)));
        }
        Step::Answer { number, answer } => window::answered(number, answer),
        Step::AnswerSoon { number, as_label } => {
            log::write(&format!(
                "dialog could not open; answered {as_label} as Back would"
            ));
            step_soon(Event::AnswerNow { number });
        }
        Step::Picture { number, url } => picture(number, &url),
        Step::OpenLink { number, address } => open_link(number, &address),
        Step::Wait {
            timer,
            ticket,
            after,
        } => {
            is_done("wait", with(|layer| layer.wait(timer, ticket, after)));
        }
    }
}

/// Does something with what is open. The layer isn't borrowed meanwhile.
fn on_view(work: impl FnOnce(View)) {
    let view = with(|layer| layer.drawing.as_ref().map(Drawing::view));
    if let Some(view) = view.flatten() {
        work(view);
    }
}

/// A toast has the offline pill's place in the bar.
fn tell_shell(has_toast: bool) {
    if shell::installed() {
        shell::with("offline pill", |view| view.set_toast(has_toast));
    }
}

/// A shell that opens asks it itself.
pub fn has_toast() -> bool {
    with(|layer| layer.state.has_toast()).unwrap_or_default()
}

fn is_done(what: &str, done: Option<windows_core::Result<()>>) -> bool {
    match done.unwrap_or_else(|| Err(E_UNEXPECTED.into())) {
        Ok(()) => true,
        Err(error) => {
            log::write(&format!("over the pages: {what}: {error}"));
            false
        }
    }
}

/// Tells the host something.
pub fn tell(tell: &Tell) {
    let Some(host) = with(|layer| layer.host.clone()) else {
        return;
    };
    window::reads::layer_tells(tell);
    host.hears(tell);
    // The host has kept what had the focus, or has let go of it.
    match tell {
        Tell::TakeFocus { .. } => window::layer_opens(),
        Tell::GiveFocusBack | Tell::Closed => window::layer_closes(),
        _ => {}
    }
}

/// In the system's browser, Microsoft Edge on Xbox.
fn open_link(number: u64, address: &str) {
    let Some(console) = console::here() else {
        step_soon(Event::LinkOpened {
            number,
            is_opened: false,
        });
        return;
    };
    console.open_link(address, move |opened| {
        match opened {
            Ok(true) => {}
            Ok(false) => {
                console.log("About link: the system browser did not open the address.");
            }
            Err(code) => console.log(&format!("About link launch: 0x{code:08X}")),
        }
        let is_opened = opened.unwrap_or_default();
        guarded(|| step(Event::LinkOpened { number, is_opened }));
    });
}

/// Gets a picture, later: its circle has an initial meanwhile.
fn picture(number: u64, url: &str) {
    let Some(address) = Address::web(url) else {
        return;
    };
    let Some(ui) = with(|layer| layer.ui.clone()) else {
        return;
    };
    let came = move |path: Option<PathBuf>, _| {
        let Some(path) = path else {
            return;
        };
        let path = path.to_string_lossy().into_owned();
        ui.post(move || _ = guarded(|| step(Event::Picture { number, path })));
    };
    picture_folder::file(&address, Box::new(came));
}

fn time_up(timer: Timer) {
    let ticket = with(|layer| Some(layer.timers.get(&timer)?.ticket)).flatten();
    if let Some(ticket) = ticket {
        guarded(|| step(Event::TimeUp { timer, ticket }));
    }
}

impl Layer {
    fn draw_toast(&mut self, content: &ui::toast::Content, scale: f32) -> windows_core::Result<()> {
        let toasts = match &mut self.toast {
            Some(toasts) => toasts,
            empty => empty.insert(Toasts::new(
                &self.compositor,
                &self.places.toast,
                &self.assets.join(FONTS),
            )?),
        };
        toasts.show(content, scale)
    }

    fn draw_status(&mut self, text: &str, window: Window) -> windows_core::Result<()> {
        let status = match &mut self.status {
            Some(status) => status,
            empty => empty.insert(StatusLine::new(
                &self.compositor,
                &self.places.status,
                &self.assets.join(FONTS),
            )?),
        };
        status.show(text, window)
    }

    fn open_dialog(
        &mut self,
        number: u64,
        content: ui::dialog::Content,
        window: Window,
    ) -> windows_core::Result<()> {
        self.drawing = None;
        #[cfg(feature = "debug-probes")]
        if self.failure.is_forced {
            self.failure.last = Some("forced by rust-dialogs fail-on".into());
            return Err(E_UNEXPECTED.into());
        }
        let says = move |event| {
            let event = match event {
                DialogEvent::Focus(index, name) => Event::Focused {
                    number,
                    index,
                    name,
                },
                DialogEvent::Choose(index) => Event::Chosen { number, index },
            };
            // It is never inside a call to the DLL.
            guarded(|| step(event));
        };
        let fonts = self.assets.join(FONTS);
        let opened = Drawing::open_dialog(self.ground(window, &fonts), says);
        #[cfg(feature = "debug-probes")]
        {
            self.failure.last = opened.as_ref().err().map(ToString::to_string);
        }
        self.drawing = Some(opened?);
        let content = self.with_files(content);
        with_dialog("dialog set", |view| view.set(content));
        Ok(())
    }

    fn open_menu(
        &mut self,
        number: u64,
        content: ui::panel::Content,
        window: Window,
    ) -> windows_core::Result<()> {
        self.drawing = None;
        let says = move |event| {
            let event = match event {
                PanelEvent::Focus(index, name) => Event::Focused {
                    number,
                    index,
                    name,
                },
                PanelEvent::Choose(index) => Event::Chosen { number, index },
                // The state has Back's keys.
                PanelEvent::Back => return,
            };
            guarded(|| step(event));
        };
        let fonts = self.assets.join(FONTS);
        let opened = Drawing::open_menu(self.ground(window, &fonts), says);
        #[cfg(feature = "debug-probes")]
        {
            self.failure.last_menu = opened.as_ref().err().map(ToString::to_string);
        }
        self.drawing = Some(opened?);
        with_menu("menu set", |view| view.set(content));
        Ok(())
    }

    fn ground<'a>(&'a self, window: Window, fonts: &'a Path) -> Ground<'a> {
        Ground {
            compositor: &self.compositor,
            container: &self.places.open,
            window,
            fonts,
            ui: self.ui.clone(),
        }
    }

    /// The drawing reads a profile's circle from a file.
    fn with_files(&self, mut content: ui::dialog::Content) -> ui::dialog::Content {
        if let Some(pin) = &mut content.pin {
            let path = self.assets.join(&pin.avatar.fill);
            pin.avatar.fill = path.to_string_lossy().into_owned();
        }
        content
    }

    fn wait(&mut self, timer: Timer, ticket: u64, after: Duration) -> windows_core::Result<()> {
        let waiting = match self.timers.entry(timer) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => entry.insert(Waiting::new(move || time_up(timer))?),
        };
        waiting.start(ticket, after)
    }
}

/// What the layer shows, for the debug server.
#[cfg(feature = "debug-probes")]
pub fn describe() -> serde_json::Value {
    let toast = with(|layer| {
        let renderer = if layer.toast.is_some() {
            "rust"
        } else {
            "none"
        };
        let mut toast = serde_json::json!({ "renderer": renderer, "shown": false });
        if let Some((shown, placement)) = layer.state.toast() {
            let rect = layer.toast.as_ref().map(Toasts::rect);
            toast["shown"] = true.into();
            toast["title"] = shown.title.as_str().into();
            toast["detail"] = shown.detail.is_some().into();
            let kind = match shown.kind {
                bale_app::host::ToastKind::Info => "info",
                bale_app::host::ToastKind::Done => "done",
            };
            toast["kind"] = kind.into();
            toast["placement"] = placement.into();
            toast["rect"] = serde_json::json!(rect);
        }
        toast
    });
    let forced = with(|layer| layer.failure.is_forced).unwrap_or_default();
    let failure = with(|layer| layer.failure.last.clone()).flatten();
    let menu_failure = with(|layer| layer.failure.last_menu.clone()).flatten();
    let has_menu =
        with(|layer| layer.drawing.as_ref().map(Drawing::view)) == Some(Some(View::Menu));
    let status = with(|layer| {
        let text = layer.state.status()?;
        let is_drawn = layer.status.is_some();
        is_drawn.then(|| serde_json::json!({ "renderer": "rust", "text": text }))
    });
    serde_json::json!({
        "toast": toast,
        "card_status": status.flatten(),
        "dialog": overlay_drawing::dialog_stats(),
        "menu": has_menu.then(overlay_drawing::menu_stats).flatten(),
        "last_menu_failure": menu_failure,
        "dialogs_fail": forced,
        "last_dialog_failure": failure,
    })
}
