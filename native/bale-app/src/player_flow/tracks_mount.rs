//! Another film for other tracks, at the place of the one that plays.

use super::opening::OpenFilm;
use super::order::NewPlanAnswer;
use super::pipeline::{Flow, Input, Next, Who};
use super::reanchoring::OpenedReplacement;
use super::starting::no_failure;
use super::{PlayerFlow, Turn};

/// Mounts the server's answer to a change of tracks in the place of the film that plays.
pub struct MountTracks {
    answer: Option<Box<NewPlanAnswer>>,
    lowered: Option<i32>,
    position: f64,
    is_paused: bool,
    step: MountStep,
}

enum MountStep {
    Begin,
    Mounted,
    Usable,
}

impl MountTracks {
    pub fn of(
        answer: Box<NewPlanAnswer>,
        lowered: Option<i32>,
        position: f64,
        is_paused: bool,
    ) -> Box<dyn Flow> {
        Box::new(Self {
            answer: Some(answer),
            lowered,
            position,
            is_paused,
            step: MountStep::Begin,
        })
    }

    fn begin(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>) -> Next {
        flows.close_for_remount(turn);
        let Some(answer) = self.answer.take() else {
            return Next::DONE;
        };
        if let Err(trouble) = flows.take_plan(turn, *answer) {
            return Next::End(Err(trouble));
        }
        let start = flows.place_remount(self.position);
        flows.adopt_plan(turn, false, self.lowered);
        flows.begin_loading(turn);
        self.step = MountStep::Mounted;
        Next::Call(OpenFilm::at(start, self.is_paused))
    }
}

impl Flow for MountTracks {
    fn who(&self) -> Who {
        Who::ChangingTracks
    }

    fn go(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>, input: Input) -> Next {
        if let MountStep::Begin = self.step {
            return self.begin(flows, turn);
        }
        if let Err(trouble) = no_failure(input) {
            return Next::End(Err(trouble));
        }
        if let MountStep::Mounted = self.step {
            self.step = MountStep::Usable;
            return Next::Call(Box::new(OpenedReplacement::default()));
        }
        flows.replacement = None;
        flows.show_tracks(turn);
        Next::DONE
    }
}
