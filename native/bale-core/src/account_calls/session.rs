//! The login itself: its renewal, its end, and whose it is.

use serde::{Deserialize, Serialize};
use serde_json::json;

use super::ask;
use crate::api::answer::{self, Document};
use crate::api::{Api, ApiError, Problem, Refusal, Rules};

/// A login as the server hands it out.
#[derive(Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tokens {
    pub access_token: Option<String>,
    pub refresh_token: Option<String>,
    pub expires_in: Option<i64>,
    /// None for a renewal, whose answer doesn't say.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user: Option<Account>,
}

impl Tokens {
    /// Of an answer to a sign-in, which says who that was.
    pub fn with_account(answer: &Document) -> Self {
        Tokens {
            user: answer.object("user").as_ref().map(Account::from),
            ..Tokens::from(answer)
        }
    }
}

impl From<&Document> for Tokens {
    fn from(answer: &Document) -> Self {
        Tokens {
            access_token: answer.get("access_token"),
            refresh_token: answer.get("refresh_token"),
            expires_in: answer.get("expires_in"),
            user: None,
        }
    }
}

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Account {
    pub id: Option<String>,
    pub username: Option<String>,
    #[serde(deserialize_with = "known_role")]
    pub role: Option<Role>,
}

/// One of [`ROLES`]. Its name keeps serde from borrowing it from what is read.
type Role = &'static str;

const ROLES: [Role; 2] = ["admin", "user"];

/// A role that Bale doesn't know is none.
fn known_role<'de, D: serde::Deserializer<'de>>(role: D) -> Result<Option<Role>, D::Error> {
    let role = Option::<String>::deserialize(role)?;
    let is_it = |known: &&&str| {
        role.as_deref()
            .is_some_and(|r| r.eq_ignore_ascii_case(known))
    };
    Ok(ROLES.iter().find(is_it).copied())
}

impl From<&Document> for Account {
    fn from(answer: &Document) -> Self {
        Account {
            id: answer.get("id"),
            username: answer.get("username"),
            role: answer.one_of("role", &ROLES),
        }
    }
}

#[derive(Deserialize)]
pub struct RefreshArguments {
    pub refresh_token: String,
}

/// The session is over (sign_in/renewal.rs) when this is refused with 400, 401 or 403, so only the server's own word may count as a refusal.
pub fn refresh(api: Api, arguments: &RefreshArguments) -> Result<Option<Tokens>, ApiError> {
    let body = json!({ "refresh_token": arguments.refresh_token }).to_string();
    let path = "/api/v2/auth/refresh";
    let answer = api.answer(&Rules::USUAL, "POST", path, &[], body.as_bytes())?;
    let problems = [400, 401, 403, 406, 408, 413, 415, 422, 500, 503];
    match answer::read(&answer, &problems) {
        Err(ApiError::Refused(refusal)) => {
            // The server has no 403 for a renewal. A proxy that blocks the request has.
            let blocked = refusal.status == 403 && refusal.problem == Problem::default();
            Err(ApiError::Refused(Refusal {
                unreadable: refusal.unreadable || blocked || !answer.same_server,
                ..refusal
            }))
        }
        read => Ok(read?.as_ref().map(Tokens::from)),
    }
}

pub fn logout(api: Api) -> Result<(), ApiError> {
    let answer = api.answer(&Rules::USUAL, "POST", "/api/v2/auth/logout", &[], b"")?;
    answer::accept(&answer, &[400, 401, 403, 406, 422, 429, 500, 503])
}

pub fn account(api: Api) -> Result<Option<Account>, ApiError> {
    let problems = [400, 401, 406, 422, 429, 500, 503];
    let path = "/api/v2/account/me";
    let answer = ask(api, &Rules::USUAL, "GET", path, b"", &problems)?;
    Ok(answer.as_ref().map(Account::from))
}
