//! The viewer's keys, Back and the system's buttons on their way to the player's face.

use bale_app::player_face::guarded::GuardedFace;
use bale_app::player_face::request::Step;
use bale_app::player_face::{Now, Press};

use super::super::{E_HANDLE, OK, S_FALSE};
use super::{enter, guarded, tell, with};

const KEY_DOWN: u32 = 1;
const KEY_FIRST: u32 = 2;
const KEY_MODIFIER: u32 = 4;

fn press(key: i32, flags: u32) -> Press {
    Press {
        key,
        is_down: flags & KEY_DOWN != 0,
        is_first: flags & KEY_FIRST != 0,
        has_modifier: flags & KEY_MODIFIER != 0,
    }
}

fn key(player: u64, work: impl FnOnce(&mut GuardedFace, Now) -> (bool, Vec<Step>)) -> i32 {
    guarded(|| match enter(player, work) {
        Some(true) => S_FALSE,
        Some(false) => OK,
        None => E_HANDLE,
    })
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
    key(player, |face, now| {
        face.enter(now, false, |face, now| face.key_in_layer(press, sent, now))
    })
}

/// Back, from wherever it comes. Leaving the player is one of the page's requests.
#[unsafe(no_mangle)]
pub extern "C" fn bale_player_back(player: u64) -> i32 {
    tell(player, GuardedFace::back)
}

/// The system's Play or Pause. S_FALSE: it counts. OK: the key of the same press was here already.
#[unsafe(no_mangle)]
pub extern "C" fn bale_player_accepts_system_toggle(player: u64, now_ms: i64) -> i32 {
    guarded(|| {
        let accepts = with(player, |open| {
            let face = open.face.as_deref_mut();
            face.is_some_and(|face| face.accepts_system_toggle(now_ms))
        });
        if accepts == Some(true) { S_FALSE } else { OK }
    })
}
