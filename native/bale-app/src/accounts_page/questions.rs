//! What the page asks before an account or a server goes (ui-components.md B.4).

use bale_core::saved_servers::{SavedAccount, accounts_on};

use super::rows::REMOVE_SERVER;
use super::{AccountsPage, Change};
use crate::host::{Button, Request};
use crate::saved_accounts::{
    self, SIGN_IN_AGAIN, account_name, is_only_account, server, server_name,
};

const SIGN_OUT: &str = "Sign out";
const CANCEL: &str = "Cancel";

/// The open question. The accounts and servers in it are ids.
#[derive(Debug)]
pub enum Question {
    SignInAgain {
        account: String,
    },
    SignOut {
        account: String,
        /// What the question said.
        removes_server: bool,
    },
    RemoveServer {
        server: String,
    },
}

impl Question {
    pub fn name(&self) -> &'static str {
        match self {
            Self::SignInAgain { .. } => "sign-in-again",
            Self::SignOut { .. } => "sign-out",
            Self::RemoveServer { .. } => "remove-server",
        }
    }
}

impl AccountsPage {
    fn account(&self, id: &str) -> Option<&SavedAccount> {
        saved_accounts::account(&self.saved, id)
    }

    /// Sign in again or sign out, when its login is over; else only the second.
    pub(super) fn ask_about_account(&mut self, id: &str) {
        let Some(account) = self.account(id) else {
            return;
        };
        if !account.needs_sign_in {
            self.ask_to_sign_out(id);
            return;
        }
        self.ask(Request::Question {
            title: format!("Sign in again as {}?", account_name(account)),
            text: "Sign in again to use this account, or sign out to remove it from this Xbox."
                .to_owned(),
            scrolls: false,
            confirm: SIGN_OUT,
            alternative: Some(SIGN_IN_AGAIN),
            other: CANCEL,
            first: Button::Alternative,
        });
        self.question = Some(Question::SignInAgain {
            account: id.to_owned(),
        });
    }

    fn ask_to_sign_out(&mut self, id: &str) {
        let Some(account) = self.account(id) else {
            return;
        };
        let removes_server = is_only_account(&self.saved, account);
        let text = if removes_server {
            "This account and its settings will be removed from this Xbox, along with its server."
        } else {
            "This account and its settings will be removed from this Xbox."
        };
        self.ask(Request::Question {
            title: format!("Sign out of {}?", account_name(account)),
            text: text.to_owned(),
            scrolls: false,
            confirm: SIGN_OUT,
            alternative: None,
            other: CANCEL,
            first: Button::Other,
        });
        self.question = Some(Question::SignOut {
            account: id.to_owned(),
            removes_server,
        });
    }

    pub(super) fn ask_to_remove_server(&mut self, id: &str) {
        let Some(server) = server(&self.saved, id) else {
            return;
        };
        let mut text = "This server will be removed from this Xbox.".to_owned();
        let accounts = accounts_on(&self.saved, id);
        if !accounts.is_empty() {
            let names: Vec<String> = accounts.iter().map(account_name).collect();
            text.push_str("\n\nAccounts that will be signed out:\n");
            text.push_str(&names.join("\n"));
        }
        self.ask(Request::Question {
            title: format!("Remove {}?", server_name(server)),
            text,
            scrolls: true,
            confirm: REMOVE_SERVER,
            alternative: None,
            other: CANCEL,
            first: Button::Other,
        });
        self.question = Some(Question::RemoveServer {
            server: id.to_owned(),
        });
    }

    pub(super) fn on_confirmed(&mut self) {
        match self.question.take() {
            Some(Question::SignInAgain { account }) => self.ask_to_sign_out(&account),
            Some(Question::SignOut {
                account,
                removes_server,
            }) => self.sign_out(account, removes_server),
            Some(Question::RemoveServer { server }) => {
                self.change(Change::RemoveServer, Request::RemoveServer { server });
            }
            None => {}
        }
    }

    pub(super) fn on_alternative(&mut self) {
        if let Some(Question::SignInAgain { account }) = self.question.take() {
            self.change(Change::Switch, Request::SignInAgain { account });
        }
    }

    /// The accounts may have changed behind the question: then it is asked again, or there is nothing left to do.
    fn sign_out(&mut self, id: String, removes_server: bool) {
        let Some(account) = self.account(&id) else {
            return;
        };
        if is_only_account(&self.saved, account) != removes_server {
            self.ask_to_sign_out(&id);
            return;
        }
        let request = Request::SignOutAccount {
            account: id,
            removes_server,
        };
        self.change(Change::SignOut, request);
    }
}
