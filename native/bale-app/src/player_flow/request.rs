//! What the player was opened with.

use std::sync::Arc;

use bale_core::title_choice::Launch;

use super::debug::DebugFile;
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
    pub debug_file: Option<Arc<DebugFile>>,
}

impl PlayRequest {
    pub fn new(launch: Launch) -> Self {
        Self {
            place: launch.starts_over.then_some(0.0),
            launch,
            keeps_place: false,
            starts_paused: false,
            head_start: None,
            debug_file: None,
        }
    }
}
