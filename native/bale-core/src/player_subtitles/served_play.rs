//! A play on the server: its plan as player_session has it, and its files, fetched with the viewer's login.

use std::sync::Arc;

use super::address;
use super::drawn::TextFile;
use super::play::{Cancel, FetchError, PlanSubtitle, Play};
use crate::api::ApiError;
use crate::pgs_schedule::PgsRange;
use crate::player_session::connection::Connection;
use crate::player_session::plays::Plays;
use crate::sign_in::{MayRefuseLogin, Unanswered};
use crate::subtitle_stage::{
    FetchOutcome, MAX_PGS_BYTES, StageError, StageStatus, StagedSubtitle, fetch_binary_staged,
    fetch_staged,
};

/// From when the server is asked for a file until it is here, its fonts included.
const FETCH_MS: u32 = 30_000;

pub struct ServedPlay {
    server: Arc<Connection>,
    plays: Arc<Plays>,
    attempt: u64,
}

impl ServedPlay {
    pub fn new(server: Arc<Connection>, plays: Arc<Plays>, attempt: u64) -> Self {
        ServedPlay {
            server,
            plays,
            attempt,
        }
    }
}

impl Play for ServedPlay {
    fn subtitle(&self) -> Option<PlanSubtitle> {
        let read = |plan: &_| PlanSubtitle::of(plan, self.server.address());
        self.plays.read_plan(self.attempt, read)
    }

    fn fetch_text(&self, file: &TextFile, cancel: &Cancel) -> Result<FetchOutcome, FetchError> {
        let (text, fonts) = (&file.address, file.fonts.as_deref());
        let fetched = self.server.fetch(&cancel.login, |api| {
            fetch_staged(text, fonts, api.headers, FETCH_MS, Some(&cancel.file))
        });
        Ok(fetched?)
    }

    fn fetch_window(
        &self,
        address: &str,
        range: PgsRange,
        cancel: &Cancel,
    ) -> Result<StagedSubtitle, FetchError> {
        let window = address::window(address, range);
        let fetched = self.server.fetch(&cancel.login, |api| {
            let (headers, stop) = (api.headers, Some(&cancel.file));
            fetch_binary_staged(&window, headers, MAX_PGS_BYTES, FETCH_MS, stop)
        });
        Ok(fetched?)
    }
}

impl MayRefuseLogin for StageError {
    fn is_login_rejected(&self) -> bool {
        self.status == StageStatus::Unauthorized
    }
}

impl From<Unanswered<StageError>> for FetchError {
    fn from(why: Unanswered<StageError>) -> Self {
        match why {
            Unanswered::Failed(error) => error.into(),
            Unanswered::NoLogin(why) => match why.for_player() {
                ApiError::Stopped => FetchError::ENDED,
                _ => FetchError::FAILED,
            },
        }
    }
}
