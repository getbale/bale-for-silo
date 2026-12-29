//! The viewer's keys and the focus, on their way from the page to the controls. The page has to know at once whether a key
//! goes further.

use bale_app::player_face::guarded::GuardedFace;
use bale_app::player_face::request::Step;
use bale_app::player_face::{Now, PlayerFace, Press};
use ui::log;

use super::with;

/// None: the visit is over, or it couldn't be asked.
fn give(
    player: u64,
    work: impl FnOnce(&mut GuardedFace, Now) -> (bool, Vec<Step>),
) -> Option<bool> {
    let is_taken = with(player, |visit| {
        let answer = visit.at_once(|visit| visit.enter_controls(work));
        if answer.is_none() {
            log::write("the player's page gave its controls a key from inside a call");
        }
        answer.flatten()
    });
    is_taken.flatten()
}

/// A key, before whatever has the focus gets it. True: it goes no further.
pub fn key(player: u64, press: Press) -> bool {
    give(player, |face, now| face.key(press, now)) == Some(true)
}

/// The same for a key that came to the place of the drawing. `sent`: the one that the device sent, which Windows may have
/// changed into the press's.
pub fn key_in_layer(player: u64, press: Press, sent: i32) -> bool {
    let is_taken = give(player, |face, now| {
        face.enter(now, false, |face, now| face.key_in_layer(press, sent, now))
    });
    let is_taken = is_taken == Some(true);
    #[cfg(feature = "debug-probes")]
    if press.is_first || !press.is_down {
        crate::abi::debug_server::notes::controls_key(sent, press.is_down, is_taken);
    }
    is_taken
}

/// The place of the drawing got the keyboard's focus, or lost it.
pub fn focus(player: u64, has_focus: bool) {
    with(player, |visit| {
        visit.tell_controls(Box::new(move |face, now| {
            face.tell(now, |face, now| face.host_focus(has_focus, now))
        }));
    });
}

/// The whole place has another size, which the sign of a wait is drawn for.
pub fn page_resized(player: u64) {
    with(player, |visit| {
        visit.tell_controls(Box::new(|face, now| {
            face.tell(now, PlayerFace::wait_changed)
        }));
    });
}
