//! What a screen reader finds in the window ([`Reading`]). It listens where the window, the layer over the pages and the player
//! ask their host for something, so that each has said it before the host hears of it.

use std::cell::RefCell;

use bale_app::overlays::host::Tell;
use bale_app::player_host;
use bale_app::reading::Reading;
use bale_app::window::host::Ask;

thread_local! {
    static READING: RefCell<Reading> = RefCell::default();
}

/// None in the middle of a change.
#[cfg_attr(
    not(feature = "debug-probes"),
    expect(dead_code, reason = "the Rust program's Narrator is to read it")
)]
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
    crate::abi::debug_server::notes::window_asks(ask);
}

pub fn layer_tells(tell: &Tell) {
    change(|reading| reading.layer_tells(tell));
}

pub fn player_asks(ask: &player_host::Ask) {
    change(|reading| reading.player_asks(ask));
}
