//! A login on a server of the test's own.

use std::sync::atomic::Ordering;

use super::*;
use crate::api_session::ApiSession;
use crate::test_http::{Reply, Request, TestServer};

mod ended;
mod headers;
mod in_a_file;
mod renewal;
mod requests;
mod switched;

/// The time of these tests, in Unix milliseconds.
const NOW: i64 = 1_800_000_000_000;
const HOUR: i64 = 3_600_000;

/// What the server gives for a renewal.
pub(crate) type Answered = Result<Option<Tokens>, ApiError>;

/// A renewal that worked: `access_token`, the refresh token "next", and an hour.
pub(crate) fn tokens(access_token: &str) -> Answered {
    Ok(Some(Tokens {
        access_token: Some(access_token.into()),
        refresh_token: Some("next".into()),
        expires_in: Some(3600),
        user: None,
    }))
}

/// A viewer with the token "old" and the profile "profile" on this server. `renew` gets the refresh token, which is
/// "refresh" at first.
pub(crate) fn signed_in(
    server: &str,
    renew: impl Fn(&str) -> Answered + Send + Sync + 'static,
) -> ApiSession {
    let memory = Arc::<Memory>::default();
    let device = vec![("X-Silo-Device-Id".into(), "device".into())];
    let sign_in = SignIn::with_renewal(device, memory.clone(), Box::new(renew));
    sign_in.set_time.store(NOW, Ordering::Relaxed);
    sign_in.restore(saved());
    let server = server.trim_end_matches('/').to_owned();
    ApiSession::with_sign_in(server, sign_in, memory)
}

fn saved() -> Saved {
    Saved {
        refresh_token: "refresh".into(),
        access_token: Some("old".into()),
        expires_at: Some(NOW + HOUR),
        profile: Some("profile".into()),
        proof: None,
        kept_as: Some("key".into()),
    }
}

/// Only the login, without a server.
fn login(renew: impl Fn(&str) -> Answered + Send + Sync + 'static) -> Arc<SignIn> {
    signed_in("http://nowhere", renew)
        .sign_in()
        .unwrap()
        .clone()
}

fn is_never_asked(_: &str) -> Answered {
    panic!("nothing is renewed here")
}

fn refused(status: u16) -> Answered {
    Err(ApiError::Refused(crate::api::Refusal {
        status,
        login_rejected: status == 401,
        unreadable: false,
        problem: Default::default(),
        errors: Vec::new(),
    }))
}

/// The headers of a request that goes to anybody.
fn sent(sign_in: &Arc<SignIn>, rejected: Option<&str>) -> Result<Headers, NoLogin> {
    sign_in.headers(&ActingAs::Current, &Stop::default(), rejected)
}

fn bearer(headers: Result<Headers, NoLogin>) -> Option<String> {
    token(&headers.unwrap()).map(str::to_owned)
}

/// Access and refresh token.
fn held(sign_in: &SignIn) -> (Option<String>, Option<String>) {
    let state = sign_in.state();
    (state.access_token.clone(), state.refresh_token.clone())
}

fn both(access: &str, refresh: &str) -> (Option<String>, Option<String>) {
    (Some(access.into()), Some(refresh.into()))
}

/// Notes what it hears. `during` runs while it hears it.
struct Listener<F> {
    heard: Mutex<Vec<String>>,
    during: F,
}

impl<F: Fn() + Send + Sync + 'static> Listener<F> {
    fn of(sign_in: &SignIn, during: F) -> Arc<Self> {
        let listener = Arc::new(Listener {
            heard: Mutex::default(),
            during,
        });
        sign_in.belongs_to(listener.clone());
        listener
    }

    fn heard(&self) -> Vec<String> {
        self.heard.lock().unwrap().clone()
    }
}

impl<F: Fn() + Send + Sync> Owner for Listener<F> {
    fn renewed(&self, renewed: &Renewed) {
        let kept_as = renewed.kept_as.as_deref().unwrap_or("nobody");
        let note = format!(
            "{} of {kept_as} became {}, {}",
            renewed.sent, renewed.refresh_token, renewed.access_token
        );
        (self.during)();
        self.heard.lock().unwrap().push(note);
    }

    fn ended(&self) {
        (self.during)();
        self.heard.lock().unwrap().push("ended".into());
    }
}
