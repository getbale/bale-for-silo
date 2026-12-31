//! The password's form. The password is in its field and in the one call that sends it, nowhere else.

use bale_core::account_calls::session::Tokens;
use bale_core::account_calls::sign_in::{PasswordArguments, SignInOptions};
use bale_core::api::ApiError;
use bale_core::dotnet::is_blank;

use super::calls::{Answer, Task};
use super::focus::{At, PASSWORD};
use super::texts::{
    LOGIN_FAILED, PasswordFailure, USERNAME_MISSING, WRONG_PASSWORD, missing, password_failure,
};
use super::{Screen, SignInPage, Step, calls};

#[derive(Default)]
pub(super) struct PasswordForm {
    pub error: Option<String>,
    pub is_revealed: bool,
    /// A password on its way to the server.
    pub flight: Option<u64>,
    /// The error says already what to do with an account of a provider.
    pub hides_provider: bool,
}

/// The login that a password got, or what the form says instead.
pub(super) fn login_of(
    answer: Result<Answer, ApiError>,
    options: &SignInOptions,
) -> Result<Tokens, PasswordFailure> {
    match answer {
        Ok(Answer::Password(Some(tokens)))
            if !is_blank(tokens.access_token.as_deref())
                && !is_blank(tokens.refresh_token.as_deref()) =>
        {
            Ok(*tokens)
        }
        Ok(_) => Err(PasswordFailure {
            text: LOGIN_FAILED.to_owned(),
            turned_off: false,
        }),
        Err(error) => Err(password_failure(&error, options)),
    }
}

impl SignInPage {
    pub(super) fn is_sending(&self) -> bool {
        self.password.flight.is_some()
    }

    fn takes_passwords(&self) -> bool {
        let login = self.login.as_ref();
        login.is_some_and(|login| login.options.password_available)
    }

    pub(super) fn can_send_password(&self) -> bool {
        let password = self.fields.text(PASSWORD);
        self.takes_passwords()
            && !self.is_sending()
            && missing(&self.texts.username, password).is_none()
    }

    // ---- The form

    pub(super) fn choose_password(&mut self) {
        if self.takes_passwords() && !self.is_sending() {
            self.open_password();
        }
    }

    pub(super) fn open_password(&mut self) {
        self.fields.close_keyboard(&mut self.steps);
        if let Some(login) = &mut self.login {
            login.notice = None;
        }
        self.screen = Screen::Password;
        self.fill_in_username();
        self.page_changed();
        self.focus_at(At::Username);
    }

    /// Who signs in again is known.
    pub(super) fn fill_in_username(&mut self) {
        if !self.texts.username.is_empty() || self.is_sample() {
            return;
        }
        let open = self.saved.active_account_id.as_ref();
        let mut accounts = self.saved.accounts.iter();
        let open = accounts.find(|account| open == Some(&account.id));
        if let Some(username) = open.and_then(|account| account.username.clone()) {
            self.texts.username = username;
        }
    }

    pub(super) fn toggle_reveal(&mut self) {
        if !self.is_sending() {
            self.password.is_revealed = !self.password.is_revealed;
            self.show();
        }
    }

    pub(super) fn clear_password(&mut self) {
        self.password.is_revealed = false;
        self.password.error = None;
        self.fields.put(PASSWORD, "", &mut self.steps);
    }

    /// Back to the code, which never stopped waiting.
    pub(super) fn leave_password(&mut self) {
        self.steps.push(Step::End(calls::PASSWORD));
        self.password.flight = None;
        self.clear_password();
        self.show_code_page();
        self.hand_over_approval();
    }

    // ---- Sending it

    pub(super) fn send_password(&mut self) {
        if self.is_sending() || !self.takes_passwords() || self.awaits_host {
            return;
        }
        self.fields.close_keyboard(&mut self.steps);
        let password = self.fields.text(PASSWORD);
        if let Some(missing) = missing(&self.texts.username, password) {
            self.password_failed(missing.to_owned());
            return;
        }
        #[cfg(any(test, feature = "debug-probes"))]
        if self.is_sample() {
            self.password_failed(WRONG_PASSWORD.to_owned());
            return;
        }
        let Some(login) = &self.login else {
            return;
        };
        // A pasted email can bring a space or a line break with it. A password's own blanks count.
        let typed = PasswordArguments {
            username: self.texts.username.trim().to_owned(),
            password: password.to_owned(),
        };
        let address = login.address.clone();
        let ticket = self.tickets.issue();
        self.password.flight = Some(ticket);
        // The fields take nothing meanwhile.
        self.focus_at(At::SignIn);
        self.call(Task::Password(typed), &address, ticket);
    }

    pub(super) fn password_answered(&mut self, ticket: u64, answer: Result<Answer, ApiError>) {
        if self.password.flight != Some(ticket) {
            return;
        }
        self.password.flight = None;
        let Some(login) = &mut self.login else {
            return;
        };
        match login_of(answer, &login.options) {
            Ok(tokens) => {
                self.show();
                self.hand_over_tokens(tokens);
                return;
            }
            Err(failure) if failure.turned_off => {
                login.options.password_available = false;
                self.passwords_turned_off(failure.text);
            }
            Err(failure) => self.password_failed(failure.text),
        }
        self.hand_over_approval();
    }

    fn passwords_turned_off(&mut self, text: String) {
        if self.is_password_only() {
            // There is no other way in. What is left is another server.
            self.password_failed(text);
            self.focus_at(At::ChangeServer);
            return;
        }
        self.clear_password();
        if let Some(login) = &mut self.login {
            login.notice = Some(text);
        }
        self.show_code_page();
    }

    pub(super) fn password_failed(&mut self, text: String) {
        if text.starts_with(WRONG_PASSWORD) {
            self.password.hides_provider = true;
        }
        let at = if text == USERNAME_MISSING {
            At::Username
        } else {
            At::Password
        };
        self.password.error = Some(text);
        self.focus_at(at);
    }
}
