//! The part of the C ABI about a session's login (sign_in.rs): what C# changes of it, what it may know of it, and what it
//! hears of it.

use std::cell::Cell;
use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{SyncSender, sync_channel};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{Answer, ApiSession, Failed, Start, arguments, asking, plain};
use crate::abi::{bytes, hand_out};
use crate::account_calls::session;
use crate::api::{Api, Stop};
use crate::app_session::{self, AppSession, SessionError};
use crate::sign_in::{
    ActingAs, Fresh, Owner, Renewed, Saved, SignIn, Viewer, is_without_login, may_be_opened,
};

/// The calls that change the login by what the server says, and the one for its headers. None: it is another call.
pub(super) fn run(
    session: &ApiSession,
    sign_in: &Arc<SignIn>,
    start: &Start,
    stop: &Stop,
) -> Option<Result<Answer, Failed>> {
    Some(match start.call.as_str() {
        "login.headers" => headers(sign_in, start, stop),
        "login.resume" => resume(sign_in, start),
        "login.resume_from_file" => resume_from_file(sign_in, start),
        "login.verify_closed" => verify_closed(session, sign_in, start, stop),
        "account.me" => account(session, sign_in, start, stop),
        _ => return None,
    })
}

#[derive(Deserialize)]
struct HeadersArguments {
    /// Of the address the request goes to.
    path: String,
    /// The bearer token that a server has just refused.
    rejected: Option<String>,
}

/// For a request that C# sends itself, and for a player's streams.
fn headers(sign_in: &Arc<SignIn>, start: &Start, stop: &Stop) -> Result<Answer, Failed> {
    let HeadersArguments { path, rejected } = arguments(start)?;
    if rejected.is_none() && is_without_login(&path) {
        sign_in.check(&start.acting)?;
        return plain(sign_in.device());
    }
    plain(&sign_in.headers(&start.acting, stop, rejected.as_deref())?)
}

#[derive(Deserialize)]
struct ResumeArguments {
    refresh_token: String,
}

fn resume(sign_in: &SignIn, start: &Start) -> Result<Answer, Failed> {
    let ResumeArguments { refresh_token } = arguments(start)?;
    plain(&sign_in.resume(refresh_token)?)
}

#[derive(Deserialize)]
struct FileArguments {
    path: PathBuf,
}

fn resume_from_file(sign_in: &SignIn, start: &Start) -> Result<Answer, Failed> {
    let FileArguments { path } = arguments(start)?;
    plain(&sign_in.resume_from_file(&path)?)
}

#[derive(Deserialize)]
struct ClosedArguments {
    since: Viewer,
}

fn verify_closed(
    session: &ApiSession,
    sign_in: &Arc<SignIn>,
    start: &Start,
    stop: &Stop,
) -> Result<Answer, Failed> {
    let ClosedArguments { since } = arguments(start)?;
    if !sign_in.try_closed(since) {
        return plain(&false);
    }
    let acting = ActingAs::Closed(since);
    let mut asking = asking(session, start, stop);
    asking.acting = &acting;
    let is_open = sign_in.ask(asking, may_be_opened)?;
    plain(&(is_open && sign_in.has_verified(since)))
}

fn account(
    session: &ApiSession,
    sign_in: &Arc<SignIn>,
    start: &Start,
    stop: &Stop,
) -> Result<Answer, Failed> {
    // Somebody else may sign in while a refused login is renewed: the answer is about whoever the last request was sent for.
    let asked = Cell::default();
    let ask = |api: Api| {
        asked.set(sign_in.known().viewer);
        session::account(api)
    };
    let account = sign_in.ask(asking(session, start, stop), ask)?;
    let answer = plain(&account);
    sign_in.learn_account(asked.get(), account);
    answer
}

/// A change that needs no server.
#[derive(Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
enum Change {
    Restore(Saved),
    SignIn(Fresh),
    Forget,
    UseProfile {
        profile: Option<String>,
        proof: Option<String>,
    },
    /// Answers with [`Closed`], or null when there is no way back.
    CloseProfile,
    /// Answers whether it is open again.
    Reopen {
        since: Viewer,
    },
    /// The app works with this server from now on (app_session.rs), and saves what the login becomes. Answers whether it does.
    BecomeOpen,
    /// The server ended the session. Answers whether the sign-in page has to open; null when that couldn't be saved.
    Expire,
    /// How many profiles the account has.
    ProfileCount {
        count: i32,
    },
    /// Keeps the login in this file, and what it becomes, for the command-line tool. Answers whether there is one.
    KeepInFile {
        path: PathBuf,
    },
    /// For the .NET tests: the login itself, or null when nobody is signed in.
    #[cfg(feature = "debug-probes")]
    Tokens,
    #[cfg(feature = "debug-probes")]
    SetTime {
        time: i64,
    },
}

#[derive(Serialize)]
struct Closed {
    since: Viewer,
    profile: String,
}

/// Text that says why something failed is for the log, and says nothing of the login.
fn change(session: &ApiSession, sign_in: &Arc<SignIn>, change: Change) -> Result<Value, String> {
    let app = |work: &dyn Fn(&AppSession) -> Result<Value, SessionError>| match app_session::here()
    {
        Some(app) => work(app).map_err(|error| error.to_string()),
        None => Err("The app has no session.".to_owned()),
    };
    match change {
        Change::Restore(saved) => sign_in.restore(saved),
        Change::SignIn(fresh) => sign_in.sign_in(fresh),
        Change::Forget => sign_in.forget(),
        Change::UseProfile { profile, proof } => sign_in.use_profile(profile, proof),
        Change::CloseProfile => {
            let closed = sign_in.close_profile();
            return Ok(json!(
                closed.map(|(since, profile)| Closed { since, profile })
            ));
        }
        Change::Reopen { since } => return Ok(json!(sign_in.reopen(since))),
        Change::BecomeOpen => {
            return app(&|app| Ok(json!(app.connect(&session.server, sign_in)?)));
        }
        Change::Expire => return app(&|app| Ok(json!(app.expire(sign_in)?))),
        Change::ProfileCount { count } => {
            return app(&|app| Ok(json!(app.record_profile_count(sign_in, count)?)));
        }
        Change::KeepInFile { path } => {
            let kept = sign_in.keep_in_file(path, session.server.clone());
            let kept = kept.map_err(|_| "The login could not be written.".to_owned())?;
            return Ok(json!(kept));
        }
        #[cfg(feature = "debug-probes")]
        Change::Tokens => return Ok(json!(sign_in.kept())),
        #[cfg(feature = "debug-probes")]
        Change::SetTime { time } => sign_in
            .set_time
            .store(time, std::sync::atomic::Ordering::Relaxed),
    }
    Ok(Value::Null)
}

/// Changes the login. `json` is a [`Change`]. 0: `output` holds the answer as JSON; 1: it holds a text that says why nothing
/// changed. Both are to be released with `bale_core_free`. -1: there is no login, or the change can't be read.
///
/// # Safety
///
/// A non-null `session` must be open, `json` point to `json_len` readable bytes, and `output` and `output_len` be null or
/// writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_login_change(
    session: *const ApiSession,
    json: *const u8,
    json_len: usize,
    output: *mut *mut u8,
    output_len: *mut usize,
) -> i32 {
    // SAFETY: a non-null session is open and the range readable by the ABI contract.
    let (session, json) = unsafe { (session.as_ref(), bytes(json, json_len)) };
    let sign_in = session.and_then(ApiSession::sign_in);
    // What is wrong with it isn't reported: it can hold the login.
    let wanted = json.and_then(|json| serde_json::from_slice::<Change>(json).ok());
    let (Some(session), Some(sign_in), Some(wanted)) = (session, sign_in, wanted) else {
        return -1;
    };
    if output.is_null() || output_len.is_null() {
        return -1;
    }
    let changed = catch_unwind(AssertUnwindSafe(|| change(session, sign_in, wanted)));
    let (code, answer) = match changed {
        Ok(Ok(answer)) => (0, serde_json::to_vec(&answer).unwrap_or_default()),
        Ok(Err(why)) => (1, why.into_bytes()),
        Err(_) => return -1,
    };
    // SAFETY: checked non-null above; the caller guarantees they are writable.
    unsafe { hand_out(answer, output, output_len) };
    code
}

/// Gives C# what it may know of the login (sign_in.rs's `Known`) as JSON when its version is another one than `version`,
/// which then takes the new one. 1: `output` holds it, to be released with `bale_core_free`. 0: nothing changed, and nothing
/// was written. -1: there is no login, or a pointer is null.
///
/// # Safety
///
/// A non-null `session` must be open; `version`, `output` and `output_len` null or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_login_known(
    session: *const ApiSession,
    version: *mut u64,
    output: *mut *mut u8,
    output_len: *mut usize,
) -> i32 {
    // SAFETY: a non-null session is open and a non-null version readable by the ABI contract.
    let (session, version) = unsafe { (session.as_ref(), version.as_mut()) };
    let (Some(sign_in), Some(version)) = (session.and_then(ApiSession::sign_in), version) else {
        return -1;
    };
    if output.is_null() || output_len.is_null() {
        return -1;
    }
    if sign_in.version() == *version {
        return 0;
    }
    let known = sign_in.known();
    let Ok(json) = serde_json::to_vec(&known) else {
        return -1;
    };
    *version = known.version;
    // SAFETY: checked non-null above; the caller guarantees they are writable.
    unsafe { hand_out(json, output, output_len) };
    1
}

/// What C# hears of a login, from any thread. `ended` is null when the login in use was renewed: no request goes on with it before
/// C# returns. Otherwise the session is over, and C# gives `ended` back with [`bale_core_login_end_shown`] once the sign-in
/// page is open.
type Hear = extern "C" fn(context: *mut c_void, ended: *const EndShown);

/// C#'s word that the end of a session is shown.
pub struct EndShown(SyncSender<()>);

struct Host {
    hear: Hear,
    context: usize,
}

impl Owner for Host {
    fn renewed(&self, renewed: &Renewed) {
        // C# saves the login that is in use, and this one isn't.
        if !renewed.is_in_use {
            return;
        }
        (self.hear)(self.context as *mut c_void, std::ptr::null());
    }

    fn ended(&self) {
        let (shown, wait) = sync_channel(1);
        let shown = Box::into_raw(Box::new(EndShown(shown)));
        (self.hear)(self.context as *mut c_void, shown);
        // It also goes on when C# gives up on it.
        let _ = wait.recv();
    }
}

/// Says who hears of the changes that the login makes itself. 0 on success.
///
/// # Safety
///
/// A non-null `session` must be open. `hear` and `context` must stay valid as long as the program runs: a renewal outlives
/// the session.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_login_listen(
    session: *const ApiSession,
    hear: Option<Hear>,
    context: *mut c_void,
) -> i32 {
    // SAFETY: a non-null session is open by the ABI contract.
    let session = unsafe { session.as_ref() };
    let (Some(sign_in), Some(hear)) = (session.and_then(ApiSession::sign_in), hear) else {
        return -1;
    };
    sign_in.belongs_to(Arc::new(Host {
        hear,
        context: context as usize,
    }));
    0
}

/// The sign-in page is open, or there is no app left to open it. The requests that waited for that fail now.
///
/// # Safety
///
/// `ended` must come from a [`Hear`] and be given back once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_login_end_shown(ended: *const EndShown) {
    if !ended.is_null() {
        // SAFETY: `ended` handed this box to C#.
        let EndShown(shown) = *unsafe { Box::from_raw(ended.cast_mut()) };
        let _ = shown.send(());
    }
}

/// What C# hears of the app's session (app_session.rs's `News`), from any thread.
type HearNews = extern "C" fn(news: i32);

/// Says who hears what changes in the app's session. Once, after `app.open`. 0 on success.
#[unsafe(no_mangle)]
pub extern "C" fn bale_core_app_listen(hear: Option<HearNews>) -> i32 {
    let (Some(app), Some(hear)) = (app_session::here(), hear) else {
        return -1;
    };
    app.listen(Box::new(move |news| hear(news as i32)));
    0
}
