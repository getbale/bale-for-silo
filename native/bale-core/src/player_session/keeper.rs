//! The one viewer who has a player on this device, from the login that is open to the journal of their sessions. A journal has
//! one writer: whoever watches next gets it when the last one is closed.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc};
use std::time::Duration;

use super::asks::Asks;
use super::connection::Connection;
use super::error::SessionError;
use super::journal::Owner;
use super::reporter_queue::{Job, Reported};
use super::viewer::{Viewer, ViewerArguments};
use crate::api::Stop;
use crate::api_session::ApiSession;
pub use crate::playback_progress::PROGRESS_REPORT_INTERVAL;
use crate::sign_in::{ActingAs, Asking, Renewal};
use crate::stored_address::escaped;

/// What the app knows of who is here.
pub trait Around: Send + Sync {
    /// The login that is open.
    fn session(&self) -> Option<Arc<ApiSession>>;

    /// The saved login's own id for the journal (repository/SequencedPlayback.kt): it stays when the tokens are renewed, and
    /// another sign-in has another one.
    fn login_id(&self) -> Result<String, SessionError>;

    /// The journal's file. None: it is kept for as long as the viewer.
    fn journal(&self) -> Result<Option<PathBuf>, SessionError>;

    /// A stop from before didn't reach the server. It stays in the journal.
    fn deferred(&self, when: Deferred, error: SessionError);
}

/// When the stops from before were to be sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Deferred {
    AtAStart,
    AtTheLaunch,
}

/// A viewer whose sessions can be reported.
pub struct Prepared {
    pub session: Arc<ApiSession>,
    pub viewer: Arc<Viewer>,
    pub profile: String,
    /// The server's own id, which every start names.
    pub installation: String,
    login_id: String,
}

/// What was asked of the server for a start that will come.
#[derive(Clone)]
pub struct HeadStart {
    viewer: Arc<Viewer>,
    number: u64,
}

impl HeadStart {
    /// The start won't happen.
    pub fn call_off(&self) {
        self.viewer.call_off(self.number);
    }

    /// No start would take it any more.
    pub fn is_expired(&self) -> bool {
        self.viewer.plays().is_head_start_over(self.number)
    }

    /// Its number for the plays of `viewer`. Somebody else's start asks itself.
    pub fn of(&self, viewer: &Arc<Viewer>) -> Option<u64> {
        Arc::ptr_eq(&self.viewer, viewer).then_some(self.number)
    }
}

pub struct Keeper {
    around: Box<dyn Around>,
    /// How often the server hears where a play is.
    interval: Duration,
    /// The viewer who is prepared. Held while one is: the next start waits, and finds them.
    prepared: Mutex<Option<Arc<Prepared>>>,
    /// The viewer of the last question, by the login it belongs to.
    open: Mutex<Option<(u64, Arc<Viewer>)>>,
    head_starts: AtomicU64,
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn text(value: Option<String>) -> Option<String> {
    value.filter(|text| !text.trim().is_empty())
}

impl Keeper {
    /// `first_head_start`: head starts count from here, so that no play has the number of one.
    pub fn new(around: Box<dyn Around>, interval: Duration, first_head_start: u64) -> Self {
        Keeper {
            around,
            interval,
            prepared: Mutex::default(),
            open: Mutex::default(),
            head_starts: AtomicU64::new(first_head_start),
        }
    }

    /// What the acting viewer has with the server. `without_journal`: a journal is opened for one only once.
    fn viewer(
        &self,
        session: &Arc<ApiSession>,
        without_journal: bool,
    ) -> Result<Arc<Viewer>, SessionError> {
        const NOBODY: SessionError = SessionError::Impossible("Playback needs an active profile.");
        let mut open = locked(&self.open);
        let is_theirs = |login: u64, viewer: &Viewer| {
            login == session.id()
                && viewer.is_current()
                && !(without_journal && viewer.has_journal())
        };
        if let Some((login, viewer)) = open.as_ref()
            && is_theirs(*login, viewer)
        {
            return Ok(viewer.clone());
        }
        let known = session.sign_in().map(|sign_in| sign_in.known());
        let known = known.filter(|known| known.is_signed_in).ok_or(NOBODY)?;
        let profile_id = known.profile.ok_or(NOBODY)?;
        let connection = Connection::new(session.clone(), known.viewer).ok_or(NOBODY)?;
        if let Some((_, last)) = open.take() {
            last.close();
        }
        let arguments = ViewerArguments {
            profile_id,
            viewer: known.viewer,
        };
        // Nobody asks it with JSON.
        let asks = Asks::new(|_, _| {});
        let viewer = Arc::new(Viewer::open(connection, arguments, self.interval, asks));
        *open = Some((session.id(), viewer.clone()));
        Ok(viewer)
    }

    /// Sends the first request of a start now, before the player knows the rest of it. None: nobody is signed in, which the
    /// start itself says.
    pub fn begin_start(&self) -> Option<HeadStart> {
        let viewer = self.viewer(&self.around.session()?, false).ok()?;
        let number = self.head_starts.fetch_add(1, Ordering::Relaxed);
        viewer.plays().begin_head_start(number);
        Some(HeadStart { viewer, number })
    }

    /// The viewer of `session`, ready to report. Waits for the server, and for another start that prepares the same.
    ///
    /// `head_start`: what a start asked for already. The first play of a login then asks only once.
    pub fn prepare(
        &self,
        session: &Arc<ApiSession>,
        head_start: Option<&HeadStart>,
    ) -> Result<Arc<Prepared>, SessionError> {
        let mut prepared = locked(&self.prepared);
        let profile = profile_of(session);
        let profile = profile.ok_or(SessionError::Impossible(
            "Playback needs an active profile.",
        ))?;
        let login_id = self.around.login_id()?;
        let check = || self.check(session, &profile, &login_id);
        check()?;
        if let Some(last) = prepared.as_ref()
            && last.session.id() == session.id()
            && last.profile == profile
            && last.login_id == login_id
        {
            return Ok(last.clone());
        }
        // The login's end closes the viewer, not a stop.
        let stop = Stop::default();
        read_account(session, &stop)?;
        check()?;
        let asks = self.viewer(session, false)?;
        let early = head_start.and_then(|head_start| head_start.of(&asks));
        let offer = asks.plays().offer(early, None, &stop)?;
        check()?;
        // It belongs to the server, and isn't the device's own id (repository/SequencedPlayback.kt).
        let installation = text(offer.capabilities.installation_id.clone());
        let installation = installation.ok_or(SessionError::Impossible(
            "The server has no installation id.",
        ))?;
        if let Some(last) = prepared.take() {
            last.viewer.close();
        }
        let viewer = self.viewer(session, true)?;
        let account = session.sign_in().and_then(|it| it.known().account);
        let account = account.and_then(|account| text(account.id));
        let account_id = account.ok_or(SessionError::Impossible(
            "Load the signed-in account before creating a playback reporter.",
        ))?;
        let owner = Owner {
            origin: escaped(session.shown_address()),
            login_id: login_id.clone(),
            account_id,
            profile_id: profile.clone(),
            installation_id: installation.clone(),
        };
        viewer.open_journal(owner, self.around.journal()?)?;
        // A stop that fails again stays in the journal. It must not hold up a new start (SequencedPlayback.kt).
        if let Err(error) = replay(&viewer) {
            self.around.deferred(Deferred::AtAStart, error);
        }
        if let Err(error) = check() {
            viewer.close();
            return Err(error);
        }
        let ready = Arc::new(Prepared {
            session: session.clone(),
            viewer,
            profile,
            installation,
            login_id,
        });
        *prepared = Some(ready.clone());
        Ok(ready)
    }

    fn check(
        &self,
        session: &Arc<ApiSession>,
        profile: &str,
        login_id: &str,
    ) -> Result<(), SessionError> {
        let is_open = (self.around.session()).is_some_and(|open| open.id() == session.id());
        let is_same = is_open
            && profile_of(session).as_deref() == Some(profile)
            && self.around.login_id()? == login_id;
        match is_same {
            true => Ok(()),
            false => Err(SessionError::Impossible("The playback viewer changed.")),
        }
    }

    /// Sends the stops that are left from before the app's start. It waits for the server.
    pub fn replay_at_launch(&self) {
        let session = self.around.session().filter(is_signed_in);
        let Some(session) = session.filter(|session| profile_of(session).is_some()) else {
            return;
        };
        let replayed = self.prepare(&session, None);
        if let Err(error) = replayed.and_then(|prepared| replay(&prepared.viewer)) {
            self.around.deferred(Deferred::AtTheLaunch, error);
        }
    }
}

fn profile_of(session: &Arc<ApiSession>) -> Option<String> {
    session.sign_in()?.known().profile
}

fn is_signed_in(session: &Arc<ApiSession>) -> bool {
    (session.sign_in()).is_some_and(|sign_in| sign_in.known().is_signed_in)
}

/// The account names the journal's owner. A login that was restored doesn't know it yet.
fn read_account(session: &ApiSession, stop: &Stop) -> Result<(), SessionError> {
    let known = session.sign_in().map(|sign_in| sign_in.known());
    if known.is_none_or(|known| known.account.is_some()) {
        return Ok(());
    }
    let asking = Asking {
        server: &session.server,
        acting: &ActingAs::Current,
        stop,
        renewal: Renewal::Once,
    };
    let read = session.read_account(asking);
    read.map_err(|why| why.for_page())?;
    Ok(())
}

/// Sends the stops from before, and waits until they are sent. Sessions that play are left alone.
fn replay(viewer: &Viewer) -> Result<Reported, SessionError> {
    let (answers, answered) = mpsc::channel();
    viewer.report(Job::Replay {}, viewer.begin(), move |answer| {
        _ = answers.send(answer);
    });
    answered.recv().unwrap_or(Err(SessionError::STOPPED))
}
