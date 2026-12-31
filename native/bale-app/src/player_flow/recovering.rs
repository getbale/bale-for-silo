//! What follows when a film fails: the same plan on another way, once another plan of the server's, then the error.

use bale_core::av1_decoder::{RemountArgs, remount_on_dav1d};
use bale_core::display::requires_hdr10;
use bale_core::dolby_vision7;
use bale_core::playback_plan::PlaybackDecision;
use bale_core::player_session::attempt::NewPlan;
use bale_core::player_session::contract::Failure;
use bale_core::player_session::withdraw::FailedRoute;
use bale_core::route::RouteDecision;
use bale_core::software_decode::AUDIO_CODECS;
use bale_core::tone_map::requires_tone_map;

use super::adoption::{FAILED, check_playable};
use super::closing::{AttachSession, StopSession};
use super::error_screen::ShowError;
use super::errors::{self, FailureKind, Trouble, kind_of};
use super::opening::OpenFilm;
use super::order::{Answer, NewPlanAnswer, Order, Question};
use super::pipeline::{Flow, Input, Next, Wait, Who};
use super::remounting::RemountSamePlan;
use super::renewing::Loss;
use super::starting::no_failure;
use super::timeline;
use super::world::{ControlsNews, SubtitleCall};
use super::{PlayerFlow, Turn};

/// A connection that gave up gets the same plan again so often, and anew after so long.
const STALL_REMOUNTS: u32 = 1;
const STALL_REMOUNTS_RENEW_AFTER: i64 = 120_000;

/// How a film failed.
#[derive(Clone, Debug, Default)]
pub struct Failed {
    pub hresult: i32,
    pub is_decoder: bool,
    pub is_network: bool,
    /// The connection was gone, not refused: a film that ends so may go on by itself.
    pub lost_connection: bool,
    /// The display refused HDR10.
    pub hdr_output: bool,
    /// What the server is told, where the player knows more than the engine says.
    pub failure: Option<Failure>,
}

impl Failed {
    pub fn by(trouble: &Trouble) -> Self {
        Self {
            failure: trouble.failure.as_deref().cloned(),
            ..Self::plainly(trouble)
        }
    }

    /// As a flow that mounts hands it on: it says nothing of what the server could be told.
    pub fn plainly(trouble: &Trouble) -> Self {
        Self {
            hresult: trouble.hresult,
            is_network: trouble.is_network,
            lost_connection: trouble.can_pass,
            ..Self::default()
        }
    }

    pub fn because(failure: Failure) -> Self {
        Self {
            failure: Some(failure),
            ..Self::default()
        }
    }

    fn kind(&self) -> FailureKind {
        kind_of(self.failure.as_ref())
    }

    /// It says nothing about what the console can do, so that the next plan may promise the same.
    fn keeps_claims(&self) -> bool {
        matches!(
            self.kind(),
            FailureKind::StartBudget | FailureKind::StuckSeek | FailureKind::TransportStall
        )
    }
}

impl PlayerFlow {
    /// A mount fails once. What failed it first is recovered from.
    pub(super) fn queue_failure(&mut self, turn: &mut Turn<'_>, film: u64, failed: Failed) {
        if !self.is_current(film) {
            return;
        }
        let Some(media) = self.mount_mut(film).filter(|media| !media.has_failed) else {
            return;
        };
        media.has_failed = true;
        media.is_usable.get_or_insert(false);
        self.pause(turn);
        self.enter(
            turn,
            Box::new(RecoverFilm {
                film,
                failed: Some(failed),
                is_done: false,
            }),
        );
    }

    fn is_held_by_lowering(&self) -> bool {
        (self.attempt.as_ref()).is_some_and(|attempt| attempt.is_held_by_lowering())
    }

    /// The next mount of the same plan takes another way through the console, and which.
    fn same_plan_again(&mut self, turn: &mut Turn<'_>, failed: &Failed) -> Option<&'static str> {
        let attempt = self.attempt.as_mut()?;
        let kind = failed.kind();
        if kind == FailureKind::TransportStall {
            if turn.ms - attempt.stall_remounted_at > STALL_REMOUNTS_RENEW_AFTER {
                attempt.stall_remounts = 0;
            }
            if attempt.stall_remounts < STALL_REMOUNTS {
                attempt.stall_remounts += 1;
                attempt.stall_remounted_at = turn.ms;
                return Some("player: range stream gave up; remounting the same plan");
            }
        }
        let media = attempt.media.as_ref()?;
        let route = &media.route;
        // Neither a subtitle nor a start that ran out of time says anything about the picture's way.
        let is_other =
            kind != FailureKind::EmbeddedSubtitle && !failed.keeps_claims() && !failed.hdr_output;
        if route.console_downscale && !attempt.downscale_declined && is_other {
            // Without it the system's decoder scales, or a software route is refused at once, and the server decides.
            attempt.downscale_declined = true;
            return Some(if route.software_video {
                "player: console downscale declined; remounting the software route without the stage"
            } else {
                "player: console downscale declined; remounting on the system decoder"
            });
        }
        let is_dav1ds = remount_on_dav1d(&RemountArgs {
            rav1g_route: media.is_rav1g_route,
            rav1g_active: turn.world.film(media.number).is_rav1g,
            remounted: attempt.rav1g_withdrawn,
            hdr_output_failed: failed.hdr_output,
            subtitle_failure: kind == FailureKind::EmbeddedSubtitle,
            start_budget: failed.keeps_claims(),
            source_height: route.video_height,
        });
        if is_dav1ds {
            attempt.rav1g_withdrawn = true;
            return Some("player: rav1g failed; remounting the same plan on dav1d");
        }
        // A remux that has begun can't be asked for from its place again: it reconnects (`film_news.rs`).
        let can_open_again = !(media.is_forward_only() && media.has_started);
        let is_theirs = turn.world.film(media.number).packets_may_be_the_reason;
        if is_theirs && is_other && can_open_again {
            turn.world.order(Order::RefusePackets);
            return Some(
                "player: film packets failed; remounting the same plan on FFmpeg's demuxer",
            );
        }
        None
    }

    /// The film goes, and with it its subtitles, but for the text of the mount that follows.
    pub(super) fn clear_for_recovery(&mut self, turn: &mut Turn<'_>) {
        self.tell(turn, ControlsNews::HideSkipFeedback);
        self.begin_loading(turn);
        self.close_mount(turn);
        self.subtitles(turn, SubtitleCall::DropLayer { keeps_file: true });
    }
}

/// A failure that something else than the opening found. By the time the pipeline is free the film may be gone.
struct RecoverFilm {
    film: u64,
    failed: Option<Failed>,
    is_done: bool,
}

impl Flow for RecoverFilm {
    fn who(&self) -> Who {
        Who::Recovering
    }

    fn go(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>, input: Input) -> Next {
        if let Some(failed) = self.failed.take() {
            if flows.is_current(self.film) {
                return Next::Call(Recover::from(failed));
            }
            return Next::DONE;
        }
        match no_failure(input) {
            Err(trouble) if !self.is_done => {
                self.is_done = true;
                show_failure(flows, turn, "recovery", &trouble)
            }
            _ => Next::DONE,
        }
    }
}

/// A flow that has nothing else to offer: the error, unless the viewer left.
pub fn show_failure(
    flows: &mut PlayerFlow,
    turn: &mut Turn<'_>,
    operation: &str,
    trouble: &Trouble,
) -> Next {
    if flows.is_called_off(trouble) {
        return Next::DONE;
    }
    flows.say_trouble(turn, operation, trouble);
    if flows.is_here() {
        Next::Call(ShowError::because(FAILED, trouble.can_pass))
    } else {
        Next::DONE
    }
}

/// Recovers from the failure of the film that is there, or of one that never came to be.
pub struct Recover {
    failed: Failed,
    position: f64,
    lowered: Option<i32>,
    route: Option<RouteDecision>,
    was_dolby_vision7: bool,
    answer: Option<Box<NewPlanAnswer>>,
    step: RecoverStep,
}

enum RecoverStep {
    Begin,
    DisplayRestored,
    Answered,
    OldStopped,
    Attached,
    Mounted,
}

impl Recover {
    pub fn from(failed: Failed) -> Box<dyn Flow> {
        Box::new(Self {
            failed,
            position: 0.0,
            lowered: None,
            route: None,
            was_dolby_vision7: false,
            answer: None,
            step: RecoverStep::Begin,
        })
    }

    fn begin(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>) -> Next {
        if !flows.is_here() || flows.is_attempt_over() {
            return Next::DONE;
        }
        let media = flows.attempt.as_ref().and_then(|a| a.media.as_ref());
        let ran_out = media.is_some_and(|media| media.start_budget_ran_out);
        if let Some(error) = flows.debug_file_broke(turn, &self.failed) {
            return Next::Become(error);
        }
        // Whoever noticed it first: the open that was called off, or the clock.
        if ran_out && self.failed.failure.is_none() && !self.failed.hdr_output {
            self.failed.failure = Some(errors::start_budget());
        }
        if flows.is_held_by_lowering() {
            // The lowering replaces this mount, or hands it back.
            flows.say(
                turn,
                "player: failed open left to the start budget's lowering",
            );
            return Next::DONE;
        }
        let hresult = self.failed.hresult;
        flows.say(turn, format!("player: failed hr=0x{hresult:08X}"));
        self.position = flows.read_position(turn);
        let stuck = flows.attempt.as_ref().and_then(|a| a.stuck_seek);
        if let Some(target) = stuck.filter(|_| self.failed.kind() == FailureKind::StuckSeek) {
            // Where the viewer asked to go, not where the clock never moved from.
            flows.set_position(target);
            self.position = target;
        }
        flows.pause(turn);
        if let Some(why) = flows.same_plan_again(turn, &self.failed) {
            // A connection that fails again is still a connection that failed: the plan after it keeps every claim.
            let failure = self.failed.failure.take();
            let failure = failure.filter(|f| kind_of(Some(f)) == FailureKind::TransportStall);
            return Next::Become(RemountSamePlan::at(self.position, why, failure));
        }
        self.ask_for_room(flows, turn)
    }

    fn ask_for_room(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>) -> Next {
        let Some(attempt) = flows.attempt.as_mut() else {
            return Next::DONE;
        };
        if std::mem::replace(&mut attempt.has_replanned, true) {
            return self.give_up(flows);
        }
        self.route = attempt.media.as_ref().map(|media| media.route.clone());
        self.was_dolby_vision7 = (attempt.plan()).is_some_and(dolby_vision7::requires_base_layer);
        flows.clear_for_recovery(turn);
        self.step = RecoverStep::DisplayRestored;
        Next::Wait(Wait::answer(flows.ask(turn, Question::RestoreDisplay)))
    }

    /// The server has nothing else to offer. If the connection was at fault, the film still goes on by itself.
    fn give_up(&self, flows: &PlayerFlow) -> Next {
        let is_connection = self.failed.lost_connection
            || match self.failed.kind() {
                FailureKind::TransportStall => true,
                // Its reader gave up before, and now nothing comes at all.
                FailureKind::StartBudget => {
                    (flows.attempt.as_ref()).is_some_and(|attempt| attempt.stall_remounts > 0)
                }
                _ => false,
            };
        Next::Become(ShowError::because(FAILED, is_connection))
    }

    fn ask(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>) -> Next {
        if flows.is_attempt_over() {
            return Next::End(Err(Trouble::stopped()));
        }
        flows.say(turn, "player: replan");
        let position = Some(self.position);
        let wanted = if self.failed.hdr_output {
            NewPlan::HdrOutput { position }
        } else {
            NewPlan::Failure {
                position,
                failure: self.failed.failure.clone(),
                hresult: Some(self.failed.hresult),
                is_decoder: self.failed.is_decoder,
                is_network: self.failed.is_network,
                route: self.route.as_ref().map(failed_route),
            }
        };
        // After a lowering the new plan goes on asking for it.
        let lowered = flows.lowered_step(turn, "failure_recovery");
        self.lowered = lowered.as_ref().and_then(|l| l.bandwidth_estimate_kbps);
        let Some(asked) = flows.ask_new_plan(turn, wanted, lowered) else {
            return self.replan_failed(flows, turn, &Trouble::stopped());
        };
        self.step = RecoverStep::Answered;
        Next::Wait(Wait::answer(asked).while_attempt())
    }

    fn hear(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>, input: Input) -> Next {
        let answer = match flows.new_plan(input) {
            Ok(answer) => answer,
            Err(trouble) => return self.replan_failed(flows, turn, &trouble),
        };
        flows.say(turn, outcome(&answer.decision));
        flows.note_debug_decision(&answer.decision);
        if check_playable(&answer.decision).is_err() {
            return self.give_up(flows);
        }
        let session = flows.attempt.as_ref().and_then(|a| a.session.as_ref());
        let is_other = answer.decision.session_id.as_ref() != session;
        self.answer = Some(answer);
        if is_other {
            self.step = RecoverStep::OldStopped;
            return Next::Call(Box::new(StopSession::at(self.position)));
        }
        self.mount(flows, turn)
    }

    fn attach(&mut self, flows: &mut PlayerFlow) -> Next {
        let session = self.answer.as_ref().map(|a| a.decision.session_id.clone());
        flows.note_session(session.flatten());
        if let Some(attempt) = flows.attempt.as_mut() {
            attempt.position = self.position;
        }
        self.step = RecoverStep::Attached;
        Next::Call(Box::new(AttachSession::default()))
    }

    fn mount(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>) -> Next {
        let Some(answer) = self.answer.take() else {
            return Next::DONE;
        };
        if let Err(trouble) = flows.take_plan(turn, *answer) {
            return self.replan_failed(flows, turn, &trouble);
        }
        flows.adopt_plan(turn, false, self.lowered);
        if flows.is_attempt_over() {
            return Next::DONE;
        }
        let play = flows.attempt.as_ref().and_then(|a| a.play.as_ref());
        let Some(play) = play else {
            return Next::DONE;
        };
        if self.promises_the_same(flows, play) {
            return self.give_up(flows);
        }
        self.step = RecoverStep::Mounted;
        Next::Call(OpenFilm::at(
            timeline::mount_at(&play.plan, self.position),
            flows.is_kept_paused,
        ))
    }

    /// The server didn't hear what the console can't do: the same thing would fail again.
    fn promises_the_same(&self, flows: &PlayerFlow, play: &super::attempt::Play) -> bool {
        let plan = &play.plan;
        if self.failed.hdr_output && requires_hdr10(plan) {
            return true;
        }
        if self.failed.keeps_claims() {
            return false;
        }
        let maps_range = self.route.as_ref().is_some_and(|r| r.console_tone_map);
        let versions = flows.title.versions();
        self.was_dolby_vision7 && dolby_vision7::requires_base_layer(plan)
            || maps_range && requires_tone_map(plan, !play.asked.has_hdr_output, versions, true)
    }

    fn replan_failed(
        &mut self,
        flows: &mut PlayerFlow,
        turn: &mut Turn<'_>,
        trouble: &Trouble,
    ) -> Next {
        if flows.is_called_off(trouble) {
            return Next::DONE;
        }
        let attempt = flows.attempt_number().unwrap_or(0);
        if flows.left_for_server_end(turn, attempt, trouble)
            || flows.renewed_lost_session(turn, attempt, trouble, Loss::Replan)
        {
            return Next::DONE;
        }
        flows.say_trouble(turn, "replan", trouble);
        // The new film's budget ran out, and the quality is lowered instead.
        if flows.is_held_by_lowering() || !flows.is_here() {
            return Next::DONE;
        }
        Next::Become(ShowError::after(FAILED, trouble))
    }
}

impl Flow for Recover {
    fn who(&self) -> Who {
        Who::Recovering
    }

    fn go(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>, input: Input) -> Next {
        match self.step {
            RecoverStep::Begin => self.begin(flows, turn),
            RecoverStep::DisplayRestored => self.ask(flows, turn),
            RecoverStep::Answered => self.hear(flows, turn, input),
            RecoverStep::OldStopped => self.attach(flows),
            RecoverStep::Attached | RecoverStep::Mounted => match no_failure(input) {
                Err(trouble) => self.replan_failed(flows, turn, &trouble),
                Ok(_) if matches!(self.step, RecoverStep::Attached) => self.mount(flows, turn),
                Ok(_) => Next::DONE,
            },
        }
    }
}

/// The server's own words for what it decided, never the plan, its address or its prose.
fn outcome(decision: &PlaybackDecision) -> String {
    let reason = decision.terminal.as_ref().and_then(|t| t.reason.as_deref());
    format!(
        "player: replan outcome={} reason={}",
        decision.outcome.as_deref().unwrap_or_default(),
        reason.unwrap_or_default()
    )
}

fn failed_route(route: &RouteDecision) -> FailedRoute {
    let is_softwares = |codec: &String| AUDIO_CODECS.contains(&codec.as_str());
    FailedRoute {
        console_tone_map: route.console_tone_map,
        use_ffmpeg: route.use_ffmpeg,
        software_video: route.software_video,
        software_audio: route.use_ffmpeg && route.audio_codec.as_ref().is_some_and(is_softwares),
        video_codec: route.video_codec.clone(),
        audio_codec: route.audio_codec.clone(),
        dolby_vision_base_layer: route.dolby_vision_base_layer,
    }
}

impl PlayerFlow {
    /// Asks the server for another plan of this play. None: it has no play.
    pub(super) fn ask_new_plan(
        &mut self,
        turn: &mut Turn<'_>,
        wanted: NewPlan,
        lowered: Option<bale_core::player_session::replan_body::QualityStep>,
    ) -> Option<super::order::Number> {
        let play = self.attempt.as_ref()?.play.as_ref()?.number;
        let question = Question::NewPlan {
            play,
            wanted,
            lowered,
        };
        Some(self.ask(turn, question))
    }

    pub(super) fn new_plan(&self, input: Input) -> Result<Box<NewPlanAnswer>, Trouble> {
        match no_failure(input)? {
            Some(Answer::NewPlan(answer)) => Ok(answer),
            _ => Err(Trouble::impossible("The question has no answer.")),
        }
    }
}
