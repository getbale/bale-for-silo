//! The film switched its audio by itself, and the server hears of it afterwards: which track, and so which codec, plays now. That
//! waits until the film has moved on, so that the answer never meets a switch that is still at work.

use bale_core::player_session::attempt::NewPlan;

use super::errors::Trouble;
use super::pipeline::{Flow, Input, Next, Wait, Who};
use super::starting::no_failure;
use super::tracks::OPERATION;
use super::tracks_mount::MountTracks;
use super::{PlayerFlow, Turn};
use crate::player_face::facts::Media;

const LOOKS_EVERY: i64 = 250;
/// Seconds that the clock has to move. The film says that it plays before a declined switch has begun its restart.
const SETTLED_AFTER: f64 = 3.0;
const PAUSED_FOR: i64 = 3_000;
const GIVES_UP_AFTER: i64 = 20_000;
const ANSWERS_WITHIN: i64 = 5_000;

const STAYS: &str = "player: audio report timed out; the local switch stays";

/// A switch that the server hasn't heard of.
pub struct AudioReport {
    attempt: u64,
    film: u64,
    audio: i32,
    from: f64,
    waited: i64,
    pub looks_at: i64,
}

impl PlayerFlow {
    pub(super) fn begin_audio_report(
        &mut self,
        turn: &mut Turn<'_>,
        attempt: u64,
        film: u64,
        audio: i32,
    ) {
        let report = AudioReport {
            attempt,
            film,
            audio,
            from: turn.world.film(film).position,
            waited: 0,
            looks_at: turn.ms,
        };
        self.look_at_report(turn, report);
    }

    pub(super) fn look_at_audio_reports(&mut self, turn: &mut Turn<'_>) {
        let (due, waiting) = std::mem::take(&mut self.audio_reports)
            .into_iter()
            .partition(|report: &AudioReport| turn.ms >= report.looks_at);
        self.audio_reports = waiting;
        for report in due {
            self.look_at_report(turn, report);
        }
    }

    fn look_at_report(&mut self, turn: &mut Turn<'_>, mut report: AudioReport) {
        let has_player = self.mount(report.film).is_some_and(|m| m.has_player);
        let is_same = self.attempt_number() == Some(report.attempt);
        if !is_same || !has_player || !self.is_current(report.film) {
            return;
        }
        let now = turn.world.film(report.film);
        let has_moved = now.position >= report.from + SETTLED_AFTER;
        let has_settled = now.media == Media::Playing && has_moved
            || now.media == Media::Paused && report.waited >= PAUSED_FOR;
        if has_settled {
            return self.report_audio(turn, &report);
        }
        if report.waited >= GIVES_UP_AFTER {
            let line = "player: audio report skipped; the player did not settle";
            return self.say(turn, line);
        }
        report.waited += LOOKS_EVERY;
        report.looks_at = turn.ms + LOOKS_EVERY;
        self.audio_reports.push(report);
    }

    fn report_audio(&mut self, turn: &mut Turn<'_>, report: &AudioReport) {
        let play = self.attempt.as_ref().and_then(|a| a.play.as_ref());
        // Another change has told the server meanwhile.
        if play.is_none_or(|play| play.asked.audio_track_index != Some(report.audio)) {
            return;
        }
        if self.pipeline.is_busy() {
            let line = "player: audio report skipped; the player is busy";
            return self.say(turn, line);
        }
        self.begin_replan_seeks();
        self.enter(
            turn,
            Box::new(ReportAudio {
                film: report.film,
                audio: report.audio,
                step: Step::Begin,
            }),
        );
    }
}

/// A seek that is made meanwhile waits for it, but it is no seek itself.
struct ReportAudio {
    film: u64,
    audio: i32,
    step: Step,
}

enum Step {
    Begin,
    Answered,
    Mounted,
}

impl ReportAudio {
    fn ask(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>) -> Next {
        if !flows.is_current(self.film) {
            return Next::DONE;
        }
        let position = Some(flows.replan_seek_position(turn));
        let audio = self.audio;
        let lowered = flows.lowered_step(turn, OPERATION);
        let wanted = NewPlan::AudioReport { position, audio };
        let Some(asked) = flows.ask_new_plan(turn, wanted, lowered) else {
            return Next::DONE;
        };
        self.step = Step::Answered;
        let answer = Wait::answer(asked).while_attempt();
        Next::Wait(answer.within(turn, ANSWERS_WITHIN))
    }

    fn hear(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>, input: Input) -> Next {
        let answer = match flows.new_plan(input) {
            Ok(answer) => answer,
            Err(trouble) => return Self::fail(flows, turn, &trouble),
        };
        if !flows.is_current(self.film) {
            return Next::DONE;
        }
        if !flows.is_for_this_session(&answer.decision) {
            let outcome = answer.decision.outcome.as_deref().unwrap_or_default();
            let line =
                format!("player: audio report outcome={outcome} refused; the local switch stays");
            flows.say(turn, line);
            return Next::DONE;
        }
        // The server has made the change already, and stops serving what plays.
        if let Some(change) = answer.change {
            let plan = answer.decision.playback_plan.as_ref();
            let delivery = plan.and_then(|p| p.delivery.as_deref()).unwrap_or_default();
            let reason = plan.and_then(|p| p.decision_reason.as_deref());
            let reason = reason.unwrap_or_default();
            let line = format!(
                "player: audio report answer changes {change} delivery={delivery} reason={reason}; remounting"
            );
            flows.say(turn, line);
            (flows.is_seeking, flows.is_remounting) = (true, true);
            let is_paused = turn.world.film(self.film).media == Media::Paused;
            let position = flows.replan_seek_position(turn);
            self.step = Step::Mounted;
            return Next::Call(MountTracks::of(answer, None, position, is_paused));
        }
        if let Err(trouble) = flows.take_plan(turn, *answer) {
            return Self::fail(flows, turn, &trouble);
        }
        let audio = self.audio;
        flows.say(turn, format!("player: audio switch reported audio={audio}"));
        flows.show_tracks(turn);
        flows.read_debug_figures(turn);
        Next::DONE
    }

    fn fail(flows: &mut PlayerFlow, turn: &mut Turn<'_>, trouble: &Trouble) -> Next {
        if trouble.is_cancelled {
            flows.say(turn, STAYS);
        } else if !flows.is_session_over(turn, trouble) {
            flows.say_trouble(turn, "audio report", trouble);
        }
        Next::DONE
    }
}

impl Flow for ReportAudio {
    fn who(&self) -> Who {
        Who::ReportingAudio
    }

    fn go(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>, input: Input) -> Next {
        match self.step {
            Step::Begin => self.ask(flows, turn),
            Step::Answered => self.hear(flows, turn, input),
            Step::Mounted => match no_failure(input) {
                Ok(_) => Next::DONE,
                Err(trouble) => Self::fail(flows, turn, &trouble),
            },
        }
    }

    fn released(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>) {
        if let Step::Mounted = self.step {
            (flows.is_seeking, flows.is_remounting) = (false, false);
        }
        flows.end_replan_seeks(turn);
    }
}
