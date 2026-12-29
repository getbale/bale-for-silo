//! Everything a signed-in viewer's player has with the server: its sessions and the journal of them. Another login or
//! profile is another viewer.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;

use serde::Deserialize;

use super::asks::{Answer, Asks, json};
use super::attempt::Asked;
use super::connection::Connection;
use super::ended::ServerEnd;
use super::error::SessionError;
use super::journal::{Journal, Owner};
use super::plays::{Note, Plays, Request};
use super::reporter::Reporter;
use super::reporter_queue::{Job, Reported, ReporterQueue};
use crate::api::Stop;
use crate::models::PlaybackPlan;
use crate::player_subtitles::served_play::ServedPlay;
use crate::track_preferences::{PlayedTitle, PlayerTrackPlayed};

#[derive(Deserialize)]
pub struct ViewerArguments {
    pub profile_id: String,
    /// Who has to be signed in, with that profile.
    pub viewer: crate::sign_in::Viewer,
}

pub struct Viewer {
    server: Arc<Connection>,
    asks: Arc<Asks>,
    plays: Arc<Plays>,
    /// How often the server hears where a play is.
    interval: Duration,
    /// None until the journal is open.
    reports: Mutex<Option<ReporterQueue>>,
    /// What still runs for the viewer's questions in Rust.
    running: Mutex<Running>,
}

#[derive(Default)]
struct Running {
    is_closed: bool,
    stops: Vec<Weak<Stop>>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Question {
    Report(Job),
    Request(Request),
    Note(Note),
    Journal(OpenJournal),
}

/// Opens the journal, once. A session can be reported from then on.
#[derive(Deserialize)]
struct OpenJournal {
    journal_of: Owner,
    /// Without it, the journal is forgotten with the viewer.
    path: Option<PathBuf>,
}

impl Viewer {
    pub fn open(
        connection: Connection,
        arguments: ViewerArguments,
        interval: Duration,
        asks: Asks,
    ) -> Self {
        let server = Arc::new(connection);
        Viewer {
            plays: Arc::new(Plays::new(server.clone(), arguments.profile_id)),
            server,
            asks: Arc::new(asks),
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

    /// For one question in Rust: it ends when its owner stops it, or with the viewer.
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
        self.asks.call_off_all();
        self.reports().take();
    }

    fn running(&self) -> MutexGuard<'_, Running> {
        self.running.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn reports(&self) -> MutexGuard<'_, Option<ReporterQueue>> {
        self.reports.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Never waits. What needs no server is answered at once, on this thread, and the rest from another.
    pub fn ask(&self, number: u64, question: &[u8]) {
        let stop = self.asks.begin(number);
        let answer = match serde_json::from_slice(question) {
            Ok(Question::Request(request)) => {
                return self.plays.ask(&self.asks, number, request, stop);
            }
            Ok(Question::Report(job)) => {
                let reports = self.reports();
                if let Some(reports) = reports.as_ref() {
                    let asks = self.asks.clone();
                    return reports.ask(job, stop, move |reported| {
                        asks.answer(number, reported.and_then(json_of));
                    });
                }
                Err(SessionError::Impossible("the journal is not open"))
            }
            Ok(Question::Note(note)) => self.plays.note(number, note),
            Ok(Question::Journal(OpenJournal { journal_of, path })) => {
                (self.open_journal(journal_of, path)).and_then(|()| json(&()))
            }
            Err(_) => Err(SessionError::Broken("the player's question is unknown")),
        };
        self.asks.answer(number, answer);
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

    /// The viewer's picks of tracks that this play plays now, once each, with what remembers them for `title`.
    pub fn played_tracks(&self, attempt: u64, title: &PlayedTitle) -> Vec<PlayerTrackPlayed> {
        self.plays.played_tracks(attempt, title)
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
        self.asks.call_off(number);
        self.plays.call_off(number);
    }
}

/// As the caller reads it.
fn json_of(reported: Reported) -> Answer {
    match reported {
        Reported::Done => json(&()),
        Reported::Replayed(count) => json(&count),
        Reported::Over(end) => json(&serde_json::json!({ "end": end.map(ServerEnd::name) })),
    }
}

impl Drop for Viewer {
    fn drop(&mut self) {
        self.close();
    }
}
