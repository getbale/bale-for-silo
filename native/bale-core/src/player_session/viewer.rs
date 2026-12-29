//! Everything a signed-in viewer's player has with the server: its sessions and the journal of them. Another login or
//! profile is another viewer.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;

use super::attempt::Asked;
use super::connection::Connection;
use super::error::SessionError;
use super::journal::{Journal, Owner};
use super::plays::Plays;
use super::reporter::Reporter;
use super::reporter_queue::{Job, Reported, ReporterQueue};
use crate::api::Stop;
use crate::models::PlaybackPlan;
use crate::player_subtitles::served_play::ServedPlay;

pub struct Viewer {
    server: Arc<Connection>,
    plays: Arc<Plays>,
    /// How often the server hears where a play is.
    interval: Duration,
    /// None until the journal is open.
    reports: Mutex<Option<ReporterQueue>>,
    /// What still runs for the viewer's questions.
    running: Mutex<Running>,
}

#[derive(Default)]
struct Running {
    is_closed: bool,
    stops: Vec<Weak<Stop>>,
}

impl Viewer {
    /// `connection` is signed in with the profile. `interval`: how often the server hears where a play is.
    pub fn open(connection: Connection, profile_id: String, interval: Duration) -> Self {
        let server = Arc::new(connection);
        Viewer {
            plays: Arc::new(Plays::new(server.clone(), profile_id)),
            server,
            interval,
            reports: Mutex::default(),
            running: Mutex::default(),
        }
    }

    /// Whether requests may still be sent as this viewer.
    pub fn is_current(&self) -> bool {
        !self.running().is_closed && self.server.check().is_ok()
    }

    pub fn has_journal(&self) -> bool {
        self.reports().is_some()
    }

    /// For one question: it ends when its owner stops it, or with the viewer.
    pub fn begin(&self) -> Arc<Stop> {
        let stop = Arc::<Stop>::default();
        let mut running = self.running();
        if running.is_closed {
            stop.stop();
        }
        running.stops.retain(|stop| stop.strong_count() > 0);
        running.stops.push(Arc::downgrade(&stop));
        stop
    }

    /// Somebody else watches from now on. What this viewer still asks ends, and the journal has another writer: a stop that
    /// didn't reach the server is in it, and is sent from there.
    pub fn close(&self) {
        let stops = {
            let mut running = self.running();
            running.is_closed = true;
            std::mem::take(&mut running.stops)
        };
        for stop in stops.iter().filter_map(Weak::upgrade) {
            stop.stop();
        }
        self.reports().take();
    }

    fn running(&self) -> MutexGuard<'_, Running> {
        self.running.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn reports(&self) -> MutexGuard<'_, Option<ReporterQueue>> {
        self.reports.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The play that got this number, for its subtitles. It may be over by the time they ask something of it.
    pub fn served_play(&self, attempt: u64) -> ServedPlay {
        ServedPlay::new(self.server.clone(), self.plays.clone(), attempt)
    }

    /// The viewer's way to the server, for the films they play.
    pub fn connection(&self) -> Arc<Connection> {
        self.server.clone()
    }

    /// What the play that got this number plays now, and what it asked for. None once it is over.
    pub fn playing(&self, attempt: u64) -> Option<(PlaybackPlan, Asked)> {
        self.plays.playing(attempt)
    }

    /// Asks for a report as [`ReporterQueue::ask`] does. The journal must be open.
    pub fn report(
        &self,
        job: Job,
        stop: Arc<Stop>,
        hear: impl FnOnce(Result<Reported, SessionError>) + Send + 'static,
    ) {
        let reports = self.reports();
        match reports.as_ref() {
            Some(reports) => reports.ask(job, stop, hear),
            None if self.running().is_closed => hear(Err(SessionError::STOPPED)),
            None => hear(Err(SessionError::Impossible("the journal is not open"))),
        }
    }

    /// The viewer's plays. What they ask the server waits on the caller's thread.
    pub fn plays(&self) -> &Arc<Plays> {
        &self.plays
    }

    /// Once: a session can be reported from then on. Without a path the journal is forgotten with the viewer.
    pub fn open_journal(
        &self,
        journal_of: Owner,
        path: Option<PathBuf>,
    ) -> Result<(), SessionError> {
        let mut reports = self.reports();
        if reports.is_some() {
            return Err(SessionError::Impossible("the journal is open"));
        }
        let journal = Journal::new(path);
        let reporter = Reporter::new(self.server.clone(), journal, journal_of, self.interval);
        *reports = Some(ReporterQueue::start(reporter, self.interval)?);
        Ok(())
    }

    pub fn call_off(&self, number: u64) {
        self.plays.call_off(number);
    }
}

impl Drop for Viewer {
    fn drop(&mut self) {
        self.close();
    }
}
