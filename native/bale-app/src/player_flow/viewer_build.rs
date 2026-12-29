//! What a viewer's build has in the place of debug.rs, debug_file.rs and quality_debug.rs, so that the flows needn't ask which
//! build they are: nothing is set, nobody waits for an answer, and no file plays without a server.

use bale_core::playback_plan::{PlaybackDecision, PlaybackPlan};
use bale_core::{seek_watchdog, start_budget};

use super::errors::Trouble;
use super::order::Question;
use super::pipeline::Flow;
use super::recovering::Failed;
use super::request::PlayRequest;
use super::world::Opens;
use super::{PlayerFlow, Turn};
use crate::player_face::facts::Media;

/// There is none.
#[derive(Clone, Copy, Debug)]
pub(super) enum Asker {}

/// Nothing more is asked of the player.
pub trait DebugWorld {}

impl<T: ?Sized> DebugWorld for T {}

impl PlayRequest {
    pub fn is_debug_file(&self) -> bool {
        false
    }
}

pub(super) fn start_budget_ms(_: &Turn<'_>) -> i64 {
    start_budget::BUDGET_MS
}

pub(super) fn seek_watchdog_ms(_: &Turn<'_>) -> i64 {
    seek_watchdog::BUDGET_MS
}

/// Nobody hears where the film is after a seek, play or pause.
pub(super) fn describe_place(_: f64, _: f64, _: Media) -> String {
    String::new()
}

impl PlayerFlow {
    pub(super) fn reply_captions(&mut self, _: &Turn<'_>, asker: Asker) {
        match asker {}
    }

    pub(super) fn send_debug_replies(&mut self, _: &mut Turn<'_>) {}

    pub(super) fn note_track_outcome(&mut self, _: &'static str) {}

    pub(super) fn end_pretended_stall(&mut self, _: &mut Turn<'_>) {}

    // ---- An attempt and its films

    pub(super) fn begin_debug_attempt(&mut self, _: &Turn<'_>) {}

    pub(super) fn forget_debug_failure(&mut self) {}

    pub(super) fn note_debug_decision(&mut self, _: &PlaybackDecision) {}

    pub(super) fn note_new_mount(&mut self, _: &mut Turn<'_>, _: u64) {}

    pub(super) fn opening_hangs(&self, _: &mut Turn<'_>, _: u64) -> bool {
        false
    }

    pub(super) fn ignores_opened_film(&mut self, _: &mut Turn<'_>, _: u64) -> bool {
        false
    }

    pub(super) fn seek_hangs(&self, _: &mut Turn<'_>) -> bool {
        false
    }

    pub(super) fn opens_near(&self) -> Option<bool> {
        None
    }

    pub(super) fn pretends_hdr(&self, _: &mut Turn<'_>) -> bool {
        false
    }

    pub(super) fn match_display(&self, _: &PlaybackPlan) -> Option<Question> {
        None
    }

    // ---- Lines and figures that only scripts read

    pub(super) fn read_debug_figures(&mut self, _: &mut Turn<'_>) {}

    pub(super) fn log_reads(&mut self, _: &mut Turn<'_>, _: u64) {}

    pub(super) fn note_seek_runs(&mut self, _: &mut Turn<'_>, _: u64, _: bool) {}

    // ---- A file without a server

    pub(super) fn is_debug_file(&self) -> bool {
        false
    }

    pub(super) fn start_debug_file(&self, _: &mut Turn<'_>) -> Option<Box<dyn Flow>> {
        None
    }

    pub(super) fn probe_debug_file(
        &mut self,
        _: &mut Turn<'_>,
        _: bool,
    ) -> Option<(u64, Box<dyn Flow>)> {
        None
    }

    pub(super) fn note_debug_route(&mut self, _: &Opens) {}

    pub(super) fn check_debug_route(&mut self) -> Result<(), Trouble> {
        Ok(())
    }

    pub(super) fn debug_refusal(&self) -> Result<(), Trouble> {
        Ok(())
    }

    pub(super) fn describe_debug_route(&mut self, _: &mut Turn<'_>) {}

    pub(super) fn debug_file_broke(
        &mut self,
        _: &mut Turn<'_>,
        _: &Failed,
    ) -> Option<Box<dyn Flow>> {
        None
    }

    pub(super) fn note_engine_refusal(&mut self, _: u64) {}
}
