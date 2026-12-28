//! Before a film can be mounted, the player covers the page behind and that page's memory is free. The server is asked beside.

use super::beside::Beside;
use super::order::{Answer, Question};
use super::{PlayerFlow, Turn};

#[derive(Default)]
pub enum Room {
    /// Nobody waits for it: it is there, or the player is left.
    #[default]
    Ready,
    Fading {
        since: i64,
    },
    Freeing {
        since: i64,
        faded: i64,
    },
}

impl Room {
    pub fn is_ready(&self) -> bool {
        matches!(self, Self::Ready)
    }
}

impl PlayerFlow {
    pub(super) fn make_room(&mut self, turn: &mut Turn<'_>) {
        // What was asked for an earlier start of the visit no longer counts.
        self.forget_beside(Beside::Room);
        self.room = Room::Fading { since: turn.ms };
        self.ask_beside(turn, Question::Settled, Beside::Room);
    }

    pub(super) fn room_answered(&mut self, turn: &mut Turn<'_>, answer: Answer) {
        match std::mem::take(&mut self.room) {
            Room::Ready => {}
            Room::Fading { since } if self.is_here() => {
                self.room = Room::Freeing {
                    since,
                    faded: turn.ms,
                };
                self.ask_beside(turn, Question::FreeMemory, Beside::Room);
            }
            Room::Fading { .. } => {}
            Room::Freeing { since, faded } => {
                if matches!(answer, Answer::Is(false)) {
                    self.say(
                        turn,
                        "player: previous playback memory release still running",
                    );
                }
                let (fade, release) = (faded - since, turn.ms - faded);
                self.say(
                    turn,
                    format!("player: room | fade={fade}ms release={release}ms"),
                );
            }
        }
    }
}
