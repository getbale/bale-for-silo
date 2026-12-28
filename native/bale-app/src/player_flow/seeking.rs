//! One seek. A stream that has the place goes there itself. Any other film is mounted anew, by the plan that plays or by one
//! that the server makes for the place.

use bale_core::film_opening::StreamKind;
use bale_core::playback_stats::labels::trimmed_number;

use super::debug::{BUSY, CONFLICT, OK};
use super::errors::Trouble;
use super::order::{FilmOrder, Number, Order};
use super::pipeline::{Flow, Input, Next, Until, Wait, Who};
use super::reanchoring::{ReanchorSeek, RemountHls};
use super::starting::no_failure;
use super::{PlayerFlow, Turn, is_debug_build, timeline};
use crate::player_face::facts::Media;

/// A seek is no longer waited for. The watchdog goes on watching it.
const LANDS_WITHIN: i64 = 10_000;

/// Nothing has to move for less.
const NO_DISTANCE: f64 = 0.000_001;

/// What became of a seek.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Outcome {
    Completed {
        source: f64,
        player: f64,
        media: Media,
    },
    Busy,
    Unavailable,
    InvalidPosition,
    TimedOut,
    Stopped,
    Failed(i32),
    /// A change of quality or tracks has the film. The seek waits for the stream that it brings.
    Deferred,
}

impl Outcome {
    /// The log's word for it.
    pub fn word(self) -> &'static str {
        match self {
            Self::Completed { .. } => "Completed",
            Self::Busy => "Busy",
            Self::Unavailable => "Unavailable",
            Self::InvalidPosition => "InvalidPosition",
            Self::TimedOut => "TimedOut",
            Self::Stopped => "Stopped",
            Self::Failed(_) => "Failed",
            Self::Deferred => "Deferred",
        }
    }
}

/// Who hears of its end.
#[derive(Clone, Copy, Debug, PartialEq)]
enum By {
    /// The queue of skips.
    Skips,
    DebugServer(Number),
}

pub struct Seek {
    /// A second of the film.
    target: f64,
    /// The film stays paused there, whatever it did.
    pauses: bool,
    by: By,
    is_paused: bool,
    film: u64,
    outcome: Outcome,
    step: Step,
}

enum Step {
    Begin,
    Replaced,
    Landed,
}

impl Seek {
    pub fn by_skips(target: f64) -> Self {
        Self::new(target, false, By::Skips)
    }

    pub fn by_debug_server(target: f64, pauses: bool, number: Number) -> Self {
        Self::new(target, pauses, By::DebugServer(number))
    }

    fn new(target: f64, pauses: bool, by: By) -> Self {
        Self {
            target,
            pauses,
            by,
            is_paused: false,
            film: 0,
            outcome: Outcome::Stopped,
            step: Step::Begin,
        }
    }

    fn end(&mut self, outcome: Outcome) -> Next {
        self.outcome = outcome;
        Next::DONE
    }

    fn begin(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>) -> Next {
        flows.is_seeking = true;
        let media = flows.attempt.as_ref().and_then(|a| a.media.as_ref());
        let Some(media) = media.filter(|m| m.is_sound() && flows.is_current(m.number)) else {
            return self.end(Outcome::Unavailable);
        };
        self.film = media.number;
        let (stream, is_forward_only) = (media.stream, media.is_forward_only());
        if !timeline::is_place(self.target, flows.duration) {
            return self.end(Outcome::InvalidPosition);
        }
        if let Some(attempt) = flows.attempt.as_mut() {
            // It goes back into the film that a skip had ended.
            attempt.ended_at = None;
        }
        let now = turn.world.film(self.film);
        self.is_paused = self.pauses || now.media == Media::Paused;
        let has_ranges = !is_forward_only && now.duration > 0.0 && now.duration.is_finite();
        let way = self.way(flows, stream, is_forward_only, has_ranges);
        if is_debug_build() {
            self.log_begin(flows, turn, has_ranges, way);
        }
        self.step = Step::Replaced;
        match way {
            Way::Native => self.move_clock(flows, turn),
            Way::Remount => Next::Call(RemountHls::at(self.target, self.is_paused)),
            Way::Reanchor => {
                let can_reanchor = flows.attempt.as_ref().is_some_and(|a| a.can_reanchor());
                if !can_reanchor {
                    return self.end(Outcome::Unavailable);
                }
                Next::Call(ReanchorSeek::at(self.film, self.target, self.is_paused))
            }
        }
    }

    /// What a growing HLS list says of its ranges is what has been made, not where a seek lands: only the server's own window
    /// counts. HLS only goes forward, so that a place inside the window is mounted by the same plan.
    fn way(
        &self,
        flows: &PlayerFlow,
        stream: StreamKind,
        is_forward_only: bool,
        has_ranges: bool,
    ) -> Way {
        let plan = flows.attempt.as_ref().and_then(|a| a.plan());
        let can_seek = |can| plan.is_some_and(|p| timeline::can_seek(p, self.target, stream, can));
        let is_forward_hls = stream == StreamKind::Hls && is_forward_only;
        if is_forward_hls && can_seek(true) {
            Way::Remount
        } else if !is_forward_hls && can_seek(has_ranges) {
            Way::Native
        } else {
            Way::Reanchor
        }
    }

    fn log_begin(&self, flows: &PlayerFlow, turn: &mut Turn<'_>, has_ranges: bool, way: Way) {
        let offset = flows.mount(self.film).map_or(0.0, |m| m.timeline.offset);
        let now = turn.world.film(self.film).position;
        let [target, player, offset] = [self.target, now, offset].map(trimmed_number);
        let (ranges, action) = (u8::from(has_ranges), way.word());
        let line = format!(
            "player: seek target={target} player={player} offset={offset} ranges={ranges} action={action}"
        );
        flows.say(turn, line);
    }

    fn move_clock(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>) -> Next {
        let Some(place) = self.player_place(flows) else {
            return self.end(Outcome::InvalidPosition);
        };
        flows.note_seek_runs(turn, self.film, true);
        if self.is_paused {
            flows.pause(turn);
        }
        if (turn.world.film(self.film).position - place).abs() <= NO_DISTANCE {
            return self.landed(flows, turn);
        }
        if let Some(media) = flows.mount_mut(self.film) {
            media.seek = None;
        }
        if flows.begin_watching_seek(turn, self.film, place, self.target, self.is_paused) {
            turn.world
                .order(Order::Film(self.film, FilmOrder::Seek(place)));
        }
        self.step = Step::Landed;
        let landed = Wait::new(Until::SeekEnded(self.film));
        Next::Wait(landed.within(turn, LANDS_WITHIN).while_mount(self.film))
    }

    fn player_place(&self, flows: &PlayerFlow) -> Option<f64> {
        let timeline = flows.mount(self.film)?.timeline;
        timeline::player_place(self.target, timeline, flows.duration)
    }

    /// The replacement is at the place already. A seek of the player's own would only jump away from it as its clock moves.
    fn hear_replacement(
        &mut self,
        flows: &mut PlayerFlow,
        turn: &mut Turn<'_>,
        input: Input,
    ) -> Next {
        if let Err(trouble) = no_failure(input) {
            return self.fail(flows, turn, &trouble);
        }
        let Some(film) = flows.replacement.take() else {
            return self.end(Outcome::Unavailable);
        };
        self.film = film;
        if self.player_place(flows).is_none() {
            return self.end(Outcome::InvalidPosition);
        }
        flows.note_seek_runs(turn, film, true);
        if self.is_paused {
            flows.pause(turn);
        }
        self.landed(flows, turn)
    }

    fn hear_landing(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>, input: Input) -> Next {
        if flows.is_mount_over(self.film) {
            return self.end(Outcome::Stopped);
        }
        if let Input::TimedOut = input {
            return self.end(Outcome::TimedOut);
        }
        match flows.mount(self.film).and_then(|media| media.seek) {
            // A seek that the player refuses fails as such, instead of being waited for.
            Some(Err(hresult)) => self.fail(flows, turn, &Trouble::of_hresult(hresult)),
            _ => self.landed(flows, turn),
        }
    }

    fn landed(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>) -> Next {
        let is_sound = flows.mount(self.film).is_some_and(|m| !m.has_failed);
        if !is_sound || !flows.is_current(self.film) {
            return self.end(Outcome::Stopped);
        }
        if self.is_paused {
            flows.pause(turn);
        }
        let source = flows.read_position(turn);
        flows.update_playback(turn, self.film);
        flows.note_seek_runs(turn, self.film, false);
        flows.read_debug_figures(turn);
        let now = turn.world.film(self.film);
        if is_debug_build() {
            let [source, player] = [source, now.position].map(trimmed_number);
            let line = format!("player: seek completed source={source} player={player}");
            flows.say(turn, line);
        }
        // Where it really landed, even if that is no way off.
        flows.post_position(turn, source, self.is_paused);
        self.end(Outcome::Completed {
            source,
            player: now.position,
            media: now.media,
        })
    }

    fn fail(&mut self, flows: &PlayerFlow, turn: &mut Turn<'_>, trouble: &Trouble) -> Next {
        if trouble.is_cancelled {
            return self.end(Outcome::Stopped);
        }
        flows.say_trouble(turn, "seek", trouble);
        self.end(Outcome::Failed(trouble.hresult))
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Way {
    Native,
    Remount,
    Reanchor,
}

impl Way {
    fn word(self) -> &'static str {
        match self {
            Self::Native => "native",
            Self::Remount => "remount",
            Self::Reanchor => "reanchor",
        }
    }
}

impl Flow for Seek {
    fn who(&self) -> Who {
        Who::Seeking
    }

    fn go(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>, input: Input) -> Next {
        match self.step {
            Step::Begin => self.begin(flows, turn),
            Step::Replaced => self.hear_replacement(flows, turn, input),
            Step::Landed => self.hear_landing(flows, turn, input),
        }
    }

    fn released(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>) {
        flows.note_seek_runs(turn, self.film, false);
        flows.is_seeking = false;
        // Whatever became of it: what the subtitles count from is out of date.
        flows.tell_subtitles_clock(turn, true);
        flows.seek_ended(turn, self.by, self.outcome);
    }
}

impl PlayerFlow {
    /// A seek never waits behind an opening or a recovery. During a change of quality or tracks it is kept for the stream that
    /// the change brings (silo-server 4a73f48, d22e55f).
    pub(super) fn enter_seek(&mut self, turn: &mut Turn<'_>, seek: Seek) {
        if !self.pipeline.is_busy() {
            return self.enter(turn, Box::new(seek));
        }
        let outcome = if self.skips.is_replanning() {
            self.keep_seek(turn, seek.target);
            Outcome::Deferred
        } else {
            Outcome::Busy
        };
        self.seek_ended(turn, seek.by, outcome);
    }

    fn seek_ended(&mut self, turn: &mut Turn<'_>, by: By, outcome: Outcome) {
        match by {
            By::Skips => self.skip_ended(turn, outcome),
            By::DebugServer(number) => {
                let (status, body) = debug_answer(outcome);
                self.reply(number, status, body);
            }
        }
    }

    /// The debug server's frame log leaves out what a seek does to the picture.
    fn note_seek_runs(&mut self, turn: &mut Turn<'_>, film: u64, runs: bool) {
        if is_debug_build() && self.seeking_film.is_some() != runs {
            self.seeking_film = runs.then_some(film);
            turn.world.order(Order::NoteSeek { film, runs });
        }
    }
}

fn debug_answer(outcome: Outcome) -> (&'static str, String) {
    let (status, body) = match outcome {
        Outcome::Completed {
            source,
            player,
            media,
        } => return (OK, describe_place(source, player, media)),
        Outcome::Busy => (CONFLICT, BUSY),
        Outcome::Deferred => (
            "202 Accepted",
            "a quality or track change is in flight; its stream starts at this seek or the seek follows it\n",
        ),
        Outcome::Unavailable => (
            CONFLICT,
            "no active seekable player pipeline or supported reanchor\n",
        ),
        Outcome::InvalidPosition => (
            "400 Bad Request",
            "position is outside the current source timeline\n",
        ),
        Outcome::TimedOut => (
            "408 Request Timeout",
            "player seek did not complete within 10 seconds\n",
        ),
        Outcome::Stopped => (CONFLICT, "player stopped during seek\n"),
        Outcome::Failed(hresult) => {
            let body = format!("seek failed hr=0x{hresult:08X}\n");
            return ("500 Internal Server Error", body);
        }
    };
    (status, body.to_owned())
}

/// What the debug server says after a seek, play or pause.
pub fn describe_place(source: f64, player: f64, media: Media) -> String {
    let [source, player] = [source, player].map(trimmed_number);
    format!("Position: source={source}s player={player}s state={media:?}\n")
}
