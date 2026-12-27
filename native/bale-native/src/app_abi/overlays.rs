//! Runs the layer over every page (`bale_app::overlays`): gives it its events, and carries out what it says. There is one
//! for the window, as long as the app runs.

use std::cell::RefCell;
use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::time::Duration;

use bale_app::overlays::host::{Ask, Tell};
use bale_app::overlays::{Asked, Event, Overlays, Step, Timer, Toast, Window};
use ui::log;
use ui::win::toast::ToastView;
use windows::UI::Composition::{Compositor, ContainerVisual};
use windows::Win32::Foundation::E_UNEXPECTED;

use super::super::to_host_units;
use super::timers::Waiting;

/// Tells the host something, as `Tell`'s JSON. It may ask the layer in turn, and move the focus.
pub type Tells = extern "C" fn(json: *const u8, length: usize);

thread_local! {
    static LAYER: RefCell<Option<Layer>> = const { RefCell::new(None) };
}

struct Layer {
    state: Overlays,
    compositor: Compositor,
    /// The host's, which nothing else draws in.
    container: ContainerVisual,
    fonts: PathBuf,
    tells: Tells,
    timers: HashMap<Timer, Waiting>,
    /// Made for the first one.
    toast: Option<Toasts>,
}

struct Toasts {
    root: ContainerVisual,
    view: ToastView,
    /// Where the last one was drawn, in the window's units.
    #[cfg(feature = "debug-probes")]
    rect: [f32; 4],
}

/// Gives the layer its place in the window. It draws nothing before something is asked for.
pub fn open(compositor: Compositor, container: ContainerVisual, fonts: PathBuf, tells: Tells) {
    LAYER.set(Some(Layer {
        state: Overlays::default(),
        compositor,
        container,
        fonts,
        tells,
        timers: HashMap::new(),
        toast: None,
    }));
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
            return show_toast(toast).cast_signed();
        }
        Ask::Room { toast, room } => step(Event::Room { toast, room }),
        Ask::IsShowing { toast } => {
            return with(|layer| layer.state.is_showing(toast)).map_or(0, i64::from);
        }
        Ask::HideToast { toast } => step(Event::HideToast { toast }),
        Ask::Power { .. } => {}
    }
    0
}

/// What a page asks.
pub fn of_page(asked: Asked) {
    match asked {
        Asked::Toast(toast) => _ = show_toast(toast),
    }
}

/// Shows it, and gives its number; 0 before the layer is there.
fn show_toast(toast: Toast) -> u64 {
    let Some(number) = with(|layer| layer.state.number()) else {
        log::write("a toast before the layer is there");
        return 0;
    };
    tell(&Tell::Look);
    step(Event::Toast { number, toast });
    number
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
    for step in with(|layer| layer.state.step(event)).unwrap_or_default() {
        carry_out(step);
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
        Step::Wait {
            timer,
            ticket,
            after,
        } => {
            is_done("wait", with(|layer| layer.wait(timer, ticket, after)));
        }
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
            empty => empty.insert(Toasts::new(&self.compositor, &self.container, &self.fonts)?),
        };
        to_host_units(&toasts.root, scale)?;
        let _place = toasts.view.show(scale, content)?;
        #[cfg(feature = "debug-probes")]
        {
            toasts.rect = _place.rect;
        }
        Ok(())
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
        fonts: &std::path::Path,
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
    serde_json::json!({ "toast": toast }).to_string()
}
