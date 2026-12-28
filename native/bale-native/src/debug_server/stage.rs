//! The window for the commands that read it or do something with it in one turn of its thread (`bale_app::debug_server::stage`).

use std::cell::{Cell, RefCell};

use bale_app::debug_server::answer::Answer;
use bale_app::debug_server::badges::Look;
use bale_app::debug_server::screen::Place;
use bale_app::debug_server::stage::{Drawn, Notice, Part, Stage, Staged};
use bale_app::host::Told;
use bale_app::navigation::Event;
use bale_app::overlays::host::Ask;
use serde_json::Value;
use ui::win::shell_stats;
use windows::System::MemoryManager;
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessHandleCount};

use super::ui_thread::ask;
use super::{Server, screen};
use crate::abi::app_abi::window::shown::{self, Shown};
use crate::abi::app_abi::window::{self, session};
use crate::abi::app_abi::{fails_opens, overlays, run, set_fails_opens, tell};
use crate::abi::player;
use crate::abi::{stats_of_open, trueline_of_open};

thread_local! {
    /// The player's controls can't be drawn.
    static FAILS_PLAYER: Cell<bool> = const { Cell::new(false) };
    /// Why the last drawing in the player's place didn't open; None after one that did.
    static LAYER_FAILURE: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// Whether the player's controls are to fail as if they couldn't be drawn.
pub fn fails_player() -> bool {
    FAILS_PLAYER.get()
}

/// What became of a drawing in the player's place: the player's own, or the sample of Home.
pub fn layer_opened(what: &str, result: i32) {
    let failure = (result < 0).then(|| format!("{what} open failed 0x{result:08X}"));
    LAYER_FAILURE.set(failure);
}

pub fn is_signed_in() -> bool {
    let session = session::open();
    session.is_some_and(|session| {
        let sign_in = session.sign_in();
        sign_in.is_some_and(|sign_in| sign_in.known().is_signed_in)
    })
}

impl Staged for Server {
    fn on_stage(&self, work: impl FnOnce(&mut dyn Stage) -> Answer + Send + 'static) -> Answer {
        ask(&self.ui, || work(&mut OnScreen)).unwrap_or_else(|refused| refused)
    }
}

/// What this program shows. On the window's thread.
pub struct OnScreen;

fn window() -> Shown {
    shown::shown().unwrap_or_default()
}

/// The page on screen, and not what is under the player.
fn page() -> Option<(u64, Option<u64>)> {
    let window = window();
    let page = window.page.filter(|_| !window.has_player)?;
    Some((page, window.handle))
}

impl Stage for OnScreen {
    fn is_signed_in(&self) -> bool {
        is_signed_in()
    }

    fn place(&self) -> Place {
        screen::place(&window())
    }

    fn page_kind(&self) -> Option<String> {
        let window = window();
        window.kind.filter(|_| !window.has_player)
    }

    fn page(&self) -> String {
        page().map_or_else(String::new, |(page, _)| screen::description(page))
    }

    fn has_shell(&self) -> bool {
        let window = window();
        window.shell.is_some() && !window.has_player
    }

    fn shell_stats(&self) -> String {
        let shell = window().shell.map(screen::description);
        shell_stats::stats(&screen::shell_focus(&shell.unwrap_or_default()))
    }

    fn layer(&self) -> Option<Value> {
        let is_there = overlays::is_there();
        is_there.then(|| serde_json::from_str(&overlays::describe()).unwrap_or_default())
    }

    fn drawn(&self) -> Drawn {
        let (error, pane) = player::drawn_texts();
        let mut handles = 0;
        // SAFETY: the pseudo handle needs no closing, and the count is written before the call returns.
        let counted = unsafe { GetProcessHandleCount(GetCurrentProcess(), &mut handles) };
        Drawn {
            stats: stats_of_open(),
            error,
            pane,
            app_memory: MemoryManager::AppMemoryUsage().ok(),
            handles: counted.is_ok().then_some(handles),
        }
    }

    fn badges(&self) -> Look {
        let session = session::open();
        Look {
            preferences: session.and_then(|session| session.memory.look.known().1.badges),
            scale: window().scale.into(),
        }
    }

    fn open_failure(&self) -> Option<String> {
        if window().has_player {
            return LAYER_FAILURE.with_borrow(Clone::clone);
        }
        let (page, handle) = page()?;
        let why = if handle.is_none() {
            "nothing of the page could be drawn"
        } else if !run::is_failed(page) {
            return None;
        } else if fails_opens() {
            "page open forced to fail by rust-pages?fail=on"
        } else {
            "the page couldn't be drawn, and says so"
        };
        Some(why.to_owned())
    }

    fn is_failing(&self, part: Part) -> bool {
        match part {
            Part::Pages => fails_opens(),
            Part::Player => fails_player(),
            Part::Shell => shell_stats::is_failing(),
        }
    }

    fn trueline(&self) -> Result<String, String> {
        trueline_of_open()
    }

    fn happens(&mut self, event: Event) {
        session::begin_preview(&event);
        window::happen(event);
    }

    fn asks_layer(&mut self, ask: Ask) {
        overlays::guarded(|| overlays::ask(ask));
    }

    fn tells_shell(&mut self, told: Told) {
        if let Some(shell) = window().shell {
            tell(shell, told);
        }
    }

    fn shows_notice(&mut self, notice: Notice) {
        player::show_sample_notice(notice);
    }

    fn fails(&mut self, part: Part, is_on: bool) {
        match part {
            Part::Pages => set_fails_opens(is_on),
            Part::Shell => shell_stats::set_failing(is_on),
            Part::Player => {
                FAILS_PLAYER.set(is_on);
                if is_on {
                    player::reset_layer();
                }
            }
        }
    }
}
