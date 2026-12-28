//! The servers and accounts on this Xbox, as the pages about them say it: Settings › Accounts and Change account.

use bale_core::app_session::saved_list::{active, open_account};
use bale_core::saved_servers::{self, SavedAccount, SavedServer, SavedServerState, accounts_on};

pub const SIGN_OUT: &str = "Sign out";
pub const SIGN_IN_AGAIN: &str = "Sign in again";
pub const ADD_SERVER: &str = "Add a server";
pub const CANT_CHANGE: &str = "Couldn't change to that account. Try again.";

pub fn server_name(server: &SavedServer) -> String {
    let fetched = server.fetched_name.as_deref();
    saved_servers::server_display_name(&server.url, fetched, server.user_override_name.as_deref())
}

pub fn account_name(account: &SavedAccount) -> String {
    saved_servers::account_display_name(account.username.as_deref())
}

pub fn account<'a>(saved: &'a SavedServerState, id: &str) -> Option<&'a SavedAccount> {
    saved.accounts.iter().find(|account| account.id == id)
}

pub fn server<'a>(saved: &'a SavedServerState, id: &str) -> Option<&'a SavedServer> {
    saved.entries.iter().find(|server| server.id == id)
}

/// Its server has no other: it goes with the account.
pub fn is_only_account(saved: &SavedServerState, account: &SavedAccount) -> bool {
    let of_server = |other: &&SavedAccount| other.server_id == account.server_id;
    saved.accounts.iter().filter(of_server).count() == 1
}

/// Whether signing out of the open account takes its server too, as Apple TV does it. A server without accounts goes as well.
pub fn signing_out_removes_server(saved: &SavedServerState) -> bool {
    match open_account(saved) {
        Some(account) => is_only_account(saved, account),
        None => active(saved).is_some_and(|server| accounts_on(saved, &server.id).is_empty()),
    }
}

/// The question before it (ui-components.md B.4).
pub fn sign_out_title(account: &SavedAccount) -> String {
    format!("Sign out of {}?", account_name(account))
}

pub fn sign_out_text(removes_server: bool) -> &'static str {
    if removes_server {
        "This account and its settings will be removed from this Xbox, along with its server."
    } else {
        "This account and its settings will be removed from this Xbox."
    }
}
