//! A stream that only goes forward, opened anew where it broke off or where the server has let go of it.

use super::pipeline::{Flow, Input, Next, Who};
use super::reanchoring::{ReanchorSeek, RemountHls};
use super::recovering::Failed;
use super::starting::no_failure;
use super::{PlayerFlow, Turn};
use bale_core::film_opening::StreamKind;

/// So often, and anew once the connection has held for a while.
const MOST: u32 = 3;
const RENEWS_AFTER: i64 = 120_000;

impl PlayerFlow {
    pub(super) fn queue_reconnect(&mut self, turn: &mut Turn<'_>, film: u64, reason: &'static str) {
        if !self.is_current(film) {
            return;
        }
        let now = turn.ms;
        let Some(attempt) = self.attempt.as_mut() else {
            return;
        };
        let can_reanchor = attempt.can_reanchor();
        let Some(media) = attempt.media.as_mut() else {
            return;
        };
        if media.has_failed || media.is_reconnecting {
            return;
        }
        if now - attempt.reconnected_at > RENEWS_AFTER {
            attempt.reconnects = 0;
        }
        // One that never showed a picture has failed like any other.
        if !media.has_started || !can_reanchor || attempt.reconnects >= MOST {
            return self.queue_failure(turn, film, broken());
        }
        attempt.reconnects += 1;
        attempt.reconnected_at = now;
        media.is_reconnecting = true;
        self.enter(
            turn,
            Box::new(Reconnect {
                film,
                reason,
                has_failed: false,
                step: Step::Begin,
            }),
        );
    }
}

fn broken() -> Failed {
    Failed {
        is_network: true,
        lost_connection: true,
        ..Failed::default()
    }
}

struct Reconnect {
    film: u64,
    reason: &'static str,
    /// The ordinary recovery goes on from here.
    has_failed: bool,
    step: Step,
}

enum Step {
    Begin,
    Replaced,
}

impl Flow for Reconnect {
    fn who(&self) -> Who {
        Who::Reconnecting
    }

    fn go(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>, input: Input) -> Next {
        match self.step {
            Step::Begin => {
                let media = flows.mount(self.film).filter(|media| !media.has_failed);
                let Some(stream) = media.map(|media| media.stream) else {
                    return Next::DONE;
                };
                if !flows.is_current(self.film) {
                    return Next::DONE;
                }
                let source = flows.read_position(turn);
                let count = flows.attempt.as_ref().map_or(0, |a| a.reconnects);
                let reason = self.reason;
                let line = format!("player: progressive reconnect reason={reason} count={count}");
                flows.say(turn, line);
                self.step = Step::Replaced;
                // It ran dry while the viewer was playing, or Play asked for it: the replacement plays.
                Next::Call(if stream == StreamKind::Hls {
                    RemountHls::at(source, false)
                } else {
                    ReanchorSeek::at(self.film, source, false)
                })
            }
            Step::Replaced => {
                match no_failure(input) {
                    Ok(_) if flows.replacement.take().is_some() => {
                        let position = flows.read_position(turn);
                        flows.post_position(turn, position, false);
                    }
                    Ok(_) => self.has_failed = true,
                    Err(trouble) if flows.is_called_off(&trouble) => {}
                    Err(trouble) => {
                        flows.say_trouble(turn, "progressive reconnect", &trouble);
                        self.has_failed = true;
                    }
                }
                Next::DONE
            }
        }
    }

    fn released(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>) {
        if let Some(media) = flows.mount_mut(self.film) {
            media.is_reconnecting = false;
        }
        flows.tell_subtitles_clock(turn, true);
        let media = flows.attempt.as_ref().and_then(|a| a.media.as_ref());
        // Whichever film is there now.
        if let Some(film) = media.map(|m| m.number).filter(|_| self.has_failed) {
            flows.queue_failure(turn, film, broken());
        }
    }
}
