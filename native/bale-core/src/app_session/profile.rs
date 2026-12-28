//! The profile that is open: chosen, changed, deleted, or closed for Who's watching with one way back
//! (sign_in/switched.rs).

use std::sync::Arc;

use super::client::{Client, Shown};
use super::saved_list::open_account;
use super::{AppSession, SessionError};
use crate::api::{ApiError, Stop};
use crate::api_session::ApiSession;
use crate::app_storage::device;
use crate::sign_in::Viewer;

/// The profile that a switch has closed.
pub(super) struct Closed {
    since: Viewer,
    shown: Shown,
    /// Ends the question whether it may be opened again.
    stop: Arc<Stop>,
}

/// The question to the server whether the closed profile may be opened again. It waits for the server.
pub struct ClosedCheck {
    session: Arc<ApiSession>,
    since: Viewer,
    stop: Arc<Stop>,
}

impl Client {
    pub(super) fn forget_closed_profile(&mut self) {
        if let Some(closed) = self.closed.take() {
            closed.stop.stop();
        }
    }
}

impl ClosedCheck {
    /// False also when the page has given up on it. An error: the server didn't say.
    pub fn ask(&self) -> Result<bool, ApiError> {
        match self.session.may_reopen(self.since, &self.stop) {
            Err(_) if self.stop.is_stopped() => Ok(false),
            answer => Ok(answer? && !self.stop.is_stopped()),
        }
    }
}

impl AppSession {
    /// How the profile that acts is shown.
    pub fn shown(&self) -> Shown {
        self.with_client(|c| c.shown.clone()).unwrap_or_default()
    }

    fn show(&self, shown: Shown) {
        self.with_client(|client| client.shown = shown);
    }

    /// The profile that opens without a question, also without the network: the last one, when the viewer chose that. None:
    /// Who's watching asks.
    pub fn automatic_profile(&self) -> Result<Option<String>, SessionError> {
        let last = open_account(&self.list.state()).and_then(|open| open.profile_id.clone());
        let last = last.filter(|profile| !profile.trim().is_empty());
        let opens_last = device::opens_last_profile(self.stores)?;
        Ok(last.filter(|_| opens_last))
    }

    /// Acts as this profile, or as none. How it is shown stays as it was.
    pub fn use_profile(&self, profile: Option<String>) -> Result<(), SessionError> {
        let sign_in = self.sign_in().ok_or(SessionError::NotOpen)?;
        sign_in.use_profile(profile, None);
        Ok(())
    }

    /// The viewer chose this profile. `proof`: of its PIN.
    pub fn open_profile(
        &self,
        profile: &str,
        proof: Option<String>,
        shown: Shown,
    ) -> Result<(), SessionError> {
        let sign_in = self.sign_in().ok_or(SessionError::NotOpen)?;
        sign_in.use_profile(Some(profile.to_owned()), proof);
        self.show(shown);
        self.persist()
    }

    /// Closes the profile, and keeps it for [`Self::reopen_profile`]. Answers which it was; None: there was none.
    pub fn close_profile(&self) -> Result<Option<String>, SessionError> {
        let closed = self.with_client(|client| {
            let (since, profile) = client.sign_in.close_profile().unzip();
            client.forget_closed_profile();
            client.closed = since.map(|since| Closed {
                since,
                shown: client.shown.clone(),
                stop: Arc::default(),
            });
            profile
        });
        self.clear_profile()?;
        self.show(Shown::default());
        Ok(closed.flatten())
    }

    /// What there is to ask before [`Self::reopen_profile`]. None: no profile is closed.
    pub fn check_closed_profile(&self) -> Option<ClosedCheck> {
        self.with_client(|client| {
            let closed = client.closed.as_ref()?;
            Some(ClosedCheck {
                session: client.session.clone(),
                since: closed.since,
                stop: closed.stop.clone(),
            })
        })?
    }

    /// The server didn't let the closed profile open again, or didn't say.
    pub fn refuse_closed_profile(&self, check: &ClosedCheck) {
        self.with_client(|client| {
            let is_it = |closed: &Closed| Arc::ptr_eq(&closed.stop, &check.stop);
            if client.closed.as_ref().is_some_and(is_it) {
                client.closed = None;
            }
        });
    }

    /// Nothing leads back to the closed profile.
    pub fn forget_closed_profile(&self) {
        self.with_client(Client::forget_closed_profile);
    }

    /// The closed profile acts again. False: the account or the choice is another one by now.
    pub fn reopen_profile(&self) -> Result<bool, SessionError> {
        let is_open = self.with_client(|client| {
            let Some(closed) = &client.closed else {
                return false;
            };
            if !client.sign_in.reopen(closed.since) {
                return false;
            }
            client.shown = closed.shown.clone();
            client.closed = None;
            true
        });
        if is_open != Some(true) {
            return Ok(false);
        }
        self.persist()?;
        Ok(true)
    }

    /// The profile that is open was deleted: nobody acts any more.
    pub fn leave_profile(&self) -> Result<(), SessionError> {
        if let Some(sign_in) = self.sign_in() {
            sign_in.use_profile(None, None);
        }
        self.clear_profile()?;
        self.show(Shown::default());
        Ok(())
    }

    /// What the viewer changed of this profile, when it is the one that is open.
    pub fn keep_saved_profile(&self, profile: &str, shown: Shown) -> Result<(), SessionError> {
        if !self.acts_as(profile) {
            return Ok(());
        }
        self.show(shown);
        self.persist()
    }

    /// The viewer deleted this profile, perhaps the one that is open.
    pub fn forget_deleted_profile(&self, profile: &str) -> Result<(), SessionError> {
        if self.acts_as(profile) {
            self.use_profile(None)?;
            self.show(Shown::default());
        }
        self.forget_profile(Some(profile))?;
        self.persist()
    }

    fn acts_as(&self, profile: &str) -> bool {
        let acting = self.sign_in().and_then(|sign_in| sign_in.known().profile);
        acting.as_deref() == Some(profile)
    }
}
