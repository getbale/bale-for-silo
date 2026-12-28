//! The window's keys, and the system's Back. Who hears of one, and in which order, is `bale_app::program::keys`'s.

use std::rc::Rc;

use bale_app::program::keys::{Hearers, Pressed, Where};
use bale_app::window::keys::Key;
use bale_native::program::window::{self as pages, Reply};
use ui::win::ms_since_process_start;
use windows::UI::Core::KeyEventArgs;
use windows_core::Result;

use crate::window::{Window, window};
use crate::{log, players, thread};

pub fn key(args: &KeyEventArgs, is_down: bool) -> Result<()> {
    let pressed = Pressed {
        key: args.VirtualKey()?.0,
        is_down,
        was_down: args.KeyStatus()?.WasKeyDown,
    };
    let is_used = thread::guarded("a key", || {
        let window = window()?;
        let mut hearers = InWindow(Rc::clone(&window));
        // Taken out meanwhile: nothing of the window is borrowed while somebody hears of a key.
        let mut keys = window.keys.take();
        let is_used = keys.key(pressed, now(), &mut hearers);
        window.keys.replace(keys);
        Some(is_used)
    });
    if is_used.flatten() == Some(true) {
        args.SetHandled(true)?;
    }
    Ok(())
}

pub fn system_back() {
    thread::guarded("back", || {
        if let Some(window) = window() {
            let mut keys = window.keys.take();
            keys.system_back(now(), &mut InWindow(Rc::clone(&window)));
            window.keys.replace(keys);
        }
    });
}

fn now() -> u64 {
    ms_since_process_start() as u64
}

struct InWindow(Rc<Window>);

impl InWindow {
    fn is_open(&self) -> bool {
        self.0.drawing.borrow().is_open()
    }
}

impl Hearers for InWindow {
    fn place(&self) -> Where {
        let pages = self.0.on_screen.borrow();
        Where {
            focus: self.0.focus.borrow().has(),
            reads: pages.reads(),
            page: pages.is_title(),
        }
    }

    fn pressed(&mut self) {
        if self.is_open() {
            pages::pressed();
        }
    }

    fn drops(&mut self, is_back: bool) -> bool {
        self.is_open() && pages::drops_key(is_back)
    }

    fn give(&mut self, key: Key) -> bool {
        let done = self.is_open().then(|| pages::key(key)).flatten();
        done.is_some_and(|done| {
            matches!(done.reply, Reply::Handled | Reply::LeaveUp | Reply::GoBack)
        })
    }

    fn give_player(&mut self, key: Key) -> bool {
        players::key(key)
    }

    fn give_controls(&mut self, player: u64, key: Key) -> bool {
        players::key_in_controls(player, key)
    }

    fn back(&mut self) -> bool {
        self.is_open() && pages::back()
    }

    fn log(&mut self, line: &str) {
        log::write(line);
        #[cfg(feature = "debug-probes")]
        bale_native::program::debug::back(line.trim_start_matches("back: "));
    }
}
