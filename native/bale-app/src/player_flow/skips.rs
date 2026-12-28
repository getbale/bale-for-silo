//! The queue of seeks. Presses while a seek runs build on the place that was asked for last, never on the film's clock, and
//! only the newest one waits. A change of quality or tracks keeps them for the stream that it brings.

use bale_core::playback_plan::PlaybackPlan;

use super::seeking::{Outcome, Seek};
use super::world::ControlsNews;
use super::{Later, PlayerFlow, Turn, timeline};

#[derive(Default)]
pub struct Skips {
    pub is_running: bool,
    /// The place that waits.
    pub pending: Option<f64>,
    /// The place that was asked for last, which the controls show.
    pub target: Option<f64>,
    /// Changes of quality or tracks that have the pipeline or wait for it.
    replans: u32,
    /// The queue goes on once they are through.
    waits_for_replan: bool,
}

impl Skips {
    pub fn is_replanning(&self) -> bool {
        self.replans > 0
    }

    fn keep(&mut self, place: f64) {
        self.pending = Some(place);
        self.target = Some(place);
    }
}

impl PlayerFlow {
    /// A seek that is made now goes into the queue: something plays, or the queue or a change of the stream is at work.
    pub(super) fn can_seek(&self) -> bool {
        self.attempt.as_ref().is_some_and(|attempt| {
            let is_shown = attempt.media.as_ref().is_some_and(|m| m.is_shown());
            attempt.is_attached && (self.skips.is_running || self.skips.is_replanning() || is_shown)
        })
    }

    pub(super) fn queue_seek(&mut self, turn: &mut Turn<'_>, place: f64) {
        if self.is_here() && self.can_seek() {
            self.keep_seek(turn, place);
        }
    }

    pub(super) fn keep_seek(&mut self, turn: &mut Turn<'_>, place: f64) {
        self.skips.keep(place);
        if !self.skips.is_running {
            self.run_skips(turn);
        }
    }

    fn run_skips(&mut self, turn: &mut Turn<'_>) {
        self.skips.is_running = true;
        self.go_on_skipping(turn);
    }

    pub(super) fn go_on_skipping(&mut self, turn: &mut Turn<'_>) {
        let next = self.skips.pending.filter(|_| self.is_here());
        let Some(place) = next else {
            return self.end_skips(turn);
        };
        self.skips.pending = None;
        self.enter_seek(turn, Seek::by_skips(place));
    }

    pub(super) fn skip_ended(&mut self, turn: &mut Turn<'_>, outcome: Outcome) {
        match outcome {
            Outcome::Completed { .. } => self.go_on_skipping(turn),
            Outcome::Deferred => self.skips.waits_for_replan = true,
            _ => {
                let word = outcome.word();
                self.say(turn, format!("player: skip not completed outcome={word}"));
                self.tell(turn, ControlsNews::HideSkipFeedback);
                self.end_skips(turn);
            }
        }
    }

    fn end_skips(&mut self, turn: &mut Turn<'_>) {
        (self.skips.pending, self.skips.target) = (None, None);
        // A skip ended the film while this seek ran: the stream that it landed on stays paused.
        if (self.attempt.as_ref()).is_some_and(|attempt| attempt.ended_at.is_some()) {
            self.pause(turn);
        }
        self.skips.is_running = false;
    }

    /// From here on a seek is kept instead of being refused, until [`Self::end_replan_seeks`].
    pub(super) fn begin_replan_seeks(&mut self) {
        self.skips.replans += 1;
    }

    /// The change is through, whatever came of it. A seek that its stream didn't take goes on with what plays now.
    pub(super) fn end_replan_seeks(&mut self, turn: &mut Turn<'_>) {
        self.skips.replans = self.skips.replans.saturating_sub(1);
        if self.skips.is_replanning() {
            return;
        }
        if std::mem::take(&mut self.skips.waits_for_replan) {
            self.later.push_back(Later::GoOnSkipping);
        } else if self.skips.pending.is_some() && !self.skips.is_running {
            self.run_skips(turn);
        }
    }

    /// Where a change of quality or tracks has the film go on: the newest seek that waits or hasn't landed, else the clock.
    pub(super) fn replan_seek_position(&mut self, turn: &Turn<'_>) -> f64 {
        if self.skips.pending.is_none()
            && let Some(place) = self.unlanded_seek()
        {
            self.skips.keep(place);
        }
        let pending = self.skips.pending;
        pending.unwrap_or_else(|| self.read_position(turn))
    }

    /// The place at which the new plan's film opens. It takes the seek that waits if it can begin there. Else the seek follows
    /// once it plays.
    pub(super) fn take_replan_seek(&mut self, plan: &PlaybackPlan, requested: f64) -> f64 {
        let taken = self.skips.pending.filter(|p| timeline::starts_at(plan, *p));
        if taken.is_some() {
            self.skips.pending = None;
        }
        taken.unwrap_or(requested)
    }
}
