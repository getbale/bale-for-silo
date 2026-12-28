//! What the window and the layer over it ask of the program (`bale_app::window::host::Ask`, `bale_app::overlays::host::Tell`).
//! Both ask from inside a call, and may be called in turn.

use std::rc::Rc;

use bale_app::coming_back::Why;
use bale_app::navigation::host::{Answer, Call};
use bale_app::overlays::host::{Ask as LayerAsk, Tell};
use bale_app::program::focus::{Moved, Place};
use bale_app::program::narrator::Said;
use bale_app::window::host::Ask;
use bale_native::program::{LayerHost, WindowHost, player as visits, window as pages};
use windows::ApplicationModel::Core::CoreApplication;

use crate::window::{Window, window};
use crate::{failure, film_memory, leaving, log, narrator, players, thread};

/// The program behind the pages.
pub struct Pages;

impl WindowHost for Pages {
    fn does(&self, ask: &Ask<'_>) -> Option<Answer> {
        let window = window()?;
        window.on_screen.borrow_mut().hear(ask);
        narrator::hears(Said::Window(ask));
        match ask {
            Ask::Call(call) => return Some(self::call(call)),
            // The player hears of Back from the window itself.
            Ask::PlayerBack => return Some(Answer::default()),
            Ask::Attach { page, .. } | Ask::Closed { page } => {
                window.drawing.borrow_mut().is_not_undrawn(*page);
                failure::update();
            }
            Ask::CannotDraw { page } => {
                window.drawing.borrow_mut().cannot_draw(*page);
                failure::update();
            }
            Ask::TakeFocus => pages_take_focus(&window),
            Ask::PlayerComes => players::comes(&window),
            Ask::PlayerLeaves => players::leaves(&window),
            Ask::PlayerIsGone => players::is_gone(&window),
            Ask::Collect { leave, .. } => leaving::collected(*leave),
            Ask::ReleaseIdle { why } => release_idle(*why),
            Ask::Left { leave } => leaving::end(&window, *leave),
            Ask::Exit => {
                log::write("the viewer leaves Bale");
                log::or_say("the end", CoreApplication::Exit());
            }
            // narrator.rs has heard them, and the others are the debug server's.
            Ask::Request { .. } | Ask::Reads { .. } | Ask::Session | Ask::Settled => {}
        }
        None
    }
}

fn call(call: &Call) -> Answer {
    let is_done = matches!(call, Call::ShellComes);
    if is_done {
        log::write("Shell: navigated to ");
    }
    Answer {
        is_done,
        ..Answer::default()
    }
}

fn release_idle(why: Why) {
    film_memory::release_idle(match why {
        Why::Background => "background",
        Why::Suspend => "suspend",
    });
}

// ---- The focus

fn pages_take_focus(window: &Rc<Window>) {
    window.focus.borrow_mut().pages_take();
    settle_focus(window);
}

/// Tells whoever had the focus, and whoever has it now. The pages hear at once that they have it, so that they show it in this
/// turn; the rest comes after it, as the system's own changes of the focus do.
pub fn settle_focus(window: &Rc<Window>) {
    let Moved { from, to } = window.focus.borrow_mut().moved();
    match from {
        Some(Place::Pages) => thread::post("the pages' focus", tell_pages_focus),
        Some(Place::Controls(player)) => tell_controls_focus(player, false),
        Some(Place::Player(_)) | None => {}
    }
    match to {
        Some(Place::Pages) => tell_pages_focus(),
        Some(Place::Controls(player)) => tell_controls_focus(player, true),
        Some(Place::Player(_)) | None => {}
    }
}

fn tell_controls_focus(player: u64, has_focus: bool) {
    thread::post("the controls' focus", move || {
        visits::focus_controls(player, has_focus);
    });
}

/// What counts is where the focus is by now.
fn tell_pages_focus() {
    if let Some(window) = window()
        && window.drawing.borrow().is_open()
    {
        let has_focus = window.focus.borrow().has() == Some(Place::Pages);
        pages::focus(has_focus);
    }
}

// ---- What lies over everything

pub struct Layer;

impl LayerHost for Layer {
    fn hears(&self, tell: &Tell) {
        let Some(window) = window() else {
            return;
        };
        narrator::hears(Said::Layer(tell));
        match tell {
            Tell::Look => {
                if let Some(size) = window.size() {
                    pages::ask_layer(LayerAsk::Window {
                        width: size.units.0,
                        height: size.units.1,
                        scale: size.scale,
                    });
                }
            }
            // The window has the pages take it next.
            Tell::TakeFocus { .. } => window.focus.borrow_mut().layer_takes(),
            Tell::GiveFocusBack | Tell::Closed => {
                window.focus.borrow_mut().layer_gives_back();
                settle_focus(&window);
            }
            // narrator.rs has heard them.
            Tell::Announce { .. } | Tell::Focused { .. } => {}
        }
    }
}
