//! Everything a signed-in viewer's player has with the server: its sessions and the journal of them. Another login or
//! profile is another viewer.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use serde::Deserialize;

use super::asks::{Answer, Asks, json};
use super::attempt::Asked;
use super::connection::Connection;
use super::error::SessionError;
use super::journal::{Journal, Owner};
use super::plays::{Note, Plays, Request};
use super::reporter::Reporter;
use super::reporter_queue::{Job, ReporterQueue};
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
        }
    }

    /// Never waits. What needs no server is answered at once, on this thread, and the rest from another.
    pub fn ask(&self, number: u64, question: &[u8]) {
        let stop = self.asks.begin(number);
        let answer = match serde_json::from_slice(question) {
            Ok(Question::Request(request)) => {
                return self.plays.ask(&self.asks, number, request, stop);
            }
            Ok(Question::Report(job)) => {
                let reports = self.reports.lock().unwrap_or_else(PoisonError::into_inner);
                if let Some(reports) = reports.as_ref() {
                    return reports.ask(number, job, stop);
                }
                Err(SessionError::Impossible("the journal is not open"))
            }
            Ok(Question::Note(note)) => self.plays.note(number, note),
            Ok(Question::Journal(journal)) => self.open_journal(journal),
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

    fn open_journal(&self, opened: OpenJournal) -> Answer {
        let mut reports = self.reports.lock().unwrap_or_else(PoisonError::into_inner);
        if reports.is_some() {
            return Err(SessionError::Impossible("the journal is open"));
        }
        let journal = Journal::new(opened.path);
        let reporter = Reporter::new(
            self.server.clone(),
            journal,
            opened.journal_of,
            self.interval,
        );
        *reports = Some(ReporterQueue::start(
            reporter,
            self.interval,
            self.asks.clone(),
        )?);
        json(&())
    }

    pub fn call_off(&self, number: u64) {
        self.asks.call_off(number);
        self.plays.call_off(number);
    }
}

impl Drop for Viewer {
    fn drop(&mut self) {
        self.asks.call_off_all();
    }
}
