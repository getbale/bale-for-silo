//! What the player was opened with.

use bale_core::title_choice::Launch;

use super::order::Number;

/// One wish to play the visit's title. A retry or a renewed session changes it.
#[derive(Clone, Debug)]
pub struct PlayRequest {
    pub launch: Launch,
    /// The second that was asked for; 0 is the film's beginning. None: where the viewer left it.
    pub place: Option<f64>,
    /// It goes on exactly there, without a step back.
    pub keeps_place: bool,
    /// A lost session's successor stays paused if the player was.
    pub starts_paused: bool,
    /// What went out for this play when the viewer asked for it. The first start uses it up.
    pub head_start: Option<Number>,
    /// A file that the debug server plays without a server.
    #[cfg(any(test, feature = "debug-probes"))]
    pub debug_file: Option<std::sync::Arc<super::debug_file::DebugFile>>,
}

impl PlayRequest {
    pub fn new(launch: Launch) -> Self {
        Self {
            launch,
            place: None,
            keeps_place: false,
            starts_paused: false,
            head_start: None,
            #[cfg(any(test, feature = "debug-probes"))]
            debug_file: None,
        }
    }
}
