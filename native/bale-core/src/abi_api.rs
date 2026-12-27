//! C ABI of the Silo API calls that run in Rust (api.rs): C# opens a session per server, starts a call by name with its
//! arguments, is told once when it is done, and reads the JSON result. The session has the login (abi_api/login.rs).

use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::abi::bytes;
use crate::account_calls;
use crate::api::{Api, ApiError, Refusal, Stop};
pub use crate::api_session::ApiSession;
use crate::api_session::Login;
use crate::artwork_settings;
use crate::calendar_calls;
use crate::catalog::Page;
use crate::catalog::title::Title;
use crate::grid_calls::{self, GridAnswer};
use crate::landing_calls::{self, LandingAnswer};
use crate::playback_calls::{connection, markers, session as playback};
use crate::player_session::error::SessionError;
use crate::rating_sources;
use crate::request_calls;
use crate::server_probe;
use crate::settings_calls;
use crate::sign_in::{ActingAs, Asking, Headers, MayRefuseLogin, NoLogin, Renewal, Unanswered};
use crate::title_calls::{self, Write};
use crate::viewer_settings::{ChangeArguments, ReadArguments};

mod household;
mod login;
mod settings;
mod titles;

pub struct ApiCall {
    stop: Stop,
    result: OnceLock<CallResult>,
}

struct CallResult {
    succeeded: bool,
    json: Vec<u8>,
    /// The page a landing call made, until the caller takes it.
    page: Mutex<Option<Page>>,
}

#[derive(Deserialize)]
struct Start {
    call: String,
    #[serde(default)]
    acting: ActingAs,
    /// A refused login is the answer: nobody but whoever asked may send the request again.
    #[serde(default)]
    sent_once: bool,
    #[serde(default)]
    arguments: Value,
}

/// What C# makes its exceptions of (BaleCoreApi.cs).
#[derive(Serialize)]
#[serde(tag = "error", rename_all = "snake_case")]
pub(crate) enum Failed {
    Stopped,
    /// `failure`: http_request.rs's `Failure`.
    NoAnswer {
        failure: u32,
    },
    Refused(Refusal),
    Unreadable,
    Invalid {
        message: &'static str,
    },
    OtherQuery,
    /// Bale's own mistake: an unknown call, or a panic.
    Broken {
        message: String,
    },
    /// Only a player's questions fail in the ways from here on (player_session/error.rs). `code`: the system's own.
    Journal {
        code: Option<i32>,
    },
    DamagedJournal,
    Impossible {
        message: &'static str,
    },
    Position,
    /// The server ended the session, and the sign-in page is open.
    LoginEnded,
    /// The server refused to renew the login: what the call asks for was not refused.
    NotRenewed(Refusal),
}

impl MayRefuseLogin for Failed {
    fn is_login_rejected(&self) -> bool {
        matches!(self, Failed::Refused(refusal) if refusal.login_rejected)
    }
}

impl From<NoLogin> for Failed {
    fn from(why: NoLogin) -> Self {
        match why {
            NoLogin::Stopped | NoLogin::OtherViewer => Failed::Stopped,
            NoLogin::Over => Failed::LoginEnded,
            NoLogin::Empty => Failed::Impossible {
                message: "The server returned an empty refresh response.",
            },
            NoLogin::Failed(ApiError::Refused(refusal)) => Failed::NotRenewed(refusal),
            NoLogin::Failed(error) => error.into(),
        }
    }
}

impl<E: Into<Failed>> From<Unanswered<E>> for Failed {
    fn from(why: Unanswered<E>) -> Self {
        match why {
            Unanswered::NoLogin(why) => why.into(),
            Unanswered::Failed(error) => error.into(),
        }
    }
}

impl From<ApiError> for Failed {
    fn from(error: ApiError) -> Self {
        match error {
            ApiError::Stopped => Failed::Stopped,
            ApiError::NoAnswer(failure) => Failed::NoAnswer {
                failure: failure as u32,
            },
            ApiError::Refused(refusal) => Failed::Refused(refusal),
            ApiError::Unreadable => Failed::Unreadable,
            ApiError::Invalid(message) => Failed::Invalid { message },
            ApiError::OtherQuery => Failed::OtherQuery,
        }
    }
}

impl From<SessionError> for Failed {
    fn from(error: SessionError) -> Self {
        match error {
            SessionError::Api(error) => error.into(),
            SessionError::Journal(error) => Failed::Journal {
                code: error.raw_os_error(),
            },
            SessionError::DamagedJournal => Failed::DamagedJournal,
            SessionError::Impossible(message) => Failed::Impossible { message },
            SessionError::Position => Failed::Position,
            SessionError::Broken(message) => broken(message.to_owned()),
        }
    }
}

/// A call's JSON result, and the page that goes to C# as a handle instead.
type Answer = (Vec<u8>, Option<Page>);

fn run(
    session: &ApiSession,
    start: &Start,
    stop: &Stop,
    write: Option<&Write>,
) -> Result<Answer, Failed> {
    if let Some(answer) = titles::run(session, start, stop, write) {
        return answer;
    }
    let sign_in = match &session.login {
        Login::SignedIn(sign_in) => sign_in,
        Login::Nobody => return ask_server(session, start, session.api(&Headers::new(), stop)),
        Login::Device(headers) => return ask_server(session, start, session.api(headers, stop)),
    };
    if let Some(answer) = login::run(session, sign_in, start, stop) {
        return answer;
    }
    let ask = |api: Api| ask_server(session, start, api);
    Ok(sign_in.ask(asking(session, start, stop), ask)?)
}

/// As whom a call is sent, and how often.
fn asking<'a>(session: &'a ApiSession, start: &'a Start, stop: &'a Stop) -> Asking<'a> {
    Asking {
        server: &session.server,
        acting: &start.acting,
        stop,
        renewal: match start.sent_once {
            true => Renewal::Never,
            false => Renewal::Once,
        },
    }
}

fn ask_server(session: &ApiSession, start: &Start, api: Api) -> Result<Answer, Failed> {
    let memory = &session.memory;
    match start.call.as_str() {
        "settings.artwork" => {
            let settings = artwork_settings::read(api, &memory.settings_contract)?;
            Ok((json(&settings)?, None))
        }
        "settings.playback" => {
            let ReadArguments { viewer } = arguments(start)?;
            plain(&memory.settings.read_playback(api, viewer)?)
        }
        "settings.subtitles" => {
            let ReadArguments { viewer } = arguments(start)?;
            plain(&memory.settings.read_subtitles(api, viewer)?)
        }
        "settings.change" => {
            let ChangeArguments { viewer, change } = arguments(start)?;
            plain(&memory.settings.change(api, viewer, &change)?)
        }
        "settings.card_overlays" => plain(&settings_calls::card_overlays(api, &arguments(start)?)?),
        "landing.home" => landing(landing_calls::home(
            api,
            &memory.settings_contract,
            &memory.item_limit,
            &arguments(start)?,
        )?),
        "landing.for_you" => landing(landing_calls::for_you(api, &arguments(start)?)?),
        "grid.page" => grid(grid_calls::page(api, &arguments(start)?)?),
        "library.collections" => grid(grid_calls::collections(api, &arguments(start)?)?),
        "title.read" => {
            let read = title_calls::title(api, &arguments(start)?)?;
            title(Arc::new(read))
        }
        "title.kept" => title(memory.titles.title(api, &arguments(start)?)?),
        "title.page_ahead" => plain(&memory.titles.read_page_ahead(api, &arguments(start)?)?),
        "title.seasons" => plain(&title_calls::seasons(api, &arguments(start)?)?),
        "title.episodes" => plain(&title_calls::episodes(api, &arguments(start)?)?),
        "title.collections" => {
            let (row, page) = title_calls::collections(api, &arguments(start)?)?.unzip();
            Ok((json(&row)?, page.map(Page::Landing)))
        }
        "title.favorite" => plain(&title_calls::is_favorite(api, &arguments(start)?)?),
        "calendar.month" => {
            let (contract, art) = (&memory.settings_contract, &memory.calendar_art);
            let (facts, month) = calendar_calls::month(api, contract, art, &arguments(start)?)?;
            Ok((json(&facts)?, Some(Page::Calendar(month))))
        }
        "calendar.art" => plain(&calendar_calls::art(
            api,
            &memory.calendar_art,
            &arguments(start)?,
        )?),
        "ratings.sources" => plain(&rating_sources::shown(api)?),
        "device.capability" => plain(&account_calls::device::capability(api)?),
        "device.start" => plain(&account_calls::device::start(api, &arguments(start)?)?),
        "device.poll" => plain(&account_calls::device::poll(api, &arguments(start)?)?),
        "device.cancel" => plain(&account_calls::device::cancel(api, &arguments(start)?)?),
        "session.logout" => plain(&account_calls::session::logout(api)?),
        "account.me" => plain(&account_calls::session::account(api)?),
        "account.libraries" => plain(&account_calls::profiles::libraries(api)?),
        "profiles.list" => plain(&account_calls::profiles::list(api)?),
        "playback.capabilities" => plain(&playback::capabilities(api)?),
        "playback.markers" => {
            let markers = markers::of_file(api, &arguments(start)?)?;
            Ok((json(&())?, markers.map(Page::Markers)))
        }
        "playback.connection" => plain(&connection::state(api)?),
        "playback.speed_test" => plain(&connection::speed_test(api, &arguments(start)?)?),
        "playback.speed_report" => plain(&connection::report_speed(api, &arguments(start)?)?),
        "playback.reset_limit" => plain(&connection::reset_limit(api)?),
        "server.info" => plain(&server_probe::info(api)?),
        "server.version" => plain(&server_probe::version(api)?),
        "server.identity" => plain(&server_probe::identity(api)?),
        "server.name" => plain(&server_probe::name(api)?),
        "server.branding" => plain(&server_probe::branding(api)?),
        "requests.status" => plain(&request_calls::status(
            api,
            &memory.requests,
            &arguments(start)?,
        )?),
        name => Err(broken(format!("unknown call {name}"))),
    }
}

/// The error names only the call, never its arguments.
fn arguments<'a, T: Deserialize<'a>>(start: &'a Start) -> Result<T, Failed> {
    T::deserialize(&start.arguments)
        .map_err(|_| broken(format!("{}: the arguments don't fit this call", start.call)))
}

fn landing(answer: LandingAnswer) -> Result<Answer, Failed> {
    Ok((json(&answer.facts)?, answer.page.map(Page::Landing)))
}

fn title(title: Arc<Title>) -> Result<Answer, Failed> {
    Ok((json(&*title)?, Some(Page::Title(title))))
}

fn grid(answer: GridAnswer) -> Result<Answer, Failed> {
    Ok((json(&answer.facts)?, answer.page))
}

/// A result without a page.
fn plain(result: &impl Serialize) -> Result<Answer, Failed> {
    Ok((json(result)?, None))
}

fn json(value: &impl Serialize) -> Result<Vec<u8>, Failed> {
    serde_json::to_vec(value).map_err(|_| broken("the result is not JSON".into()))
}

fn broken(message: String) -> Failed {
    Failed::Broken { message }
}

type Done = extern "C" fn(*mut c_void);

/// What a session is opened with.
#[derive(Deserialize)]
struct Open {
    /// The server's address without a slash at its end.
    server: String,
    /// What every request says of the app and the device.
    device: Headers,
    /// Somebody signs in with it. Without one it stays a session of the device.
    has_viewer: bool,
}

/// Opens a session for a server. `json` is an [`Open`]. Null when it can't be read.
///
/// # Safety
///
/// `json` must point to `json_len` readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_api_open(json: *const u8, json_len: usize) -> *const ApiSession {
    // SAFETY: the caller guarantees the range is readable.
    let json = unsafe { bytes(json, json_len) }.unwrap_or_default();
    let Ok(open) = serde_json::from_slice::<Open>(json) else {
        return std::ptr::null();
    };
    let session = match open.has_viewer {
        true => ApiSession::of_viewer(open.server, open.device),
        false => ApiSession::of_device(open.server, open.device),
    };
    Arc::into_raw(Arc::new(session))
}

/// Releases the caller's session. Calls under way keep it until they end.
///
/// # Safety
///
/// A non-null `session` must come from [`bale_core_api_open`] and be closed once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_api_close(session: *const ApiSession) {
    if !session.is_null() {
        // SAFETY: open handed this reference to the caller.
        drop(unsafe { Arc::from_raw(session) });
    }
}

/// Starts the call that `json` (`{"call", "acting", "arguments"}`) names, on a thread of its own. `done` is called once from
/// there when the result is ready, also after a stop and after the caller freed the call. 0 on success; then `out`
/// holds the call, to be released with [`bale_core_api_free`].
///
/// # Safety
///
/// `session` must be open, `json` point to `json_len` readable bytes and `out` be writable. `done` and `context` must
/// stay valid until `done` was called.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_api_start(
    session: *const ApiSession,
    json: *const u8,
    json_len: usize,
    done: Option<Done>,
    context: *mut c_void,
    out: *mut *const ApiCall,
) -> i32 {
    // SAFETY: the caller guarantees the range is readable.
    let json = unsafe { bytes(json, json_len) };
    let (false, false, Some(json), Some(done)) = (session.is_null(), out.is_null(), json, done)
    else {
        return -1;
    };
    // The arguments can hold a code or a token, so nothing of what is wrong with the JSON is reported.
    let Ok(start) = serde_json::from_slice::<Start>(json) else {
        return -1;
    };
    // SAFETY: the session is open, so this takes one more reference to it.
    let session = unsafe {
        Arc::increment_strong_count(session);
        Arc::from_raw(session)
    };
    let call = Arc::new(ApiCall {
        stop: Stop::default(),
        result: OnceLock::new(),
    });
    let worker = Arc::clone(&call);
    let write = titles::begin(&session.memory.titles, &start.call);
    let context = context as usize;
    let spawned = std::thread::Builder::new()
        .name("bale-api".into())
        .spawn(move || {
            let run = || run(&session, &start, &worker.stop, write.as_ref());
            let result = catch_unwind(AssertUnwindSafe(run))
                .unwrap_or_else(|_| Err(broken(format!("{} panicked", start.call))));
            // It is over before C# hears of it.
            drop(write);
            let _ = worker.result.set(match result {
                Ok((json, page)) => CallResult {
                    succeeded: true,
                    json,
                    page: Mutex::new(page),
                },
                Err(failed) => CallResult {
                    succeeded: false,
                    json: serde_json::to_vec(&failed).unwrap_or_default(),
                    page: Mutex::new(None),
                },
            });
            done(context as *mut c_void);
        });
    if spawned.is_err() {
        return -1;
    }
    // SAFETY: the caller guarantees `out` is writable; it now owns one reference.
    unsafe { out.write(Arc::into_raw(call)) };
    0
}

/// Ends a call early: its result is then the error `stopped`, unless it was already on its way.
///
/// # Safety
///
/// A non-null `call` must be live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_api_stop(call: *const ApiCall) {
    // SAFETY: a non-null call is live by the ABI contract.
    if let Some(call) = unsafe { call.as_ref() } {
        call.stop.stop();
    }
}

/// The result of a call that is done: 0 for a result, 1 for an error, -1 when there is none yet. `json` stays readable
/// until the call is freed.
///
/// # Safety
///
/// A non-null `call` must be live, and `json` and `json_len` writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_api_result(
    call: *const ApiCall,
    json: *mut *const u8,
    json_len: *mut usize,
) -> i32 {
    // SAFETY: a non-null call is live by the ABI contract.
    let Some(result) = (unsafe { call.as_ref() }).and_then(|call| call.result.get()) else {
        return -1;
    };
    if json.is_null() || json_len.is_null() {
        return -1;
    }
    // SAFETY: both are writable by the ABI contract.
    unsafe {
        json.write(result.json.as_ptr());
        json_len.write(result.json.len());
    }
    i32::from(!result.succeeded)
}

/// Hands out the page the call made, once, to be released with `bale_core_page_free`. Null when there is none, when it
/// was taken already, or while the call runs. A page nobody takes is freed with the call.
///
/// # Safety
///
/// A non-null `call` must be live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_api_page(call: *const ApiCall) -> *const Page {
    // SAFETY: a non-null call is live by the ABI contract.
    let result = unsafe { call.as_ref() }.and_then(|call| call.result.get());
    let page = result.and_then(|result| {
        let mut page = result.page.lock().unwrap_or_else(PoisonError::into_inner);
        page.take()
    });
    page.map_or(std::ptr::null(), |page| Box::into_raw(Box::new(page)))
}

/// # Safety
///
/// A non-null `call` must come from [`bale_core_api_start`] and be freed once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_api_free(call: *const ApiCall) {
    if !call.is_null() {
        // SAFETY: start handed this reference to the caller.
        drop(unsafe { Arc::from_raw(call) });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_http::{Reply, TestServer};
    use serde_json::json;
    use std::sync::mpsc;
    use std::time::Duration;

    extern "C" fn notify(context: *mut c_void) {
        // SAFETY: each start hands one boxed sender to its one completion.
        let sender = unsafe { Box::from_raw(context.cast::<mpsc::Sender<()>>()) };
        let _ = sender.send(());
    }

    fn opened_for(server: &str, has_viewer: bool) -> String {
        json!({ "server": server, "device": [], "has_viewer": has_viewer }).to_string()
    }

    /// Starts a call, waits for it (after a stop when asked to) and reads its result.
    fn call(server: &str, start: Value, stop: bool) -> (i32, Value) {
        let is_about_login = start["call"]
            .as_str()
            .is_some_and(|it| it.starts_with("login."));
        let start = start.to_string();
        let (sender, done) = mpsc::channel::<()>();
        let context = Box::into_raw(Box::new(sender)).cast();
        // SAFETY: every pointer is live for its call, and what was opened or started is released once below.
        unsafe {
            let open = opened_for(server, is_about_login);
            let session = bale_core_api_open(open.as_ptr(), open.len());
            let mut call = std::ptr::null();
            let started = bale_core_api_start(
                session,
                start.as_ptr(),
                start.len(),
                Some(notify),
                context,
                &mut call,
            );
            assert_eq!(started, 0);
            bale_core_api_close(session);
            if stop {
                bale_core_api_stop(call);
            }
            done.recv_timeout(Duration::from_secs(10)).unwrap();
            let (mut json, mut len) = (std::ptr::null(), 0);
            let status = bale_core_api_result(call, &mut json, &mut len);
            let result = serde_json::from_slice(std::slice::from_raw_parts(json, len)).unwrap();
            bale_core_api_free(call);
            (status, result)
        }
    }

    #[test]
    fn a_page_is_handed_out_once() {
        let server = TestServer::start(|_| {
            Reply::ok(br#"{"items": [{"key": "k", "items": [{"title": "T"}]}]}"#.to_vec())
        });
        let widths = json!({ "poster": 1, "backdrop": 2, "logo": 3, "still": 4 });
        let start = json!({ "call": "landing.for_you",
            "arguments": { "widths": widths, "shown": null } });
        let start = start.to_string();
        let (sender, done) = mpsc::channel::<()>();
        // SAFETY: as in `call`; the page is asked once and freed once.
        unsafe {
            let open = opened_for(&server.base, false);
            let session = bale_core_api_open(open.as_ptr(), open.len());
            let mut call = std::ptr::null();
            let context = Box::into_raw(Box::new(sender)).cast();
            let (json, len) = (start.as_ptr(), start.len());
            let started = bale_core_api_start(session, json, len, Some(notify), context, &mut call);
            assert_eq!(started, 0);
            bale_core_api_close(session);
            done.recv_timeout(Duration::from_secs(10)).unwrap();
            let page = bale_core_api_page(call);
            assert!(bale_core_api_page(call).is_null());
            bale_core_api_free(call);
            // It outlives the call.
            let rows = page.as_ref().unwrap().call("rows", b"null").unwrap();
            assert!(String::from_utf8(rows).unwrap().contains(r#""id":"k""#));
            crate::abi_page::bale_core_page_free(page);
            assert!(bale_core_api_page(std::ptr::null()).is_null());
        }
    }

    #[test]
    fn wrong_arguments_are_named_without_their_values() {
        let server = TestServer::start(|_| Reply::ok(b"{}".to_vec()));
        for (name, arguments) in [
            ("landing.home", json!({ "widths": "secret" })),
            ("device.start", json!({ "name": ["secret"] })),
            ("device.poll", json!({ "code": { "secret": 1 } })),
            ("login.resume", json!({ "refresh_token": ["secret"] })),
            (
                "login.headers",
                json!({ "path": "/", "rejected": ["secret"] }),
            ),
            ("playback.speed_report", json!({ "body": ["secret"] })),
            ("playback.speed_test", json!({ "address": "secret" })),
        ] {
            let start = json!({ "call": name, "arguments": arguments });
            let message = format!("{name}: the arguments don't fit this call");
            assert_eq!(
                call(&server.base, start, false),
                (1, json!({ "error": "broken", "message": message }))
            );
        }
        assert!(server.requests().is_empty());
    }

    /// C# takes some refusals of a call for an answer. That the login is over is none of them.
    #[test]
    fn a_refused_renewal_is_no_refusal_of_the_call() {
        let server = TestServer::start(|_| Reply::status(401));
        let session = ApiSession::of_viewer(server.base.clone(), Vec::new());
        let start = || Start {
            call: "account.libraries".into(),
            acting: ActingAs::Current,
            sent_once: false,
            arguments: Value::Null,
        };
        let result = || run(&session, &start(), &Stop::default(), None).err();
        session.sign_in().unwrap().restore(crate::sign_in::Saved {
            refresh_token: "refresh".into(),
            access_token: Some("access".into()),
            expires_at: Some(i64::MAX),
            ..Default::default()
        });
        assert!(matches!(result(), Some(Failed::NotRenewed(why)) if why.status == 401));
        // Now nobody is signed in, and the server refuses the call itself.
        session.sign_in().unwrap().forget();
        assert!(matches!(
            result(),
            Some(Failed::LoginEnded | Failed::Refused(_))
        ));
    }

    #[test]
    fn a_call_gives_its_result_or_says_what_went_wrong() {
        let server = TestServer::start(|request| match request.path() {
            path if path.starts_with("/new/") => Reply::ok(b"{}".to_vec()),
            path if path.starts_with("/locked/") => Reply::status(401),
            _ => Reply::Full {
                status: 503,
                headers: vec![("Retry-After".into(), "60".into())],
                body: Vec::new(),
            },
        });
        let start = json!({ "call": "settings.artwork" });
        assert_eq!(
            call(&format!("{}/new", server.base), start.clone(), false),
            (
                0,
                json!({ "title_art": true, "episode_images": "unsupported" })
            )
        );
        assert_eq!(
            call(&format!("{}/locked", server.base), start.clone(), false),
            (
                1,
                json!({ "error": "refused", "status": 401, "login_rejected": true,
                    "type": null, "title": null, "detail": null })
            )
        );
        assert_eq!(
            call(&format!("{}/busy", server.base), start, true),
            (1, json!({ "error": "stopped" }))
        );
        assert_eq!(
            call(&server.base, json!({ "call": "nope" }), false),
            (
                1,
                json!({ "error": "broken", "message": "unknown call nope" })
            )
        );
    }
}
