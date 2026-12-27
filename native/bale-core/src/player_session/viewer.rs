//! Everything a signed-in viewer's player has with the server: its sessions and the journal of them. Another login or
//! profile is another viewer.

use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use serde::Deserialize;

use super::asks::Asks;
use super::connection::Connection;
use super::error::SessionError;
use super::journal::{Journal, Owner};
use super::reporter::Reporter;
use super::reporter_queue::{Job, ReporterQueue};

#[derive(Deserialize)]
pub struct ViewerArguments {
    #[serde(flatten)]
    pub owner: Owner,
    /// Where the journal is; without it, it is forgotten with the viewer.
    pub journal: Option<PathBuf>,
}

pub struct Viewer {
    asks: Arc<Asks>,
    reports: ReporterQueue,
}

impl Viewer {
    /// `interval`: how often the server hears where a play is.
    pub fn open(
        connection: Connection,
        arguments: ViewerArguments,
        interval: Duration,
        asks: Asks,
    ) -> io::Result<Self> {
        let (server, asks) = (Arc::new(connection), Arc::new(asks));
        let journal = Journal::new(arguments.journal);
        let reporter = Reporter::new(server, journal, arguments.owner, interval);
        let reports = ReporterQueue::start(reporter, interval, asks.clone())?;
        Ok(Viewer { asks, reports })
    }

    /// Never waits. The answer to a question that can't be read comes at once, any other from another thread.
    pub fn ask(&self, number: u64, question: &[u8]) {
        let stop = self.asks.begin(number);
        match serde_json::from_slice::<Job>(question) {
            Ok(job) => self.reports.ask(number, job, stop),
            Err(_) => {
                let unknown = SessionError::Broken("the player's question is unknown");
                self.asks.answer(number, Err(unknown));
            }
        }
    }

    pub fn call_off(&self, number: u64) {
        self.asks.call_off(number);
    }
}

impl Drop for Viewer {
    fn drop(&mut self) {
        self.asks.call_off_all();
    }
}
