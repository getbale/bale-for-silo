//! A request that is sent with the login of the moment, and once more with a renewed one when the server refused it.

use std::sync::Arc;

use super::{ActingAs, NoLogin, SignIn, token};
use crate::api::{Api, ApiError, Problem, Refusal, Stop};
use crate::http_request::Failure;

/// What a refused login does to a request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Renewal {
    /// It is sent once more with a renewed login.
    Once,
    /// It is the answer: only whoever asked may ask again.
    Never,
}

/// How a request is sent, whatever it asks.
#[derive(Clone, Copy)]
pub struct Asking<'a> {
    /// The server's address without a slash at its end.
    pub server: &'a str,
    pub acting: &'a ActingAs,
    pub stop: &'a Stop,
    pub renewal: Renewal,
}

/// Why a request has no result.
pub enum Unanswered<E> {
    NoLogin(NoLogin),
    Failed(E),
}

/// An error that can say that the server refused the login.
pub trait MayRefuseLogin {
    fn is_login_rejected(&self) -> bool;
}

impl MayRefuseLogin for ApiError {
    fn is_login_rejected(&self) -> bool {
        self.is_login_rejected()
    }
}

impl SignIn {
    pub fn ask<T, E: MayRefuseLogin>(
        self: &Arc<Self>,
        asking: Asking,
        call: impl Fn(Api) -> Result<T, E>,
    ) -> Result<T, Unanswered<E>> {
        let Asking {
            server,
            acting,
            stop,
            renewal,
        } = asking;
        let headers_for = |rejected| {
            let headers = self.headers(acting, stop, rejected);
            headers.map_err(Unanswered::NoLogin)
        };
        let run = |headers: &[(String, String)]| {
            call(Api {
                server,
                headers,
                stop,
            })
        };
        let headers = headers_for(None)?;
        let refused = match run(&headers) {
            Err(refused) if refused.is_login_rejected() => refused,
            result => return result.map_err(Unanswered::Failed),
        };
        let rejected = token(&headers).filter(|_| renewal == Renewal::Once);
        let Some(rejected) = rejected else {
            return Err(Unanswered::Failed(refused));
        };
        let renewed = headers_for(Some(rejected))?;
        // Signed out while the login was being renewed: the refusal is the answer.
        if token(&renewed).is_none() {
            return Err(Unanswered::Failed(refused));
        }
        run(&renewed).map_err(Unanswered::Failed)
    }
}

impl Unanswered<ApiError> {
    pub fn for_page(self) -> ApiError {
        match self {
            Unanswered::Failed(error) => error,
            Unanswered::NoLogin(why) => why.for_page(),
        }
    }

    pub fn for_player(self) -> ApiError {
        match self {
            Unanswered::Failed(error) => error,
            Unanswered::NoLogin(why) => why.for_player(),
        }
    }
}

/// What a request comes to when there is no login for it.
impl NoLogin {
    /// For a page: it only tells a server that gives no answer from everything else. When the session is over, the sign-in
    /// page has replaced it already.
    pub fn for_page(self) -> ApiError {
        match self {
            NoLogin::Stopped => ApiError::Stopped,
            NoLogin::Failed(ApiError::NoAnswer(_)) => ApiError::NoAnswer(Failure::Other),
            _ => ApiError::Unreadable,
        }
    }

    /// For the player, which acts on what the server said to the renewal. The login doesn't count as refused: to renew it once
    /// more would be of no use.
    pub fn for_player(self) -> ApiError {
        match self {
            NoLogin::OtherViewer => ApiError::Stopped,
            NoLogin::Over => ApiError::Refused(Refusal {
                status: 401,
                login_rejected: false,
                unreadable: false,
                problem: Problem::default(),
                errors: Vec::new(),
            }),
            NoLogin::Failed(ApiError::Refused(refusal)) if !refusal.unreadable => {
                ApiError::Refused(Refusal {
                    login_rejected: false,
                    problem: Problem {
                        reason: None,
                        ..refusal.problem
                    },
                    errors: Vec::new(),
                    ..refusal
                })
            }
            other => other.for_page(),
        }
    }
}
