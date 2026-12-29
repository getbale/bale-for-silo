//! Play and pause, whichever way they come: a key, the controls, the system's media controls or the debug server.

use super::build::describe_place;
use super::pipeline::{Flow, Input, Next, Until, Wait, Who};
use super::{PlayerFlow, Turn};
use crate::player_face::facts::Media;

const CHANGES_WITHIN: i64 = 10_000;

// What became of it, for the log and the debug server.
pub const OK: &str = "200 OK";
pub const CONFLICT: &str = "409 Conflict";
pub const BUSY: &str = "player is changing its playback pipeline\n";

const STOPPED: &str = "player stopped during playback control\n";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    Play,
    Pause,
    Toggle,
}

impl Control {
    pub fn word(self) -> &'static str {
        match self {
            Self::Play => "Play",
            Self::Pause => "Pause",
            Self::Toggle => "Toggle",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) enum By {
    /// The log says which way it came.
    Viewer(&'static str),
    #[cfg(any(test, feature = "debug-probes"))]
    DebugServer(super::order::Number),
}

impl PlayerFlow {
    pub(super) fn control_playback(
        &mut self,
        turn: &mut Turn<'_>,
        control: Control,
        route: &'static str,
    ) {
        self.enter_control(turn, control, By::Viewer(route));
    }

    /// It never waits behind an opening, another plan or a seek, nor races a remount.
    pub(super) fn enter_control(&mut self, turn: &mut Turn<'_>, control: Control, by: By) {
        if self.pipeline.is_busy() {
            return self.control_ended(turn, control, by, (CONFLICT, BUSY.to_owned()));
        }
        self.enter(
            turn,
            Box::new(ControlPlayback {
                control,
                by,
                film: 0,
                is_pause: false,
                waits: false,
                answer: None,
            }),
        );
    }

    fn control_ended(
        &mut self,
        turn: &mut Turn<'_>,
        control: Control,
        by: By,
        (status, body): (&'static str, String),
    ) {
        match by {
            #[cfg(any(test, feature = "debug-probes"))]
            By::DebugServer(number) => self.reply(number, status, body),
            By::Viewer(_) if status == OK => {}
            By::Viewer(route) => {
                let (control, body) = (control.word(), body.trim());
                let line =
                    format!("player: transport {route} {control} not applied: {status} {body}");
                self.say(turn, line);
            }
        }
    }
}

struct ControlPlayback {
    control: Control,
    by: By,
    film: u64,
    is_pause: bool,
    waits: bool,
    answer: Option<(&'static str, String)>,
}

impl ControlPlayback {
    fn refuse(&mut self, why: &str) -> Next {
        self.answer = Some((CONFLICT, why.to_owned()));
        Next::DONE
    }

    fn target(&self) -> Media {
        if self.is_pause {
            Media::Paused
        } else {
            Media::Playing
        }
    }

    fn begin(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>) -> Next {
        let attempt = flows.attempt.as_ref().filter(|a| a.is_attached);
        let media = attempt.and_then(|a| a.media.as_ref());
        let media = media.filter(|m| m.has_player && !m.has_failed && flows.is_current(m.number));
        let Some(media) = media else {
            return self.refuse("no active player pipeline\n");
        };
        self.film = media.number;
        let now = turn.world.film(self.film).media;
        // What it says of itself while it opens doesn't count, but a film that was opened paused does.
        let is_running = matches!(now, Media::Playing | Media::Paused | Media::Buffering);
        if !media.is_open || !media.has_started || !is_running {
            return self.refuse("player is still loading or buffering from open\n");
        }
        self.is_pause = match self.control {
            Control::Play => false,
            Control::Pause => true,
            Control::Toggle => now != Media::Paused,
        };
        if now != self.target() {
            flows.run_film(turn, !self.is_pause);
        }
        if turn.world.film(self.film).media == self.target() {
            return self.finish(flows, turn);
        }
        self.waits = true;
        let changed = Wait::new(Until::Runs(self.film, self.target())).while_mount(self.film);
        Next::Wait(changed.within(turn, CHANGES_WITHIN))
    }

    fn finish(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>) -> Next {
        let is_sound = flows.mount(self.film).is_some_and(|m| !m.has_failed);
        if !is_sound || !flows.is_current(self.film) {
            return self.refuse(STOPPED);
        }
        flows.is_kept_paused = self.is_pause;
        flows.update_playback(turn, self.film);
        let source = flows.read_position(turn);
        flows.read_debug_figures(turn);
        flows.post_position(turn, source, self.is_pause);
        let now = turn.world.film(self.film);
        self.answer = Some((OK, describe_place(source, now.position, now.media)));
        Next::DONE
    }
}

impl Flow for ControlPlayback {
    fn who(&self) -> Who {
        Who::PlayingOrPausing
    }

    fn go(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>, input: Input) -> Next {
        if !self.waits {
            return self.begin(flows, turn);
        }
        if flows.is_mount_over(self.film) {
            return self.refuse(STOPPED);
        }
        if let Input::TimedOut = input {
            let body = "player did not change playback state within 10 seconds\n";
            self.answer = Some(("408 Request Timeout", body.to_owned()));
            return Next::DONE;
        }
        if turn.world.film(self.film).media != self.target() {
            return self.refuse(STOPPED);
        }
        self.finish(flows, turn)
    }

    fn released(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>) {
        if let Some(answer) = self.answer.take() {
            flows.control_ended(turn, self.control, self.by, answer);
        }
    }
}
