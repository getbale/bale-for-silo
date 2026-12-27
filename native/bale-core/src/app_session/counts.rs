//! How many profiles each saved account has. Change account shows the last known number at once, and reads all of them again
//! when it opens, each with the account's own login.
//!
//! Reading never signs anybody out or asks for anything: a server that can't be reached, or that refuses the login, leaves
//! the last number.

use std::sync::Arc;

use super::AppSession;
use super::saved_list::open_account;
use crate::account_calls::profiles;
use crate::api::Stop;
use crate::api_session::ApiSession;
use crate::app_session::moment;
use crate::saved_servers::{SavedAccount, SavedServer};
use crate::sign_in::{Owner, Renewed, Saved};

/// Keeps the login that a server renews while it is asked for an account's profiles.
struct Asked(Arc<AppSession>);

impl Owner for Asked {
    fn renewed(&self, renewed: &Renewed) {
        let Some(key) = renewed.kept_as.as_deref() else {
            return;
        };
        // The open account's own client keeps its login.
        let state = self.0.list.state();
        if open_account(&state).is_none_or(|open| open.credential_key != key) {
            self.0.keep_for_its_account(key, renewed);
        }
    }

    /// Only this question failed.
    fn ended(&self) {}
}

impl AppSession {
    /// Reads the numbers of all accounts at once and waits for them: not for the UI thread. Answers how many changed.
    pub fn read_profile_counts(self: &Arc<Self>, stop: &Stop) -> usize {
        let state = self.list.state();
        let of_account = |account: &SavedAccount| {
            let server = state.entries.iter().find(|s| s.id == account.server_id)?;
            let count = self.count_profiles(server, account, stop)?;
            // A number that isn't saved is only an old one on the next start.
            let is_news = !stop.is_stopped()
                && (self.list)
                    .record_profile_count(&account.id, count)
                    .unwrap_or(false);
            is_news.then_some(())
        };
        std::thread::scope(|threads| {
            let accounts = state.accounts.iter().filter(|a| !a.needs_sign_in);
            let asked: Vec<_> = accounts
                .map(|account| threads.spawn(move || of_account(account)))
                .collect();
            let answers = asked.into_iter().map(|thread| thread.join().ok().flatten());
            answers.flatten().count()
        })
    }

    /// None: nobody could be asked, or there was no answer.
    fn count_profiles(
        self: &Arc<Self>,
        server: &SavedServer,
        account: &SavedAccount,
        stop: &Stop,
    ) -> Option<i32> {
        // A saved login never reaches a server that the viewer didn't agree to use without encryption.
        if self.list.requires_http_approval(&server.url) {
            return None;
        }
        let key = &account.credential_key;
        let session = ApiSession::of_viewer(server.url.clone(), self.device.clone());
        let sign_in = session.sign_in()?;
        let ends = account.access_token_expires_at.as_deref();
        sign_in.restore(Saved {
            refresh_token: self.logins.refresh_token(key).filter(|t| !t.is_empty())?,
            access_token: self.logins.access_token(key),
            expires_at: ends.and_then(moment::milliseconds),
            kept_as: Some(key.clone()),
            ..Saved::default()
        });
        sign_in.belongs_to(Arc::new(Asked(self.clone())));
        let answer = session.with_login(stop, profiles::list).ok()?;
        i32::try_from(answer.profiles.len()).ok()
    }
}
