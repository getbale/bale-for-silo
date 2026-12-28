//! The same film mounted at another place: by a plan that the server makes for it, or by the plan that plays. Neither counts as a
//! recovery.

use bale_core::player_session::attempt::NewPlan;

use super::attempt::OpenFailure;
use super::errors::Trouble;
use super::opening::OpenFilm;
use super::order::{NewPlanAnswer, Order};
use super::pipeline::{Ended, Flow, Input, Next, Until, Wait, Who};
use super::renewing::Loss;
use super::starting::no_failure;
use super::timeline::{self, Timeline};
use super::{PlayerFlow, Turn};

const OPERATION: &str = "seek_reanchor";
/// The server has as long to answer, and the new film as long to open.
const ANSWERS_WITHIN: i64 = 10_000;
const OPENS_WITHIN: i64 = 15_000;

impl PlayerFlow {
    /// Asks for the same route from this second of the film on. None: there is nobody to ask.
    fn ask_reanchor(&mut self, turn: &mut Turn<'_>, source: f64) -> Option<Wait> {
        if self.is_debug_file() {
            return None;
        }
        let position = Some(source);
        // After a lowering the new plan goes on asking for it.
        let lowered = self.lowered_step(turn, OPERATION);
        let asked = self.ask_new_plan(turn, NewPlan::Seek { position }, lowered)?;
        let answer = Wait::answer(asked).while_attempt();
        Some(answer.within(turn, ANSWERS_WITHIN))
    }

    /// None: the server has another route for the place, or the session is over and something else goes on.
    fn hear_reanchor(
        &mut self,
        turn: &mut Turn<'_>,
        input: Input,
    ) -> Result<Option<Box<NewPlanAnswer>>, Trouble> {
        match self.new_plan(input) {
            Ok(answer) => Ok(Some(answer).filter(|answer| answer.keeps_route)),
            Err(trouble) => {
                let attempt = self.attempt_number().unwrap_or(0);
                let is_over = self.left_for_server_end(turn, attempt, &trouble)
                    || self.renewed_lost_session(turn, attempt, &trouble, Loss::Replan);
                if is_over { Ok(None) } else { Err(trouble) }
            }
        }
    }

    /// The film goes, and the play goes on with this plan. The quality controller hears of it as of every plan.
    fn adopt_reanchor(&mut self, turn: &mut Turn<'_>, answer: Box<NewPlanAnswer>) -> Ended {
        self.close_mount(turn);
        let kept = self.lowered_step(turn, OPERATION);
        self.take_plan(turn, *answer)?;
        self.adopt_plan(turn, false, kept.and_then(|k| k.bandwidth_estimate_kbps));
        Ok(())
    }
}

/// For a seek or a lost connection. Who called finds the film that opened in `PlayerFlow::replacement`.
pub struct ReanchorSeek {
    film: u64,
    /// A second of the film.
    source: f64,
    is_paused: bool,
    step: Step,
}

enum Step {
    Begin,
    Answered,
    Mounted,
}

impl ReanchorSeek {
    pub fn at(film: u64, source: f64, is_paused: bool) -> Box<dyn Flow> {
        Box::new(Self {
            film,
            source,
            is_paused,
            step: Step::Begin,
        })
    }

    fn rejected(flows: &PlayerFlow, turn: &mut Turn<'_>) -> Next {
        flows.say(turn, "player: seek reanchor rejected");
        Next::DONE
    }

    fn hear(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>, input: Input) -> Next {
        let answer = match flows.hear_reanchor(turn, input) {
            Ok(answer) => answer.filter(|_| flows.is_current(self.film)),
            Err(trouble) => return Next::End(Err(trouble)),
        };
        let Some(answer) = answer else {
            return Self::rejected(flows, turn);
        };
        flows.pause(turn);
        if let Err(trouble) = flows.adopt_reanchor(turn, answer) {
            return Next::End(Err(trouble));
        }
        let Some(plan) = flows.attempt.as_ref().and_then(|a| a.plan()) else {
            return Next::DONE;
        };
        // A remux begins at the keyframe before the place.
        let position = timeline::mount_source_start(plan, self.source);
        let start = timeline::mount_player_start(plan, Timeline::of(plan).player_start);
        flows.set_position(position);
        flows.begin_loading(turn);
        self.step = Step::Mounted;
        Next::Call(OpenFilm::at(start, self.is_paused))
    }
}

impl Flow for ReanchorSeek {
    fn who(&self) -> Who {
        Who::Seeking
    }

    fn go(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>, input: Input) -> Next {
        match self.step {
            Step::Begin => {
                flows.replacement = None;
                // The remux's own connection closes with its film.
                if flows.mount(self.film).is_some_and(|m| m.is_forward_only()) {
                    turn.world.order(Order::WarmConnection);
                }
                self.step = Step::Answered;
                match flows.ask_reanchor(turn, self.source) {
                    Some(answer) => Next::Wait(answer),
                    None => Self::rejected(flows, turn),
                }
            }
            Step::Answered => self.hear(flows, turn, input),
            Step::Mounted => opened(input),
        }
    }
}

/// HLS inside the server's window: the plan that plays, at the segment that holds the place. Nobody is asked.
pub struct RemountHls {
    /// A second of the film.
    target: f64,
    is_paused: bool,
    is_mounted: bool,
}

impl RemountHls {
    pub fn at(target: f64, is_paused: bool) -> Box<dyn Flow> {
        Box::new(Self {
            target,
            is_paused,
            is_mounted: false,
        })
    }
}

impl Flow for RemountHls {
    fn who(&self) -> Who {
        Who::Seeking
    }

    fn go(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>, input: Input) -> Next {
        if self.is_mounted {
            return opened(input);
        }
        flows.replacement = None;
        let timeline = flows.attempt.as_ref().map(|a| a.timeline());
        let start = timeline.and_then(|t| timeline::player_place(self.target, t, flows.duration));
        let Some(start) = start else {
            return Next::DONE;
        };
        flows.pause(turn);
        flows.close_mount(turn);
        flows.set_position(self.target);
        flows.begin_loading(turn);
        self.is_mounted = true;
        Next::Call(OpenFilm::at(start, self.is_paused))
    }
}

fn opened(input: Input) -> Next {
    match no_failure(input) {
        Ok(_) => Next::Become(Box::new(OpenedReplacement::default())),
        Err(trouble) => Next::End(Err(trouble)),
    }
}

/// Waits until the film that was just mounted can be used. It is then in `PlayerFlow::replacement`.
#[derive(Default)]
pub struct OpenedReplacement {
    film: Option<u64>,
}

impl Flow for OpenedReplacement {
    fn who(&self) -> Who {
        Who::Seeking
    }

    fn go(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>, input: Input) -> Next {
        let Some(film) = self.film else {
            flows.replacement = None;
            let media = flows.attempt.as_ref().and_then(|a| a.media.as_ref());
            let Some(film) = media.map(|media| media.number) else {
                return Next::DONE;
            };
            self.film = Some(film);
            let mounted = Wait::new(Until::Mounted(film)).while_mount(film);
            return Next::Wait(mounted.within(turn, OPENS_WITHIN));
        };
        if flows.is_mount_over(film) {
            return Next::End(Err(Trouble::cancelled()));
        }
        let is_usable = !matches!(input, Input::TimedOut)
            && flows.is_current(film)
            && (flows.mount(film)).is_some_and(|m| m.is_usable == Some(true) && !m.has_failed);
        flows.replacement = is_usable.then_some(film);
        Next::DONE
    }
}

/// The server refused the film's range: "reopen the stream at its current position". Nothing has played of it, so that this is
/// the plan's own source start.
pub struct RemountRefusedRange {
    film: u64,
    is_paused: bool,
    why: OpenFailure,
    asked: bool,
}

impl RemountRefusedRange {
    pub fn of(film: u64, is_paused: bool, why: OpenFailure) -> Box<dyn Flow> {
        Box::new(Self {
            film,
            is_paused,
            why,
            asked: false,
        })
    }

    fn refused(&self) -> Next {
        Next::End(Err(Trouble::of_film(self.why.failure)))
    }
}

impl Flow for RemountRefusedRange {
    fn who(&self) -> Who {
        Who::Starting
    }

    fn go(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>, input: Input) -> Next {
        if !self.asked {
            self.asked = true;
            flows.say(turn, "player: progressive range refused; reanchoring");
            let timeline = flows.attempt.as_ref().map(|a| a.timeline());
            let start = timeline.unwrap_or_default().source_start;
            return match flows.ask_reanchor(turn, start) {
                Some(answer) => Next::Wait(answer),
                None => self.refused(),
            };
        }
        let answer = match flows.hear_reanchor(turn, input) {
            Ok(answer) => answer,
            Err(trouble) => return Next::End(Err(trouble)),
        };
        // Back came, or its time to start ran out, while the server answered.
        if flows.is_mount_over(self.film) {
            return Next::End(Err(Trouble::stopped()));
        }
        let Some(answer) = answer else {
            return self.refused();
        };
        if let Err(trouble) = flows.adopt_reanchor(turn, answer) {
            return Next::End(Err(trouble));
        }
        Next::Become(OpenFilm::after_refused_range(self.is_paused))
    }
}
