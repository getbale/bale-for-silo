//! Going on with a plan of the server's. Seven places do it, and differ (docs/player-flows.md, "Going on with a plan").

use bale_core::dotnet::is_blank;
use bale_core::playback_plan::PlaybackDecision;

use super::attempt::Play;
use super::errors::Trouble;
use super::order::NewPlanAnswer;
use super::world::{ControlsNews, NewsOfPlan};
use super::{PlayerFlow, Turn};

pub const FAILED: &str = "Playback failed. Please try again.";
pub const UNREACHABLE: &str = "Can't reach server — check your connection.";
const NO_SESSION: &str = "Playback start returned no session.";
const UNAVAILABLE: &str = "Playback is unavailable right now.";

/// What the viewer reads when it can't be played.
pub fn check_playable(decision: &PlaybackDecision) -> Result<(), String> {
    match decision.outcome.as_deref() {
        Some("playable")
            if !is_blank(decision.session_id.as_deref()) && decision.playback_plan.is_some() =>
        {
            Ok(())
        }
        Some("adaptation_unavailable") => {
            let terminal = decision.terminal.as_ref();
            let message = terminal.and_then(|terminal| terminal.message.as_deref());
            let message = message.map(str::trim).filter(|text| !text.is_empty());
            Err(message.unwrap_or(UNAVAILABLE).to_owned())
        }
        _ => Err(NO_SESSION.to_owned()),
    }
}

pub fn features(decision: &PlaybackDecision) -> Vec<String> {
    let features = decision.server_features.iter().flatten();
    features.flatten().cloned().collect()
}

impl PlayerFlow {
    /// The play goes on with the plan of this answer.
    pub(super) fn take_plan(
        &mut self,
        turn: &mut Turn<'_>,
        answer: NewPlanAnswer,
    ) -> Result<(), Trouble> {
        let attempt = self.attempt.as_mut();
        let Some(play) = attempt.and_then(|attempt| attempt.play.as_mut()) else {
            return Err(Trouble::impossible("This play has no server."));
        };
        let asked = turn.world.take_plan(play.number, answer.number)?;
        let features = features(&answer.decision);
        let Some(plan) = answer.decision.playback_plan else {
            return Err(Trouble::impossible("The answer has no plan."));
        };
        *play = Play {
            number: play.number,
            plan,
            asked,
            server_features: features,
            plans: play.plans + 1,
        };
        self.tell_plan(turn);
        Ok(())
    }

    /// The controls hear that the play has another plan or other tracks.
    pub(super) fn tell_plan(&mut self, turn: &mut Turn<'_>) {
        let Some(attempt) = self.attempt.as_ref() else {
            return;
        };
        let Some(play) = attempt.play.as_ref() else {
            return;
        };
        let news = NewsOfPlan {
            file: attempt.file.clone(),
            plan: play.plan.clone(),
            asked: play.asked.clone(),
        };
        self.tell(turn, ControlsNews::TakePlan(Box::new(news)));
    }

    /// The answer is one to go on with in the session that plays.
    pub(super) fn is_for_this_session(&self, decision: &PlaybackDecision) -> bool {
        let session = self.attempt.as_ref().and_then(|a| a.session.as_ref());
        check_playable(decision).is_ok() && decision.session_id.as_ref() == session
    }
}
