//! What a screen reader finds in the window ([`Reading`]). It listens where the window, the layer over the pages and the player
//! ask their host for something, so that each has said it before the host hears of it.

use std::cell::RefCell;

use bale_app::overlays::host::Tell;
use bale_app::player_host;
#[cfg(feature = "debug-probes")]
use bale_app::program::narrator::Said;
use bale_app::reading::Reading;
use bale_app::window::host::Ask;

#[cfg(feature = "debug-probes")]
use crate::debug_server::notes;

thread_local! {
    static READING: RefCell<Reading> = RefCell::default();
}

/// None in the middle of a change.
pub fn read<T>(read: impl FnOnce(&Reading) -> T) -> Option<T> {
    READING.with(|reading| Some(read(&*reading.try_borrow().ok()?)))
}

fn change(work: impl FnOnce(&mut Reading)) {
    READING.with(|reading| {
        if let Ok(mut reading) = reading.try_borrow_mut() {
            work(&mut reading);
        }
    });
}

pub fn window_asks(ask: &Ask) {
    change(|reading| reading.window_asks(ask));
    #[cfg(feature = "debug-probes")]
    {
        notes::window_asks(ask);
        notes::narrator_hears(Said::Window(ask));
    }
}

pub fn layer_tells(tell: &Tell) {
    change(|reading| reading.layer_tells(tell));
    #[cfg(feature = "debug-probes")]
    notes::narrator_hears(Said::Layer(tell));
}

pub fn player_asks(ask: &player_host::Ask) {
    change(|reading| reading.player_asks(ask));
    #[cfg(feature = "debug-probes")]
    notes::narrator_hears(Said::Player(ask));
}
