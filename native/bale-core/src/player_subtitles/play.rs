//! The play whose subtitles are shown, as they need it: what its plan has them draw, and the files that its server has.

use super::drawn::{self, Drawn, TextFile};
use crate::api::Stop;
use crate::pgs_schedule::{PgsRange, video_dimension};
use crate::playback_plan::PlaybackPlan;
use crate::subtitle_stage::{
    FetchOutcome, StageError, StageStatus, StagedSubtitle, SubtitleCancel,
};

/// The play itself is served_play.rs; the tests have one whose files they give.
pub trait Play: Send + Sync {
    /// Of the plan that the play has now. None once the play is over.
    fn subtitle(&self) -> Option<PlanSubtitle>;
    /// Waits for the server, as does [`Play::fetch_window`]: never on the UI thread.
    fn fetch_text(&self, file: &TextFile, cancel: &Cancel) -> Result<FetchOutcome, FetchError>;
    fn fetch_window(
        &self,
        address: &str,
        range: PgsRange,
        cancel: &Cancel,
    ) -> Result<StagedSubtitle, FetchError>;
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlanSubtitle {
    pub drawn: Drawn,
    /// The film's own track, for which there is another plan when it fails.
    pub is_embedded: bool,
    /// Drawn or burned in: closed captions then end.
    pub is_servers: bool,
    /// The film's length in seconds.
    pub duration: Option<f64>,
    pub video: (u32, u32),
}

impl PlanSubtitle {
    pub fn of(plan: &PlaybackPlan, server: &str) -> Self {
        let source = plan.source.as_ref();
        PlanSubtitle {
            drawn: Drawn::of(plan, server),
            is_embedded: drawn::is_embedded(plan),
            is_servers: drawn::has_server_subtitle(plan),
            duration: source.and_then(|source| source.duration_seconds),
            video: (
                video_dimension(source.and_then(|source| source.width)),
                video_dimension(source.and_then(|source| source.height)),
            ),
        }
    }
}

/// Ends a fetch, whether it waits for a login or for the file.
#[derive(Default)]
pub struct Cancel {
    pub login: Stop,
    pub file: SubtitleCancel,
}

impl Cancel {
    pub fn cancel(&self) {
        self.login.stop();
        self.file.trigger();
    }

    #[cfg(test)]
    pub fn is_cancelled(&self) -> bool {
        self.file.is_cancelled()
    }
}

/// Why there is no file, by the number that the log says. It is .NET's, as the log has always had it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FetchError(pub i32);

impl FetchError {
    /// Cancelled, or out of time.
    pub const ENDED: Self = FetchError(0x8013_153B_u32 as i32);
    /// The answer isn't what it should be.
    pub const INVALID: Self = FetchError(0x8013_1501_u32 as i32);
    /// The server refused or gave no answer, as does any other failure.
    pub const FAILED: Self = FetchError(0x8013_1500_u32 as i32);
    /// The worker itself failed (E_UNEXPECTED).
    pub const BROKEN: Self = FetchError(0x8000_FFFF_u32 as i32);
}

impl From<StageError> for FetchError {
    fn from(error: StageError) -> Self {
        match error.status {
            StageStatus::Cancelled => FetchError::ENDED,
            StageStatus::TooLarge | StageStatus::InvalidJson => FetchError::INVALID,
            _ => FetchError::FAILED,
        }
    }
}
