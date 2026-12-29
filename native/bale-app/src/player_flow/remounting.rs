//! The plan that failed, on another way through the console.

use bale_core::player_session::contract::Failure;

use super::errors::Trouble;
use super::opening::OpenFilm;
use super::order::Question;
use super::pipeline::{Flow, Input, Next, Wait, Who};
use super::recovering::{Failed, Recover};
use super::starting::no_failure;
use super::{PlayerFlow, Turn, timeline};

/// The attempt's plan once more, on the way that was marked for it, from the same place. An open that fails takes the one new
/// plan.
pub struct RemountSamePlan {
    position: f64,
    why: &'static str,
    failure: Option<Failure>,
    step: RemountStep,
}

enum RemountStep {
    Begin,
    DisplayRestored,
    Mounted,
}

impl RemountSamePlan {
    pub fn at(position: f64, why: &'static str, failure: Option<Failure>) -> Box<dyn Flow> {
        Box::new(Self {
            position,
            why,
            failure,
            step: RemountStep::Begin,
        })
    }
}

impl Flow for RemountSamePlan {
    fn who(&self) -> Who {
        Who::Recovering
    }

    fn go(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>, input: Input) -> Next {
        match self.step {
            RemountStep::Begin => {
                flows.clear_for_recovery(turn);
                self.step = RemountStep::DisplayRestored;
                Next::Wait(Wait::answer(flows.ask(turn, Question::RestoreDisplay)))
            }
            RemountStep::DisplayRestored => {
                if flows.is_attempt_over() {
                    return Next::End(Err(Trouble::stopped()));
                }
                flows.say(turn, self.why);
                self.step = RemountStep::Mounted;
                let plan = flows.attempt.as_ref().and_then(|a| a.plan());
                let start = plan.map_or(0.0, |plan| timeline::mount_at(plan, self.position));
                Next::Call(OpenFilm::at(start, flows.is_kept_paused))
            }
            RemountStep::Mounted => {
                let Err(trouble) = no_failure(input) else {
                    return Next::DONE;
                };
                if flows.is_attempt_over() {
                    return Next::End(Err(trouble));
                }
                flows.say_trouble(turn, "open", &trouble);
                Next::Become(Recover::from(Failed {
                    failure: self.failure.take(),
                    ..Failed::plainly(&trouble)
                }))
            }
        }
    }
}
