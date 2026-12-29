use std::io;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicUsize, Ordering};

use serde_json::{Value, json};

use super::*;
use crate::app_storage::legacy::LegacySession;

mod changes;
mod first;
mod recorded;

/// A file that can be full. Clones are the same file.
#[derive(Clone, Default)]
struct Paper {
    text: Arc<Mutex<Option<String>>>,
    writes: Arc<AtomicUsize>,
    is_full: Arc<AtomicBool>,
}

impl Place for Paper {
    fn read(&self) -> io::Result<Option<String>> {
        Ok(lock(&self.text).clone())
    }

    fn write(&self, text: &str) -> io::Result<()> {
        if self.is_full.load(Ordering::SeqCst) {
            return Err(io::ErrorKind::StorageFull.into());
        }
        *lock(&self.text) = Some(text.to_owned());
        self.writes.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
}

impl Paper {
    fn holding(text: impl Into<String>) -> Self {
        let paper = Paper::default();
        *lock(&paper.text) = Some(text.into());
        paper
    }

    fn text(&self) -> String {
        lock(&self.text).clone().unwrap_or_default()
    }

    fn writes(&self) -> usize {
        self.writes.load(Ordering::SeqCst)
    }

    /// The list as the next start of the app reads it.
    fn open(&self) -> Result<SavedList, ListError> {
        SavedList::open(Box::new(self.clone()), &first_read::Nothing)
    }

    fn open_after(&self, before: &dyn Before) -> Result<SavedList, ListError> {
        SavedList::open(Box::new(self.clone()), before)
    }

    /// With a clock that the test sets, at 1000.
    fn open_with_clock(&self) -> (SavedList, Arc<AtomicI64>) {
        let time = Arc::new(AtomicI64::new(1000));
        let clock = time.clone();
        let clock = Box::new(move || clock.load(Ordering::SeqCst));
        let place = Box::new(self.clone());
        let list = SavedList::open_at(place, &first_read::Nothing, clock);
        (list.unwrap(), time)
    }
}

/// What an older version left.
#[derive(Default)]
struct Older {
    servers: Option<String>,
    session: Option<LegacySession>,
    /// The keys without a session in the vault.
    signed_out: Vec<String>,
}

impl Older {
    /// The one session of the very first versions.
    fn session(server: &str) -> Self {
        Older {
            session: Some(LegacySession {
                server_url: Some(server.to_owned()),
                ..LegacySession::default()
            }),
            ..Older::default()
        }
    }
}

impl Before for Older {
    fn servers(&self) -> Result<Option<String>, ListError> {
        Ok(self.servers.clone())
    }

    fn session(&self) -> Result<Option<LegacySession>, ListError> {
        Ok(self.session.clone())
    }

    fn has_session(&self, key: &str) -> bool {
        !self.signed_out.iter().any(|gone| gone == key)
    }
}

fn text(text: &str) -> Option<String> {
    Some(text.to_owned())
}

fn server_of(list: &SavedList) -> SavedServer {
    active(&list.state()).unwrap().clone()
}

fn account_of(list: &SavedList) -> SavedAccount {
    open_account(&list.state()).unwrap().clone()
}

/// The ids of the accounts on a server, in the order they were added.
fn accounts_on(list: &SavedList, server: &str) -> Vec<String> {
    let accounts = rules::accounts_on(&list.state(), server).into_iter();
    accounts.map(|account| account.id).collect()
}

fn display_name(server: &SavedServer) -> String {
    let own = server.user_override_name.as_deref();
    rules::server_display_name(&server.url, server.fetched_name.as_deref(), own)
}
