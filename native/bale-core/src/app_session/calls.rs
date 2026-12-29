//! The one session of the app: how it opens, and what leaves the screen with it.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

use super::saved_list::{Before, InFile, ListError, SavedList};
use super::start::Opens;
use super::{AppSession, SessionError};
use crate::app_storage::legacy::{self, LegacySession};
use crate::app_storage::{Stores, files, here as stores, names, sign_ins};
use crate::sign_in::Headers;

static APP: OnceLock<Result<Arc<AppSession>, ListError>> = OnceLock::new();

/// The app may leave the screen before its list was read.
static IS_OFF_SCREEN: AtomicBool = AtomicBool::new(false);

/// The app's session. None while it isn't open, or when the saved list can't be read.
pub fn here() -> Option<&'static Arc<AppSession>> {
    APP.get()?.as_ref().ok()
}

/// What older versions kept on this device.
struct OnThisDevice<'a>(&'a Stores);

impl Before for OnThisDevice<'_> {
    fn servers(&self) -> Result<Option<String>, ListError> {
        let path = file(self.0, names::SERVERS_V1_FILE)?;
        files::read(&path).map_err(|_| ListError::Unreadable)
    }

    fn session(&self) -> Result<Option<LegacySession>, ListError> {
        let session = legacy::session(self.0).map_err(|_| ListError::Unreadable)?;
        Ok(Some(session))
    }

    fn has_session(&self, key: &str) -> bool {
        sign_ins::has_session(self.0, key)
    }
}

fn file(stores: &Stores, name: &str) -> Result<std::path::PathBuf, ListError> {
    let folder = stores.folder.as_ref().map_err(|_| ListError::Unreadable)?;
    Ok(folder.join(name))
}

/// What was read at the start, for the log.
#[derive(Clone, Copy, Debug)]
pub struct Opened {
    pub servers: usize,
    pub accounts: usize,
    /// Servers without an account that went.
    pub pruned: i32,
}

/// Where the saved servers and accounts lead to.
#[derive(Debug)]
pub struct Opening {
    /// The app has just started.
    pub is_start: bool,
    /// The list was read for this.
    pub read: Option<Opened>,
    pub opens: Opens,
}

/// Opens the session, once: a list that can't be read isn't read again until the next start.
fn open(device: Headers) -> Result<Opened, ListError> {
    let mut pruned = 0;
    let open = || {
        let place = InFile(file(stores(), names::SERVERS_FILE)?);
        let list = SavedList::open(Box::new(place), &OnThisDevice(stores()))?;
        pruned = list.remove_accountless_servers()?;
        let session = AppSession::new(stores(), list, device);
        session.set_on_screen(!IS_OFF_SCREEN.load(Ordering::Relaxed));
        Ok(session)
    };
    let session = APP.get_or_init(open).as_ref().map_err(|error| *error)?;
    let state = session.list.state();
    Ok(Opened {
        servers: state.entries.len(),
        accounts: state.accounts.len(),
        pruned,
    })
}

/// Everything between the app's start and its first page: what is saved is read, taken over from older versions and cleared
/// of servers without an account, and a saved login is prepared for its client. Later it says what to open whenever the open
/// account is another one. `device`: what every request says of this app and this device.
pub fn open_page(device: Headers) -> Result<Opening, SessionError> {
    #[cfg(windows)]
    crate::film_network::start(|| {
        if let Some(session) = here() {
            session.tell(super::News::Network);
        }
    });
    let is_first = APP.get().is_none();
    let opened = open(device)?;
    let session = here().ok_or(ListError::Unreadable)?;
    let is_start = !session.open().has_started;
    let opens = session.open_page()?;
    Ok(Opening {
        is_start,
        read: is_first.then_some(opened),
        opens,
    })
}

/// The app comes on screen, or leaves it. It may do so before its list was read.
pub fn set_on_screen(is_on_screen: bool) {
    IS_OFF_SCREEN.store(!is_on_screen, Ordering::Relaxed);
    if let Some(session) = here() {
        session.set_on_screen(is_on_screen);
    }
}
