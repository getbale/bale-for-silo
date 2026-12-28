//! The viewer's keys and the focus, on their way from the page to the controls. The page has to know at once whether a key
//! goes further.

use bale_app::player_face::guarded::GuardedFace;
use bale_app::player_face::request::Step;
use bale_app::player_face::{Now, PlayerFace, Press};
use ui::log;

use super::super::{E_HANDLE, OK, S_FALSE};
use super::with;

pub const KEY_DOWN: u32 = 1;
pub const KEY_FIRST: u32 = 2;
pub const KEY_MODIFIER: u32 = 4;

fn press(key: i32, flags: u32) -> Press {
    Press {
        key,
        is_down: flags & KEY_DOWN != 0,
        is_first: flags & KEY_FIRST != 0,
        has_modifier: flags & KEY_MODIFIER != 0,
    }
}

fn key(player: u64, work: impl FnOnce(&mut GuardedFace, Now) -> (bool, Vec<Step>)) -> i32 {
    let is_taken = with(player, |visit| {
        let answer = visit.at_once(|visit| visit.enter_controls(work));
        if answer.is_none() {
            log::write("the player's page gave its controls a key from inside a call");
        }
        answer.flatten()
    });
    match is_taken.flatten() {
        Some(true) => S_FALSE,
        Some(false) => OK,
        None => E_HANDLE,
    }
}

/// A key, by the number that Windows has for it, before whatever has the focus gets it. S_FALSE: it goes no further.
#[unsafe(no_mangle)]
pub extern "C" fn bale_player_key(player: u64, number: i32, flags: u32) -> i32 {
    key(player, |face, now| face.key(press(number, flags), now))
}

/// The same for a key that came to the page's element with the drawing. `sent`: the one that the device sent, which Windows
/// may have changed into `number`.
#[unsafe(no_mangle)]
pub extern "C" fn bale_player_key_in_layer(player: u64, number: i32, sent: i32, flags: u32) -> i32 {
    let press = press(number, flags);
    let code = key(player, |face, now| {
        face.enter(now, false, |face, now| face.key_in_layer(press, sent, now))
    });
    #[cfg(feature = "debug-probes")]
    if press.is_first || !press.is_down {
        crate::abi::debug_server::notes::controls_key(sent, press.is_down, code == S_FALSE);
    }
    code
}

/// The element with the drawing got the keyboard's focus, or lost it.
#[unsafe(no_mangle)]
pub extern "C" fn bale_player_focus(player: u64, has_focus: i32) -> i32 {
    let told = with(player, |visit| {
        visit.tell_controls(Box::new(move |face, now| {
            face.tell(now, |face, now| face.host_focus(has_focus != 0, now))
        }));
    });
    told.map_or(E_HANDLE, |()| OK)
}

/// The page has another size, which the sign of a wait is drawn for.
#[unsafe(no_mangle)]
pub extern "C" fn bale_player_page_resized(player: u64) -> i32 {
    let told = with(player, |visit| {
        visit.tell_controls(Box::new(|face, now| {
            face.tell(now, PlayerFace::wait_changed)
        }));
    });
    told.map_or(E_HANDLE, |()| OK)
}
