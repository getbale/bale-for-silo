//! The way of a new login from the sign-in page to the session. The page's requests go through the host, which must not see
//! a login: it gets a ticket.

use std::sync::{Mutex, PoisonError};

use crate::account_calls::session::Tokens;

/// What a sign-in came to. No `Debug`: it is made of credentials.
#[derive(PartialEq)]
pub struct Login {
    pub address: String,
    pub tokens: Tokens,
    /// The profile of whoever approved the code.
    pub profile: Option<String>,
    /// That its PIN was given.
    pub proof: Option<String>,
}

struct Waiting {
    last: u64,
    login: Option<Login>,
}

static WAITING: Mutex<Waiting> = Mutex::new(Waiting {
    last: 0,
    login: None,
});

/// Leaves the login for whoever has the ticket. Only the newest one waits: somebody who signs in again means that one.
pub fn give(login: Login) -> u64 {
    let mut waiting = WAITING.lock().unwrap_or_else(PoisonError::into_inner);
    waiting.last += 1;
    waiting.login = Some(login);
    waiting.last
}

/// None: a newer login came, or somebody took it already.
pub fn take(ticket: u64) -> Option<Login> {
    let mut waiting = WAITING.lock().unwrap_or_else(PoisonError::into_inner);
    let is_newest = waiting.last == ticket;
    waiting.login.take_if(|_| is_newest)
}
