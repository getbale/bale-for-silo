//! The quality controller's own change: one question to the server, and the film of the new plan at the same place.

use bale_core::buffering::{AUTO_QUALITY, Controller, Replan};
use bale_core::player_session::attempt::NewPlan;
use bale_core::throughput::{MAX_KBPS, MIN_KBPS};

use super::errors::Trouble;
use super::opening::OpenFilm;
use super::pipeline::{Flow, Input, Next, Wait, Who};
use super::quality::{or_dash, quality_step};
use super::reanchoring::OpenedReplacement;
use super::recovering::{Failed, Recover};
use super::starting::no_failure;
use super::{PlayerFlow, Turn};

/// For each of two tries.
const ANSWERS_WITHIN: i64 = 15_000;

impl PlayerFlow {
    /// A lowering never waits behind another flow: it fails, and the controller tries again later. The viewer's wish for the
    /// full quality waits its turn, and so does a lowering for a start that ran out of time: the opening that it replaces may
    /// still be letting go.
    pub(super) fn change_quality(&mut self, turn: &mut Turn<'_>, change: Replan) {
        let is_restore =
            change.quality_preference == AUTO_QUALITY && change.bandwidth_estimate_kbps.is_none();
        let held = self.attempt.as_ref().filter(|a| a.held_start.is_some());
        let held = held.map(|attempt| attempt.number);
        if !is_restore && held.is_none() && self.pipeline.is_busy() {
            self.say(turn, "player: buffering replan busy");
            self.decide(turn, Controller::replan_refused);
            return;
        }
        // Seeks that are made while it waits are kept for it too.
        self.begin_replan_seeks();
        self.enter(
            turn,
            Box::new(ChangeQuality {
                change,
                is_restore,
                held,
                film: 0,
                is_paused: false,
                position: 0.0,
                has_asked_again: false,
                is_adopted: false,
                step: Step::Begin,
            }),
        );
    }
}

struct ChangeQuality {
    change: Replan,
    is_restore: bool,
    /// The attempt whose start this lowering is to save.
    held: Option<u64>,
    film: u64,
    is_paused: bool,
    position: f64,
    has_asked_again: bool,
    /// From then on the film before is gone.
    is_adopted: bool,
    step: Step,
}

enum Step {
    Begin,
    Answered,
    Mounted,
    Usable,
    /// A recovery has the rest.
    Last,
}

impl ChangeQuality {
    fn begin(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>) -> Next {
        flows.is_remounting = true;
        let attempt = (flows.attempt.as_ref()).filter(|a| a.play.is_some() && a.session.is_some());
        let media = attempt.and_then(|a| a.media.as_ref());
        let media = media.filter(|media| !media.has_failed && flows.is_current(media.number));
        let Some(film) = media.map(|media| media.number) else {
            flows.decide(turn, Controller::replan_refused);
            return self.recover_start(flows, turn);
        };
        self.film = film;
        self.is_paused = flows.is_paused(turn);
        self.position = flows.replan_seek_position(turn);
        let had_evidence = self.change.bandwidth_estimate_source.is_some();
        self.keep_evidence(flows.measured_kbps(turn));
        let is_gone = had_evidence && self.change.bandwidth_estimate_source.is_none();
        let line = format!(
            "player: buffering replan {} estimate={} source={} observed={}{}",
            if self.is_restore { "restore" } else { "lower" },
            or_dash(self.change.bandwidth_estimate_kbps),
            self.change.bandwidth_estimate_source.unwrap_or("-"),
            or_dash(self.change.observed_throughput_kbps),
            if is_gone { " evidence=gone" } else { "" },
        );
        flows.say(turn, line);
        let wanted = NewPlan::Quality {
            position: Some(self.position),
            step: quality_step(self.change.clone()),
        };
        self.ask(flows, turn, wanted)
    }

    /// The claim of a slow line goes out with the reading that it rests on, or not at all: on another network the server would
    /// learn the wrong thing.
    fn keep_evidence(&mut self, measured_kbps: Option<i32>) {
        if measured_kbps.is_none_or(|kbps| !(MIN_KBPS..=MAX_KBPS).contains(&kbps))
            && self.change.bandwidth_estimate_source.is_some()
        {
            self.change.bandwidth_estimate_source = None;
            self.change.observed_throughput_kbps = None;
        }
    }

    fn ask(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>, wanted: NewPlan) -> Next {
        let Some(asked) = flows.ask_new_plan(turn, wanted, None) else {
            return self.fail(flows, turn, &Trouble::stopped());
        };
        self.step = Step::Answered;
        let answer = Wait::answer(asked).while_attempt();
        Next::Wait(answer.within(turn, ANSWERS_WITHIN))
    }

    fn hear(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>, input: Input) -> Next {
        let answer = match flows.new_plan(input) {
            Ok(answer) => answer,
            Err(trouble) => {
                let has_no_answer = trouble.is_network || trouble.is_cancelled;
                if has_no_answer && !self.has_asked_again && !flows.is_attempt_over() {
                    self.has_asked_again = true;
                    let line = "player: buffering replan got no response; resending";
                    flows.say(turn, line);
                    return self.ask(flows, turn, NewPlan::Again {});
                }
                return self.fail(flows, turn, &trouble);
            }
        };
        let outcome = answer.decision.outcome.as_deref().unwrap_or_default();
        let line = format!("player: buffering replan outcome={outcome}");
        flows.say(turn, line);
        let is_sound = flows.mount(self.film).is_some_and(|m| !m.has_failed);
        let is_ours = is_sound && flows.is_current(self.film);
        if !is_ours || !flows.is_for_this_session(&answer.decision) {
            let line = "player: buffering replan refused; playback continues unchanged";
            flows.say(turn, line);
            flows.decide(turn, Controller::replan_failed);
            return self.recover_start(flows, turn);
        }
        // From here on it is a seek for everything that goes by the film's clock.
        flows.is_seeking = true;
        flows.close_for_remount(turn);
        if let Err(trouble) = flows.take_plan(turn, *answer) {
            return self.fail(flows, turn, &trouble);
        }
        let start = flows.place_remount(self.position);
        flows.adopt_plan(turn, true, self.change.bandwidth_estimate_kbps);
        self.is_adopted = true;
        // The film that ran out of time is gone, and with it its failure.
        flows.hold_start(None);
        flows.begin_loading(turn);
        self.step = Step::Mounted;
        Next::Call(OpenFilm::at(start, self.is_paused))
    }

    fn recover_start(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>) -> Next {
        self.step = Step::Last;
        match flows.recover_held_start(turn, self.held) {
            Some(recovery) => Next::Call(recovery),
            None => Next::DONE,
        }
    }

    fn fail(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>, trouble: &Trouble) -> Next {
        self.step = Step::Last;
        if flows.is_called_off(trouble) {
            if !self.is_adopted {
                flows.decide(turn, Controller::replan_failed);
            }
            return Next::DONE;
        }
        if flows.is_session_over(turn, trouble) {
            return Next::DONE;
        }
        flows.say_trouble(turn, "buffering replan", trouble);
        if self.is_adopted {
            // The film before is gone, as for a start that can't open.
            if flows.is_here() {
                return Next::Call(Recover::from(Failed::plainly(trouble)));
            }
            return Next::DONE;
        }
        flows.decide(turn, Controller::replan_failed);
        if flows.is_here() {
            self.recover_start(flows, turn)
        } else {
            Next::DONE
        }
    }
}

impl Flow for ChangeQuality {
    fn who(&self) -> Who {
        Who::ChangingQuality
    }

    fn go(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>, input: Input) -> Next {
        match self.step {
            Step::Begin => self.begin(flows, turn),
            Step::Answered => self.hear(flows, turn, input),
            Step::Mounted | Step::Usable => match no_failure(input) {
                Err(trouble) => self.fail(flows, turn, &trouble),
                Ok(_) if matches!(self.step, Step::Mounted) => {
                    self.step = Step::Usable;
                    Next::Call(Box::new(OpenedReplacement::default()))
                }
                Ok(_) => {
                    flows.replacement = None;
                    flows.show_tracks(turn);
                    Next::DONE
                }
            },
            Step::Last => Next::DONE,
        }
    }

    fn released(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>) {
        (flows.is_seeking, flows.is_remounting) = (false, false);
        // A seek that the new film didn't take goes on with what plays now.
        flows.end_replan_seeks(turn);
    }
}
