//! What the debug server does with the quality controller, and what it says of it.

use bale_core::buffering::{Controller, Mode, PillKind, Summary, WaitCause};

use super::order::Number;
use super::playback_control::{CONFLICT, OK};
use super::quality::{action_word, or_dash};
use super::{PlayerFlow, Turn};

const PLAN_SUMMARY: &str = "playback_plan_summary_v1";

impl PlayerFlow {
    /// The controller hears a wait that isn't there, and what follows from it is real.
    pub(super) fn debug_stall(&mut self, turn: &mut Turn<'_>, number: Number, ms: i64) {
        let media = self.attempt.as_ref().and_then(|a| a.media.as_ref());
        let has_started = media.is_some_and(|media| media.has_started);
        if self.quality.plan_id().is_none() || !has_started {
            return self.reply(number, CONFLICT, "no playing plan\n");
        }
        self.say(turn, format!("player: debug buffering stall ms={ms}"));
        self.decide(turn, |controller| controller.waiting(WaitCause::Network, 0));
        let at = turn.ms + ms.max(0);
        self.quality.timers.add(at, None);
        self.show_quality_pill(turn, false);
        let state = self.describe_quality(turn);
        self.reply(number, OK, format!("stall injected for {ms} ms\n{state}"));
    }

    /// The pretended wait is over.
    pub(super) fn end_pretended_stall(&mut self, turn: &mut Turn<'_>) {
        self.decide(turn, Controller::playing);
        // What the film really does is reported anew.
        self.quality.signals.invalidate();
    }

    /// `bale-debug.sh buffering`
    pub fn describe_quality(&mut self, turn: &mut Turn<'_>) -> String {
        let summary = self.decide(turn, |controller| controller.running_summary());
        let summary = summary.flatten();
        let measured = self.measured_kbps(turn);
        let attempt = self.attempt.as_ref();
        let is_advertised = attempt.is_some_and(|a| a.has_feature(PLAN_SUMMARY));
        let (quality, meters) = (&self.quality, &self.quality.meters);
        let controller = quality.controller.as_ref();
        let mode = controller.map_or("none", |_| mode_word(quality.mode));
        let id = controller.and_then(|c| c.current_plan_id());
        let figures = summary.as_ref();
        let count = |read: fn(&Summary) -> i64| figures.map_or(0, read);
        let pill = match controller {
            Some(controller) => match controller.pill().map(|pill| pill.kind) {
                Some(PillKind::Prompt) => "Prompt",
                Some(PillKind::Undo) => "Undo",
                None if controller.pill_pending() => "hidden",
                None => "none",
            },
            None => "none",
        };
        [
            format!("Mode: {mode}"),
            format!(
                "Plan: {} delivered={} estimate={}",
                id.unwrap_or("none"),
                or_dash(figures.and_then(|s| s.delivered_kbps)),
                or_dash(figures.and_then(|s| s.bandwidth_estimate_kbps)),
            ),
            format!(
                "Played: {} ms; stalls={} total={} ms longest={} ms; action={}",
                count(|s| s.played_ms),
                count(|s| s.stall_count.into()),
                count(|s| s.stall_total_ms),
                count(|s| s.stall_longest_ms),
                figures.map_or("none", |s| action_word(s.action)),
            ),
            format!(
                "Throughput: {} kbps ({} bytes; HLS segments {} bytes in {} ms)",
                or_dash(measured),
                meters.plan.bytes,
                meters.segments.bytes,
                meters.segments.us / 1_000,
            ),
            format!(
                "Kept estimate: {}",
                or_dash(controller.and_then(|c| c.kept_estimate_kbps()))
            ),
            format!("Pill: {pill}"),
            format!(
                "Plan summaries: {}\n",
                if is_advertised {
                    "advertised"
                } else {
                    "not advertised"
                }
            ),
        ]
        .join("\n")
    }
}

fn mode_word(mode: Mode) -> &'static str {
    match mode {
        Mode::Never => "never",
        Mode::Ask => "ask",
        Mode::Always => "always",
    }
}
