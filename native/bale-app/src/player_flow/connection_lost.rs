//! A film that stopped because the server or the network was gone goes on by itself once the server answers again
//! (behavior-spec ST-2a). Every other error waits for Retry.

use super::order::Order;
use super::{Later, PlayerFlow, Turn};

/// So long after the error. Later nobody may be in the room any more.
const WITHIN: i64 = 5 * 60_000;
/// So often until the film has moved on: one that keeps failing comes to rest.
const MOST: u32 = 3;
/// It has moved on once it is so many seconds elsewhere.
const MOVED_ON: f64 = 60.0;

/// A connection that was lost at one place of the film.
pub struct Lost {
    /// The first error there.
    at: i64,
    place: f64,
    /// How often the film went on by itself since.
    tries: u32,
    /// The error shows or is about to, and nobody has pressed Retry.
    waits: bool,
    is_back: bool,
}

impl PlayerFlow {
    /// An error is about to show. After a lost connection the server is asked at once whether it is there.
    pub(super) fn note_error(&mut self, turn: &mut Turn<'_>, is_connection: bool) {
        if !is_connection {
            self.lost = None;
            return;
        }
        let place = self.position;
        let has_moved_on = |lost: &Lost| self.has_played && (place - lost.place).abs() >= MOVED_ON;
        let (at, place, tries) = match self.lost.as_ref() {
            Some(lost) if !has_moved_on(lost) => (lost.at, lost.place, lost.tries),
            _ => (turn.ms, place, 0),
        };
        self.lost = Some(Lost {
            at,
            place,
            tries,
            waits: true,
            is_back: false,
        });
        turn.world.order(Order::AskForServer);
    }

    /// The server answers, and nobody knew that it does.
    pub(super) fn server_is_back(&mut self, turn: &mut Turn<'_>) {
        if let Some(lost) = self.lost.as_mut() {
            lost.is_back = true;
        }
        if self.has_error {
            self.go_on(turn);
        }
    }

    /// True: the server came back before the error showed, and the film goes on in its place.
    pub(super) fn is_spared_error(&mut self, turn: &Turn<'_>) -> bool {
        let is_spared = self.may_go_on(turn);
        if is_spared {
            self.later.push_back(Later::GoOn);
        }
        is_spared
    }

    fn may_go_on(&self, turn: &Turn<'_>) -> bool {
        let is_due = |lost: &Lost| {
            lost.waits && lost.is_back && lost.tries < MOST && turn.ms - lost.at <= WITHIN
        };
        self.is_here() && self.lost.as_ref().is_some_and(is_due)
    }

    /// As Retry does it, but that a film which was paused stays so.
    pub(super) fn go_on(&mut self, turn: &mut Turn<'_>) {
        if !self.may_go_on(turn) {
            return;
        }
        if let Some(lost) = self.lost.as_mut() {
            lost.waits = false;
            lost.tries += 1;
        }
        self.say(turn, "player: the server answers again; the film goes on");
        self.start_where_it_failed(turn, self.is_kept_paused);
    }
}
