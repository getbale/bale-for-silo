//! Lowering the quality when the film keeps waiting. `bale_core::buffering` decides; it is fed here with the plan that plays,
//! with what the film does, and with how fast its bytes come (quality_meters.rs).

use std::collections::HashMap;

use bale_core::buffering::{
    self, AUTO_QUALITY, Action, Controller, Inputs, Mode, Replan, Rung, Signal, Signals, Snapshot,
    Step, Summary, WaitCause,
};
use bale_core::dotnet::is_blank;
use bale_core::film_opening::StreamKind;
use bale_core::playback_plan::PlaybackPlan;
use bale_core::player_session::replan_body::QualityStep;
use bale_core::throughput::{plan_kbps, segment_kbps};

use super::beside::Beside;
use super::order::{PlanSummary, Question};
use super::quality_meters::Meters;
use super::world::{ControlsNews, RememberedPlan};
use super::{PlayerFlow, Turn};
use crate::player_face::facts::Media;
use crate::player_face::request::PillAnswer;

const ACTIVE_QUALITY: &str = "plan_active_quality_v1";
const REDUCTION_UNAVAILABLE: &str = "quality_reduction_unavailable";

/// A switch of the film's own tracks explains a wait for so long.
const LOCAL_SWITCH_TIME: i64 = 15_000;
/// Nobody waits for a summary.
const SUMMARY_TIME: i64 = 5_000;

pub struct Quality {
    /// From the visit's first plan on.
    pub controller: Option<Controller>,
    pub mode: Mode,
    pub timers: Timers,
    pub signals: Signals,
    local_switch_until: Option<i64>,
    pub meters: Meters,
    plans: HashMap<String, PlanRecord>,
    /// Each plan that was taken, by its number: the server's own id can come again.
    adoptions: u64,
    /// What the viewer wanted when there was last a film to see it by.
    wants_to_play: bool,
    is_outranked: bool,
    pub has_ended: bool,
}

impl Default for Quality {
    fn default() -> Self {
        Self {
            controller: None,
            mode: Mode::default(),
            timers: Timers::default(),
            signals: Signals::default(),
            local_switch_until: None,
            meters: Meters::default(),
            plans: HashMap::new(),
            adoptions: 0,
            wants_to_play: true,
            is_outranked: false,
            has_ended: false,
        }
    }
}

impl Quality {
    pub fn note_local_switch(&mut self, now: i64) {
        self.local_switch_until = Some(now + LOCAL_SWITCH_TIME);
        self.signals.note_local_track_switch();
    }

    fn end_local_switch(&mut self, now: i64) {
        if self.local_switch_until.is_some_and(|until| now >= until) {
            self.local_switch_until = None;
            self.signals.end_local_track_switch();
        }
    }

    pub fn plan_id(&self) -> Option<String> {
        let id = self.controller.as_ref()?.current_plan_id()?;
        Some(id.to_owned())
    }

    /// What the plan that plays has arrived at so far, if that can be told.
    fn measured_kbps(&self, network_changes: u32) -> Option<i32> {
        let record = self
            .plans
            .get(self.controller.as_ref()?.current_plan_id()?)?;
        if record.network_changes != network_changes {
            return None;
        }
        if record.is_segmented {
            segment_kbps(&self.meters.segments)
        } else {
            plan_kbps(&self.meters.plan)
        }
    }
}

/// Whom to tell of a plan once it no longer plays.
struct PlanRecord {
    plan: Option<RememberedPlan>,
    network_changes: u32,
    /// Its rate comes from HLS's segments: a sign of a slow line, but no measure for the server.
    is_segmented: bool,
}

/// The controller's timers. They run out on the tick.
#[derive(Default)]
pub struct Timers {
    waiting: Vec<Timer>,
    order: u64,
    /// The last of each kind, which is the one that can be cancelled: an earlier one goes on.
    last: [Option<u64>; 4],
}

#[derive(Clone, Copy)]
struct Timer {
    at: i64,
    order: u64,
    ends: TimerEnds,
}

#[derive(Clone, Copy)]
pub enum TimerEnds {
    Controllers(buffering::Timer),
    /// The debug server's pretended wait.
    PretendedStall,
}

impl Timers {
    pub fn add(&mut self, at: i64, ends: TimerEnds) {
        self.order += 1;
        let order = self.order;
        self.waiting.push(Timer { at, order, ends });
        if let TimerEnds::Controllers(timer) = ends {
            self.last[timer as usize] = Some(order);
        }
    }

    fn cancel(&mut self, timer: buffering::Timer) {
        if let Some(order) = self.last[timer as usize].take() {
            self.waiting.retain(|timer| timer.order != order);
        }
    }

    fn take_due(&mut self, now: i64) -> Option<TimerEnds> {
        let due = self.waiting.iter().filter(|timer| timer.at <= now);
        let next = due.min_by_key(|timer| (timer.at, timer.order)).copied()?;
        self.waiting.retain(|timer| timer.order != next.order);
        if let TimerEnds::Controllers(timer) = next.ends {
            self.last[timer as usize] = None;
        }
        Some(next.ends)
    }
}

impl PlayerFlow {
    /// Has the controller hear something, and does what it wants done. None: no plan has played yet.
    pub(super) fn decide<T>(
        &mut self,
        turn: &mut Turn<'_>,
        hear: impl FnOnce(&mut Controller) -> T,
    ) -> Option<T> {
        let measured_kbps = self.measured_kbps(turn);
        let inputs = Inputs {
            now: turn.ms,
            mode: self.quality.mode,
            // The session leaves out what the server didn't agree to.
            sends_fields: true,
            measured_kbps,
        };
        let controller = self.quality.controller.as_mut()?;
        controller.set_inputs(inputs);
        let answer = hear(controller);
        let steps = controller.steps().to_vec();
        controller.clear_steps();
        for step in steps {
            self.do_quality_step(turn, step);
        }
        Some(answer)
    }

    pub(super) fn measured_kbps(&self, turn: &Turn<'_>) -> Option<i32> {
        self.quality.measured_kbps(turn.world.network_changes())
    }

    fn do_quality_step(&mut self, turn: &mut Turn<'_>, step: Step) {
        match step {
            Step::Schedule { timer, at } => {
                let at = at.max(turn.ms);
                (self.quality.timers).add(at, TimerEnds::Controllers(timer));
            }
            Step::Cancel { timer } => self.quality.timers.cancel(timer),
            Step::Replan { replan } => self.change_quality(turn, replan),
            Step::PillShown { .. } => self.show_quality_pill(turn, true),
            Step::Notice { notice } => {
                self.tell(turn, ControlsNews::QualityNotice(notice));
            }
            Step::Summary { summary } => self.send_plan_summary(turn, summary),
        }
    }

    pub(super) fn show_quality_pill(&mut self, turn: &mut Turn<'_>, has_come: bool) {
        if let Some(controller) = self.quality.controller.as_ref() {
            let pill = controller.pill();
            self.tell(turn, ControlsNews::QualityPill { pill, has_come });
        }
    }

    pub(super) fn answer_quality_pill(&mut self, turn: &mut Turn<'_>, answer: PillAnswer) {
        self.decide(turn, |controller| match answer {
            PillAnswer::Primary => controller.select_primary(),
            PillAnswer::Keep => controller.select_keep(),
            PillAnswer::Back => {
                controller.back();
            }
        });
        self.show_quality_pill(turn, false);
    }

    /// What an earlier attempt was lowered to belonged to it.
    pub(super) fn begin_quality_attempt(&mut self, turn: &mut Turn<'_>) {
        self.decide(turn, Controller::new_attempt);
    }

    /// Before the plan is mounted. Only a change of quality is the controller's own.
    pub(super) fn adopt_plan(
        &mut self,
        turn: &mut Turn<'_>,
        is_controllers: bool,
        estimate_kbps: Option<i32>,
    ) {
        if self.is_debug_file() || self.attempt.as_ref().is_none_or(|a| a.play.is_none()) {
            return;
        }
        self.quality.controller.get_or_insert_with(Controller::new);
        // What the film before did last belongs to its own plan.
        self.update_quality_signals(turn);
        self.quality.mode = turn.world.lowering_mode();
        let Some(play) = self.attempt.as_ref().and_then(|a| a.play.as_ref()) else {
            return;
        };
        self.quality.adoptions += 1;
        let id = self.quality.adoptions.to_string();
        let record = PlanRecord {
            plan: turn.world.remember_plan(play.number),
            network_changes: turn.world.network_changes(),
            is_segmented: false,
        };
        let asked = play.asked.quality_preference.as_str();
        let mut plan = quality_plan(&play.plan, asked, &play.server_features);
        plan.id.clone_from(&id);
        plan.requested_bandwidth_estimate_kbps = estimate_kbps.filter(|kbps| *kbps > 0);
        self.quality.plans.insert(id, record);
        // The summary of the plan before goes out in this, by the meter it played under.
        self.decide(turn, |controller| {
            controller.plan_adopted(plan, is_controllers);
        });
        self.quality.meters.begin_plan(turn.ms);
        self.quality.signals.plan_adopted();
        self.quality.has_ended = false;
        self.update_quality_signals(turn);
        self.show_quality_pill(turn, false);
    }

    /// The plan has no successor: its summary goes out.
    pub(super) fn end_plan(&mut self, turn: &mut Turn<'_>) {
        self.decide(turn, Controller::plan_ended);
        self.show_quality_pill(turn, false);
    }

    /// The film's end is no wait.
    pub(super) fn end_quality_of_film(&mut self, turn: &mut Turn<'_>) {
        self.quality.has_ended = true;
        self.update_quality_signals(turn);
        self.end_plan(turn);
    }

    /// `is_outranked`: what the controls show stands before the pill.
    pub(super) fn update_quality(&mut self, turn: &mut Turn<'_>, is_outranked: bool) {
        if self.quality.controller.is_none() {
            return;
        }
        if std::mem::replace(&mut self.quality.is_outranked, is_outranked) != is_outranked {
            self.decide(turn, |controller| {
                controller.set_competing_pill_visible(is_outranked);
            });
        }
        if self.is_here() {
            self.update_quality_signals(turn);
        }
        while let Some(ends) = self.quality.timers.take_due(turn.ms) {
            match ends {
                TimerEnds::Controllers(timer) => {
                    self.decide(turn, |controller| controller.timer_fired(timer));
                }
                TimerEnds::PretendedStall => {
                    self.decide(turn, Controller::playing);
                    // What the film really does is reported anew.
                    self.quality.signals.invalidate();
                }
            }
        }
        self.show_quality_pill(turn, false);
    }

    /// The controller hears what the film does, on the tick and whenever that changes.
    pub(super) fn update_quality_signals(&mut self, turn: &mut Turn<'_>) {
        let (Some(plan), true) = (self.quality.plan_id(), self.attempt.is_some()) else {
            return;
        };
        self.measure(turn, &plan);
        let snapshot = self.quality_snapshot(turn);
        self.quality.end_local_switch(turn.ms);
        let (calls, _) = self.quality.signals.update(snapshot);
        for signal in calls.into_iter().flatten() {
            self.decide(turn, |controller| hear_signal(controller, signal));
        }
    }

    fn quality_snapshot(&mut self, turn: &Turn<'_>) -> Snapshot {
        let media = self.attempt.as_ref().and_then(|a| a.media.as_ref());
        let is_sound = media.is_some_and(|media| media.is_sound());
        let runs = match media {
            Some(media) if is_sound => turn.world.film(media.number).media,
            _ => Media::None,
        };
        let has_failed = media.is_some_and(|media| media.has_failed);
        // A failure pauses the film, but that wait is the recovery's.
        let wants_to_play = !has_failed
            && match media {
                _ if is_sound => runs != Media::Paused,
                Some(media) => !media.starts_paused,
                None => self.quality.wants_to_play,
            };
        let is_hls = media.is_some_and(|media| media.stream == StreamKind::Hls);
        let snapshot = Snapshot {
            has_mount: is_sound,
            wants_to_play,
            playing: media.is_some_and(|m| is_sound && m.has_started) && runs == Media::Playing,
            seek_in_flight: self.skips.is_running || self.is_seeking && !self.is_remounting,
            reached_end: self.quality.has_ended,
            upstream_silent: self.quality.meters.is_silent(turn.ms, is_hls),
        };
        if is_sound {
            self.quality.wants_to_play = wants_to_play;
        }
        snapshot
    }

    fn measure(&mut self, turn: &Turn<'_>, plan: &str) {
        let media = self.attempt.as_ref().and_then(|a| a.media.as_ref());
        let Some((film, stream)) = media.map(|media| (media.number, media.stream)) else {
            return;
        };
        let reads = turn.world.reads(film);
        let Some(bytes) = reads.downloaded else {
            return;
        };
        let quality = &mut self.quality;
        quality.meters.observe(film, bytes, turn.ms);
        if quality.meters.hear_data(film, bytes, turn.ms) {
            quality.signals.note_media_data_arrived();
        }
        if let Some(forward) = reads.forward.filter(|_| stream == StreamKind::Hls) {
            let (transferred, time) = (forward.transferred, forward.transfer_us);
            quality.meters.observe_segments(film, transferred, time);
            if let Some(record) = quality.plans.get_mut(plan) {
                record.is_segmented = true;
            }
        }
    }

    /// A plan that the player asks for by itself goes on in the quality that plays, and with what it was lowered to.
    pub(super) fn lowered_step(
        &mut self,
        turn: &mut Turn<'_>,
        operation: &str,
    ) -> Option<QualityStep> {
        let operation = operation.to_owned();
        let kept = self.decide(turn, |controller| controller.client_replan(operation));
        kept.flatten().map(quality_step)
    }

    /// The film showed nothing in time. True: a lower quality is asked for instead of a recovery.
    pub(super) fn lower_for_start(&mut self, turn: &mut Turn<'_>) -> bool {
        self.decide(turn, Controller::start_deadline_passed) == Some(true)
    }

    fn send_plan_summary(&mut self, turn: &mut Turn<'_>, summary: Summary) {
        let Some(record) = self.quality.plans.remove(&summary.plan_id) else {
            return;
        };
        let is_measured =
            !record.is_segmented && record.network_changes == turn.world.network_changes();
        let throughput_kbps = plan_kbps(&self.quality.meters.plan)
            .filter(|kbps| is_measured && !is_paced(*kbps, &summary));
        let sent = record.plan.filter(|plan| plan.is_wanted);
        let line = format!(
            "player: plan summary played={} stalls={} stall_ms={} longest={} action={} throughput={} sent={}",
            summary.played_ms,
            summary.stall_count,
            summary.stall_total_ms,
            summary.stall_longest_ms,
            action_word(summary.action),
            or_dash(throughput_kbps),
            if sent.is_some() { "yes" } else { "no" },
        );
        self.say(turn, line);
        if let Some(plan) = sent {
            let question = Question::Summary(PlanSummary {
                plan: plan.number,
                figures: summary,
                throughput_kbps,
            });
            self.ask_beside_within(turn, question, Beside::Summary, Some(SUMMARY_TIME));
        }
    }
}

/// As the session takes it.
pub fn quality_step(replan: Replan) -> QualityStep {
    QualityStep {
        operation: replan.operation,
        quality_preference: replan.quality_preference,
        bandwidth_estimate_kbps: replan.bandwidth_estimate_kbps,
        bandwidth_estimate_source: replan.bandwidth_estimate_source.map(str::to_owned),
        learned_limit: replan.learned_limit.map(str::to_owned),
        observed_throughput_kbps: replan.observed_throughput_kbps,
    }
}

fn hear_signal(controller: &mut Controller, signal: Signal) {
    match signal {
        Signal::TroubleStarted => controller.transport_trouble_changed(true),
        Signal::TroubleEnded => controller.transport_trouble_changed(false),
        Signal::Playing => controller.playing(),
        Signal::WaitingNetwork => controller.waiting(WaitCause::Network, 0),
        Signal::WaitingSeek => controller.waiting(WaitCause::Seek, 0),
        Signal::WaitingReload => controller.waiting(WaitCause::Reload, 0),
        Signal::Paused => controller.paused(),
    }
}

/// The bytes came no faster than the film played without a wait: that is the film's own rate, not the line's.
fn is_paced(kbps: i32, summary: &Summary) -> bool {
    let delivered = summary.delivered_kbps.map(f64::from);
    summary.stall_count == 0 && delivered.is_some_and(|d| f64::from(kbps) * 0.8 < d)
}

/// What the controller reads of a plan (silo-android's BufferingQualityPlanMapping.kt).
/// Its own id and the estimate it was asked with are its taker's.
pub(super) fn quality_plan(
    plan: &PlaybackPlan,
    asked: &str,
    features: &[String],
) -> buffering::Plan {
    let recipe = plan.effective_recipe.as_ref().and_then(|r| r.bitrate_kbps);
    let source = plan.source.as_ref().and_then(|s| s.bitrate_kbps);
    let rungs = plan.available_qualities.iter().flatten();
    let available_qualities = rungs.filter_map(|rung| {
        Some(Rung {
            label: rung.label.clone().filter(|l| !is_blank(Some(l)))?,
            bitrate_kbps: rate(rung.bitrate_kbps)?,
        })
    });
    let is_auto = is_blank(Some(asked)) || asked == "original";
    let mut warnings = plan.degradation_warnings.iter().flatten();
    // Only a server that reports it means it.
    let reports_quality = features.iter().any(|f| f == ACTIVE_QUALITY);
    let active_quality = plan.active_quality.clone();
    buffering::Plan {
        id: String::new(),
        delivered_kbps: rate(recipe).or_else(|| rate(source)),
        quality: if is_auto { AUTO_QUALITY } else { asked }.to_owned(),
        available_qualities: available_qualities.collect(),
        quality_reduction_unavailable: warnings
            .any(|warning| warning.code.as_deref() == Some(REDUCTION_UNAVAILABLE)),
        active_quality: active_quality.filter(|q| reports_quality && !is_blank(Some(q))),
        requested_bandwidth_estimate_kbps: None,
    }
}

fn rate(kbps: Option<i64>) -> Option<i32> {
    let kbps = i32::try_from(kbps?).ok()?;
    (kbps > 0).then_some(kbps)
}

pub fn or_dash(value: Option<i32>) -> String {
    value.map_or_else(|| "-".to_owned(), |value| value.to_string())
}

pub fn action_word(action: Action) -> &'static str {
    match action {
        Action::None => "none",
        Action::Ignored => "ignored",
        Action::Lowered => "lowered",
        Action::Restored => "restored",
        Action::Accepted => "accepted",
        Action::Kept => "kept",
        Action::TimedOut => "timed_out",
        Action::CantLower => "cant_lower",
    }
}
