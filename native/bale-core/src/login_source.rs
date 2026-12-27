//! The login of the calls that Rust pages make themselves (native/bale-app). C# still holds it (step 5 of
//! docs/rust-app-plan.md), so a call asks for the headers of the moment from its worker thread and waits for the answer.
//! After the server refused the login it asks once more, naming the one refused, and runs again: the rule of C#'s
//! `BaleCoreApi.CallUntilAnsweredAsync`.

use std::ffi::c_void;
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::Duration;

use serde::Deserialize;

use crate::abi::bytes;
use crate::abi_api::ApiSession;
use crate::api::{Api, ApiError, Problem, Refusal, Stop};
use crate::http_request::Failure;

/// The login, the profile and the client's names. Credentials: never log them.
pub type Headers = Vec<(String, String)>;

/// Asks C# for the headers. `rejected`: the token the server has just refused, null when there is none. C# answers each
/// question once with [`bale_core_api_login`], from any thread.
pub type Ask = extern "C" fn(
    context: *mut c_void,
    question: *const Question,
    rejected: *const u8,
    rejected_len: usize,
);

/// Who answers a session's questions.
#[derive(Clone, Copy)]
pub struct LoginSource {
    ask: Ask,
    context: usize,
}

/// One question to C#, until its answer is taken.
#[derive(Default)]
pub struct Question {
    answer: Mutex<Option<Answer>>,
    answered: Condvar,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Answer {
    Headers(Headers),
    Failed(NoLogin),
}

/// Why C# has no headers.
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum NoLogin {
    /// The renewal got no answer.
    Network,
    /// The client is gone, or its login.
    Other,
    /// The server refused to renew the login. Only a player's questions get this answer.
    Refused(RefusedRenewal),
    /// Another viewer watches now. Only a player's questions get this answer.
    Stopped,
}

/// What a refused login does to a request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Renewal {
    /// It is sent once more with a renewed login.
    Once,
    /// It is the answer: only whoever asked may ask again.
    Never,
}

/// How often a waiting call looks whether it was stopped.
const STOP_CHECK: Duration = Duration::from_millis(50);

impl LoginSource {
    /// `context` must stay valid for `ask` as long as the program runs.
    pub fn new(ask: Ask, context: *mut c_void) -> Self {
        LoginSource {
            ask,
            context: context as usize,
        }
    }

    fn question(&self, rejected: Option<&str>) -> Arc<Question> {
        let question = Arc::new(Question::default());
        let (token, length) = rejected.map_or((std::ptr::null(), 0), |r| (r.as_ptr(), r.len()));
        // C# gives this reference back with its answer.
        let asked = Arc::into_raw(Arc::clone(&question));
        (self.ask)(self.context as *mut c_void, asked, token, length);
        question
    }

    /// The headers when C# has them at once; None: the login has to be renewed first, or there is none.
    fn headers_at_hand(&self) -> Option<Headers> {
        let question = self.question(None);
        let mut answer = question
            .answer
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        match answer.take()? {
            Answer::Headers(headers) => Some(headers),
            Answer::Failed(_) => None,
        }
    }

    fn headers(&self, stop: &Stop, rejected: Option<&str>) -> Result<Headers, ApiError> {
        let question = self.question(rejected);
        let mut answer = question
            .answer
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        loop {
            match answer.take() {
                Some(Answer::Headers(headers)) => return Ok(headers),
                Some(Answer::Failed(NoLogin::Network)) => {
                    return Err(ApiError::NoAnswer(Failure::Other));
                }
                Some(Answer::Failed(NoLogin::Other)) => return Err(ApiError::Unreadable),
                Some(Answer::Failed(NoLogin::Refused(refused))) => return Err(refused.into()),
                Some(Answer::Failed(NoLogin::Stopped)) => return Err(ApiError::Stopped),
                None if stop.is_stopped() => return Err(ApiError::Stopped),
                None => {
                    answer = question
                        .answered
                        .wait_timeout(answer, STOP_CHECK)
                        .unwrap_or_else(PoisonError::into_inner)
                        .0;
                }
            }
        }
    }

    /// Asks the server at this address with the login of the moment.
    pub fn ask<T>(
        &self,
        server: &str,
        stop: &Stop,
        renewal: Renewal,
        call: impl Fn(Api) -> Result<T, ApiError>,
    ) -> Result<T, ApiError> {
        let run = |headers: &Headers| {
            call(Api {
                server,
                headers,
                stop,
            })
        };
        let headers = self.headers(stop, None)?;
        match (run(&headers), token(&headers)) {
            (Err(refused), Some(rejected))
                if renewal == Renewal::Once && refused.is_login_rejected() =>
            {
                let renewed = self.headers(stop, Some(rejected))?;
                // Signed out while the login was being renewed: the refusal is the answer.
                if token(&renewed).is_none() {
                    return Err(refused);
                }
                run(&renewed)
            }
            (result, _) => result,
        }
    }
}

/// The server's words about it. A session that is over has none but its status.
#[derive(Deserialize)]
struct RefusedRenewal {
    status: u16,
    #[serde(rename = "type")]
    kind: Option<String>,
    title: Option<String>,
    detail: Option<String>,
}

impl From<RefusedRenewal> for ApiError {
    /// Renewing once more would be of no use, so the login doesn't count as rejected.
    fn from(refused: RefusedRenewal) -> Self {
        ApiError::Refused(Refusal {
            status: refused.status,
            login_rejected: false,
            unreadable: false,
            problem: Problem {
                kind: refused.kind,
                title: refused.title,
                detail: refused.detail,
                reason: None,
            },
            errors: Vec::new(),
        })
    }
}

/// The bearer token among the headers.
fn token(headers: &Headers) -> Option<&str> {
    let (_, value) = headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("authorization"))?;
    let (scheme, token) = value.split_at_checked(7)?;
    scheme.eq_ignore_ascii_case("bearer ").then_some(token)
}

impl ApiSession {
    /// Looks up what the session remembers for the profile of the moment, on the caller's own thread: `find` asks the
    /// server nothing and doesn't wait.
    pub fn at_hand<T>(&self, find: impl FnOnce(Api) -> Option<T>) -> Option<T> {
        let source = *self.login.lock().unwrap_or_else(PoisonError::into_inner);
        find(Api {
            server: &self.server,
            headers: &source?.headers_at_hand()?,
            stop: &Stop::default(),
        })
    }

    /// Runs `call` with the login of the moment, and once more with a renewed one when the server refused it.
    pub fn with_login<T>(
        &self,
        stop: &Stop,
        call: impl Fn(Api) -> Result<T, ApiError>,
    ) -> Result<T, ApiError> {
        if self.is_of_nobody {
            return call(Api {
                server: &self.server,
                headers: &Headers::new(),
                stop,
            });
        }
        let source = *self.login.lock().unwrap_or_else(PoisonError::into_inner);
        // Without C# there is nobody signed in.
        let Some(source) = source else {
            return Err(ApiError::Unreadable);
        };
        source.ask(&self.server, stop, Renewal::Once, call)
    }
}

/// Says who answers this session's questions for the login. 0 on success.
///
/// # Safety
///
/// `session` must be open. `ask` and `context` must stay valid as long as the program runs: a call under way outlives the
/// session.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_api_set_login(
    session: *const ApiSession,
    ask: Option<Ask>,
    context: *mut c_void,
) -> i32 {
    // SAFETY: a non-null session is open by the ABI contract.
    let (Some(session), Some(ask)) = (unsafe { session.as_ref() }, ask) else {
        return -1;
    };
    let source = LoginSource::new(ask, context);
    *session.login.lock().unwrap_or_else(PoisonError::into_inner) = Some(source);
    0
}

/// The answer to a question, as JSON: the headers as an array of name and value pairs, or `"network"` or `"other"` for
/// why there are none. It takes the question back, so it is called once for each.
///
/// # Safety
///
/// `question` must come from an [`Ask`] and not have been answered; `json` must point to `json_len` readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_api_login(
    question: *const Question,
    json: *const u8,
    json_len: usize,
) {
    if question.is_null() {
        return;
    }
    // SAFETY: `headers` handed this reference to C#.
    let question = unsafe { Arc::from_raw(question) };
    // SAFETY: the caller guarantees the range is readable.
    let json = unsafe { bytes(json, json_len) }.unwrap_or_default();
    // What is wrong with it isn't reported: it holds the login.
    let answer = serde_json::from_slice(json).unwrap_or(Answer::Failed(NoLogin::Other));
    *question
        .answer
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = Some(answer);
    question.answered.notify_all();
}

#[cfg(test)]
mod tests;
