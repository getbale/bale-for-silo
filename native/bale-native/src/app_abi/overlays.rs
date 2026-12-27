//! Runs the layer over every page (`bale_app::overlays`): gives it its events, and carries out what it says. There is one
//! for the window, as long as the app runs.

use std::cell::RefCell;
use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::time::Duration;

use bale_app::overlays::dialogs::Dialog;
use bale_app::overlays::host::{Ask, Tell};
use bale_app::overlays::{Asked, Asker, Event, Overlays, Step, Timer, Toast, Window};
use bale_core::abi_pictures;
use bale_core::catalog::address::Address;
use ui::input::Press;
use ui::log;
use ui::win::UiThread;
use ui::win::detail;
use ui::win::dialog::Event as DialogEvent;
use ui::win::panel::Event as PanelEvent;
use ui::win::toast::ToastView;
use windows::UI::Composition::{Compositor, ContainerVisual};
use windows::Win32::Foundation::E_UNEXPECTED;

use super::super::{OK, guard, to_host_units};
use super::overlay_drawing::{self, Drawing, Ground, View, with_dialog, with_menu};
use super::run::{self, Common};
use super::timers::Waiting;

/// Tells the host something, as `Tell`'s JSON. It may ask the layer in turn, and move the focus.
pub type Tells = extern "C" fn(json: *const u8, length: usize);

thread_local! {
    static LAYER: RefCell<Option<Layer>> = const { RefCell::new(None) };
}

/// The folder of the fonts in the app's own files.
const FONTS: &str = "Fonts";

struct Layer {
    state: Overlays,
    compositor: Compositor,
    /// The host's, which nothing else draws in.
    container: ContainerVisual,
    /// The app's own files.
    assets: PathBuf,
    ui: UiThread,
    tells: Tells,
    timers: HashMap<Timer, Waiting>,
    /// Made for the first one.
    toast: Option<Toasts>,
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

struct Toasts {
    root: ContainerVisual,
    view: ToastView,
    /// Where the last one was drawn, in the window's units.
    #[cfg(feature = "debug-probes")]
    rect: [f32; 4],
}

/// Gives the layer its place in the window. It draws nothing before something is asked for.
pub fn open(
    compositor: Compositor,
    container: ContainerVisual,
    assets: PathBuf,
    tells: Tells,
) -> windows_core::Result<()> {
    LAYER.set(Some(Layer {
        state: Overlays::default(),
        compositor,
        container,
        assets,
        ui: UiThread::current()?,
        tells,
        timers: HashMap::new(),
        toast: None,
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
        Ask::Accent { accent } => step(Event::Accent(accent)),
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
            return asked(Asker::Host, Asked::Toast(toast));
        }
        Ask::Room { toast, room } => step(Event::Room { toast, room }),
        Ask::IsShowing { toast } => {
            return with(|layer| layer.state.is_showing(toast)).map_or(0, i64::from);
        }
        Ask::HideToast { toast } => step(Event::HideToast { toast }),
        Ask::Power { is_on } => step(Event::Power(is_on)),
        Ask::Leave => return asked(Asker::Host, Asked::Dialog(Dialog::leave())),
        Ask::SignOut {
            title,
            text,
            confirm,
        } => {
            let dialog = Dialog::sign_out(title, text, confirm);
            return asked(Asker::Host, Asked::Dialog(dialog));
        }
        Ask::CloseQuestion { number } => step(Event::QuestionLeft { number }),
        Ask::IsOpen => return with(|layer| layer.state.is_open()).map_or(0, i64::from),
        Ask::Back => return i64::from(take(Overlays::back)),
        Ask::HasFocus { has_focus } => step(Event::HasFocus(has_focus)),
        Ask::Code { number, svg } => step(Event::Code { number, svg }),
        Ask::LinkOpened { number, is_opened } => step(Event::LinkOpened { number, is_opened }),
        #[cfg(feature = "debug-probes")]
        Ask::FailDialogs { is_on } => _ = with(|layer| layer.failure.is_forced = is_on),
    }
    0
}

/// What a page asks.
pub fn of_page(app: u64, asked: Asked) {
    self::asked(Asker::Page(app), asked);
}

/// This page left the screen, or is about to.
pub fn page_left(app: u64) {
    guarded(|| step(Event::PageLeft(app)));
}

/// A press while the layer has the focus. False: nothing here has a use for it.
pub fn key(press: Press) -> bool {
    take(|layer| layer.key(press))
}

/// Does what is asked, and gives its number; 0 when it does nothing.
fn asked(asker: Asker, asked: Asked) -> i64 {
    let Some(number) = with(|layer| layer.state.number()) else {
        log::write("something is asked of the layer before it is there");
        return 0;
    };
    tell(&Tell::Look);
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
        Step::FindRoom { toast } => tell(&Tell::FindRoom { toast }),
        Step::DrawToast {
            toast,
            content,
            scale,
        } => {
            let drawn = with(|layer| layer.draw_toast(&content, scale));
            let is_drawn = is_done("toast", drawn);
            self::step(Event::ToastDrawn { toast, is_drawn });
        }
        Step::ClearToast => {
            let cleared = with(|layer| match &mut layer.toast {
                Some(toast) => toast.view.clear(),
                None => Ok(()),
            });
            is_done("toast", cleared);
        }
        Step::Announce(text) => tell(&Tell::Announce { text }),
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
            guard("app page", || {
                run::tell(app, Common::Told(told));
                OK
            });
        }
        Step::Answer { number, answer } => tell(&Tell::Answer { number, answer }),
        Step::AnswerSoon { number, as_label } => {
            log::write(&format!(
                "dialog could not open; answered {as_label} as Back would"
            ));
            step_soon(Event::AnswerNow { number });
        }
        Step::MakeCode { number, address } => tell(&Tell::MakeCode { number, address }),
        Step::Picture { number, url } => picture(number, &url),
        Step::OpenLink { number, address } => tell(&Tell::OpenLink { number, address }),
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

fn is_done(what: &str, done: Option<windows_core::Result<()>>) -> bool {
    match done.unwrap_or_else(|| Err(E_UNEXPECTED.into())) {
        Ok(()) => true,
        Err(error) => {
            log::write(&format!("over the pages: {what}: {error}"));
            false
        }
    }
}

fn tell(tell: &Tell) {
    let (Some(tells), Ok(json)) = (with(|layer| layer.tells), serde_json::to_vec(tell)) else {
        return;
    };
    tells(json.as_ptr(), json.len());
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
    abi_pictures::file(&address, Box::new(came));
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
                &self.container,
                &self.assets.join(FONTS),
            )?),
        };
        to_host_units(&toasts.root, scale)?;
        let _place = toasts.view.show(scale, content)?;
        #[cfg(feature = "debug-probes")]
        {
            toasts.rect = _place.rect;
        }
        Ok(())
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
            container: &self.container,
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

impl Toasts {
    fn new(
        compositor: &Compositor,
        container: &ContainerVisual,
        fonts: &Path,
    ) -> windows_core::Result<Self> {
        let root = compositor.CreateContainerVisual()?;
        let view = ToastView::new(compositor, &root, fonts)?;
        // Over everything else in the layer.
        container.Children()?.InsertAtTop(&root)?;
        Ok(Self {
            root,
            view,
            #[cfg(feature = "debug-probes")]
            rect: [0.0; 4],
        })
    }
}

/// What the layer shows, as JSON, for the debug server.
#[cfg(feature = "debug-probes")]
pub fn describe() -> String {
    let toast = with(|layer| {
        let renderer = if layer.toast.is_some() {
            "rust"
        } else {
            "none"
        };
        let mut toast = serde_json::json!({ "renderer": renderer, "shown": false });
        if let Some((shown, placement)) = layer.state.toast() {
            let rect = layer.toast.as_ref().map(|toast| toast.rect);
            toast["shown"] = true.into();
            toast["title"] = shown.title.as_str().into();
            toast["detail"] = shown.detail.is_some().into();
            toast["kind"] = serde_json::json!(shown.kind);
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
    serde_json::json!({
        "toast": toast,
        "dialog": overlay_drawing::dialog_stats(),
        "menu": has_menu.then(overlay_drawing::menu_stats).flatten(),
        "last_menu_failure": menu_failure,
        "dialogs_fail": forced,
        "last_dialog_failure": failure,
    })
    .to_string()
}
