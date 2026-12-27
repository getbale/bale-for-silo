//! What the host asks of the session, by name: the calls `app.…` and `saved_list.…` of abi.rs.
//!
//! No error text says what was asked for: that can be an address, a name or an id.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use super::client::Shown;
use super::saved_list::{Before, InFile, ListError, SavedList};
use super::start::Opens;
use super::{AppSession, SessionError, lock};
use crate::api::Stop;
use crate::app_storage::legacy::{self, LegacySession};
use crate::app_storage::{Stores, files, here as stores, names, sign_ins};
use crate::saved_servers::SavedServerState;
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

#[derive(Deserialize)]
struct StartArguments {
    /// What every request says of this app and this device.
    device: Headers,
}

/// For the log.
#[derive(Clone, Copy, Serialize)]
struct Opened {
    servers: usize,
    accounts: usize,
    /// Servers without an account that went.
    pruned: i32,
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
/// account is another one.
fn open_page(device: Headers) -> Result<Opening, String> {
    #[cfg(windows)]
    crate::film_network::start(|| {
        if let Some(session) = here() {
            session.tell(super::News::Network);
        }
    });
    let is_first = APP.get().is_none();
    let opened = open(device).map_err(|error| error.to_string())?;
    let session = here().ok_or_else(|| ListError::Unreadable.to_string())?;
    let is_start = !session.open().has_started;
    let opens = session.open_page().map_err(|error| error.to_string())?;
    Ok(Opening {
        is_start,
        read: is_first.then_some(opened),
        opens,
    })
}

/// The lists that the pages work with: number 0 is the app's own, the others are made up.
fn with_list<T>(list: u64, work: impl FnOnce(&SavedList) -> T) -> Result<T, String> {
    if list == 0 {
        let session = here().ok_or_else(|| ListError::Unreadable.to_string())?;
        return Ok(work(&session.list));
    }
    #[cfg(feature = "debug-probes")]
    if let Some(list) = super::preview::list(list) {
        return Ok(work(&list));
    }
    Err("there is no such list".to_owned())
}

#[derive(Deserialize)]
struct KnownArguments {
    list: u64,
    /// The one the caller has.
    version: u64,
}

#[derive(Serialize)]
struct KnownList<'a> {
    version: u64,
    state: &'a SavedServerState,
}

fn known_list(arguments: &KnownArguments) -> Result<Vec<u8>, String> {
    with_list(arguments.list, |list| {
        // The version first: a change in between is seen the next time.
        let version = list.version();
        if version == arguments.version {
            return answer(());
        }
        let state = &*list.state();
        answer(KnownList { version, state })
    })?
}

/// A change of a list that has nothing to do with whoever is signed in.
#[derive(Deserialize)]
struct ListChange {
    list: u64,
    #[serde(flatten)]
    what: Change,
}

#[derive(Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
enum Change {
    ApproveHttp {
        server: String,
    },
    LearnName {
        server: String,
        name: String,
    },
    RemoveServer {
        id: String,
    },
    // The app's own list changes together with the session.
    #[cfg(feature = "debug-probes")]
    AddServer {
        server: String,
        name: Option<String>,
        verified_id: Option<String>,
    },
    #[cfg(feature = "debug-probes")]
    OpenAccount {
        server_id: String,
        account_id: Option<String>,
    },
    #[cfg(feature = "debug-probes")]
    RemoveAccount {
        id: String,
        removes_server: bool,
    },
}

fn change(list: &SavedList, what: Change) -> Result<(), ListError> {
    match what {
        Change::ApproveHttp { server } => list.approve_http(&server),
        Change::LearnName { server, name } => list.learn_name(&server, &name),
        Change::RemoveServer { id } => list.remove_server(&id).map(drop),
        #[cfg(feature = "debug-probes")]
        Change::AddServer {
            server,
            name,
            verified_id,
        } => list.add_and_activate(&server, name, verified_id),
        #[cfg(feature = "debug-probes")]
        Change::OpenAccount {
            server_id,
            account_id,
        } => list.activate_account(&server_id, account_id),
        #[cfg(feature = "debug-probes")]
        Change::RemoveAccount { id, removes_server } => {
            list.remove_account(&id, removes_server).map(drop)
        }
    }
}

#[derive(Deserialize)]
struct ServerOfList {
    list: u64,
    server: String,
}

#[derive(Deserialize)]
struct NewServer {
    server: String,
    name: Option<String>,
    verified_id: Option<String>,
    shown: Shown,
}

#[derive(Deserialize)]
struct OtherAccount {
    server_id: String,
    account_id: Option<String>,
    shown: Shown,
}

#[derive(Deserialize)]
struct Leaving {
    /// Of the account; empty for the open one.
    #[serde(default)]
    id: String,
    removes_server: bool,
}

/// For the host, which also logs whether the app is starting.
#[derive(Serialize)]
struct Opening {
    is_start: bool,
    /// The list was read for this.
    read: Option<Opened>,
    #[serde(flatten)]
    opens: Opens,
}

/// The questions that the host can still end, by the number it gave them.
static ASKED: Mutex<Vec<(u64, Arc<Stop>)>> = Mutex::new(Vec::new());

#[derive(Deserialize)]
struct CountsArguments {
    list: u64,
    ticket: u64,
}

/// The end of this question. It can come before the question itself, which then asks nothing.
fn asked(ticket: u64) -> Arc<Stop> {
    let mut all = lock(&ASKED);
    if let Some((_, stop)) = all.iter().find(|(asked, _)| *asked == ticket) {
        return stop.clone();
    }
    let stop = Arc::<Stop>::default();
    all.push((ticket, stop.clone()));
    stop
}

/// Waits for every server, so it is not for the UI thread.
fn read_counts(arguments: &CountsArguments) -> Result<usize, String> {
    let CountsArguments { list, ticket } = *arguments;
    let stop = asked(ticket);
    let changed = if list == 0 {
        Ok(here().map_or(0, |session| session.read_profile_counts(&stop)))
    } else {
        made_up_counts(list, &stop)
    };
    lock(&ASKED).retain(|(asked, _)| *asked != ticket);
    changed
}

#[cfg(feature = "debug-probes")]
fn made_up_counts(list: u64, stop: &Stop) -> Result<usize, String> {
    with_list(list, |list| super::preview::read_counts(list, stop))
}

#[cfg(not(feature = "debug-probes"))]
fn made_up_counts(_: u64, _: &Stop) -> Result<usize, String> {
    Ok(0)
}

pub fn call(name: &str, input: &[u8]) -> Result<Vec<u8>, String> {
    match name {
        "saved_list.known" => known_list(&argument(name, input)?),
        "saved_list.change" => {
            let ListChange { list, what } = argument(name, input)?;
            let changed = with_list(list, |list| change(list, what))?;
            answer(changed.map_err(|error| error.to_string())?)
        }
        "saved_list.requires_http_approval" => {
            let ServerOfList { list, server } = argument(name, input)?;
            answer(with_list(list, |list| {
                list.requires_http_approval(&server)
            })?)
        }
        #[cfg(feature = "debug-probes")]
        "saved_list.preview" => answer(super::preview::open()),
        "app.open_page" => {
            let StartArguments { device } = argument(name, input)?;
            answer(open_page(device)?)
        }
        "app.read_profile_counts" => answer(read_counts(&argument(name, input)?)?),
        "app.stop_profile_counts" => {
            let ticket: u64 = argument(name, input)?;
            asked(ticket).stop();
            answer(())
        }
        // Without a list the app has no session, and nobody misses what follows from these.
        "app.known" => answer(here().map(|session| session.known())),
        "app.set_on_screen" => {
            let is_on_screen: bool = argument(name, input)?;
            IS_OFF_SCREEN.store(!is_on_screen, Ordering::Relaxed);
            if let Some(session) = here() {
                session.set_on_screen(is_on_screen);
            }
            answer(())
        }
        "app.retry" => {
            if let Some(session) = here() {
                session.retry();
            }
            answer(())
        }
        _ => {
            let session = here().ok_or_else(|| ListError::Unreadable.to_string())?;
            of_session(session, name, input)
        }
    }
}

fn of_session(session: &AppSession, name: &str, input: &[u8]) -> Result<Vec<u8>, String> {
    match name {
        "app.open_saved" => {
            let server: String = argument(name, input)?;
            done(session.open_saved(&server))
        }
        "app.persist" => done(session.persist(&argument(name, input)?)),
        "app.keep_sign_in" => done(session.keep_sign_in(argument(name, input)?)),
        "app.activate_server" => {
            let NewServer {
                server,
                name,
                verified_id,
                shown,
            } = argument(name, input)?;
            done(session.activate_server(&server, name, verified_id, &shown))
        }
        "app.switch_account" => {
            let OtherAccount {
                server_id,
                account_id,
                shown,
            } = argument(name, input)?;
            done(session.switch_account(&server_id, account_id, &shown))
        }
        "app.clear_profile" => done(session.clear_profile()),
        "app.forget_profile" => {
            let profile: String = argument(name, input)?;
            done(session.forget_profile(Some(&profile)))
        }
        "app.learn_username" => {
            let username: Option<String> = argument(name, input)?;
            done(session.learn_username(username.as_deref()))
        }
        "app.remove_server" => {
            let id: String = argument(name, input)?;
            done(session.remove_server(&id))
        }
        "app.sign_out_account" => {
            let Leaving { id, removes_server } = argument(name, input)?;
            done(session.sign_out_account(&id, removes_server))
        }
        "app.sign_out" => {
            let Leaving { removes_server, .. } = argument(name, input)?;
            done(session.sign_out(removes_server))
        }
        // Waits for the servers, so it is not for the UI thread.
        "app.revoke" => answer(session.revoke(argument(name, input)?)),
        _ => Err(format!("unknown function {name}")),
    }
}

fn done(result: Result<impl Serialize, SessionError>) -> Result<Vec<u8>, String> {
    answer(result.map_err(|error| error.to_string())?)
}

fn argument<T: DeserializeOwned>(name: &str, input: &[u8]) -> Result<T, String> {
    serde_json::from_slice(input).map_err(|_| format!("{name}: another argument was expected"))
}

fn answer(value: impl Serialize) -> Result<Vec<u8>, String> {
    serde_json::to_vec(&value).map_err(|_| "the answer is no JSON".to_owned())
}
