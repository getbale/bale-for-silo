//! The sign-in to a server: how it presents itself, which ways to sign in it has, and the code that somebody approves on a
//! phone. The code stays live beside the password's form, and is withdrawn when the viewer leaves it unused.

mod pairing;

use bale_core::account_calls::device::{Code, CodeArguments, Poll};
use bale_core::account_calls::session::Tokens;
use bale_core::account_calls::sign_in::SignInOptions;
use bale_core::api::ApiError;
use bale_core::app_session::handover::{self, Login};
use bale_core::device_code;
use bale_core::dotnet::{is_blank, non_empty};
use bale_core::saved_servers::{self, accounts_on};
use bale_core::server_probe::Branding;
use ui::qr::QrCode;

use super::calls::{Answer, LOGIN, PAIRING, PASSWORD, Task};
use super::focus::At;
use super::sample::SAMPLE_NAME;
use super::texts::NOT_KEPT;
use super::{Screen, SignInPage, Step};
use crate::host::Request;
use crate::text_fields::Text;

const GETTING_CODE: &str = "Getting a sign-in code…";
const NO_CODE: &str = "Couldn't get a sign-in code.";
const TRY_AGAIN: &str = "Try again";
const SHOW_NEW_CODE: &str = "Show a new code";

/// The server that the viewer signs in to.
pub(super) struct ServerLogin {
    /// Without a slash at its end.
    pub address: String,
    pub name: String,
    pub options: SignInOptions,
    /// It has no codes.
    pub is_password_only: bool,
    pub card: CodeCard,
    /// Where a code is entered.
    pub activate: String,
    /// Somebody declined the code: there is nothing to scan until the next one.
    pub is_declined: bool,
    /// The button that gets another code, while there is one.
    pub new_code: Option<&'static str>,
    /// Why the password's form closed.
    pub notice: Option<String>,
    pairing: Pairing,
    /// The code was approved while a password was on its way, which goes first.
    held: Option<Login>,
    /// The host is keeping a login.
    adopting: Option<Adopting>,
    ticket: u64,
}

/// What stands on the card beside the page.
#[derive(Default)]
pub(super) struct CodeCard {
    pub qr: Option<QrCode>,
    pub is_waiting: bool,
    pub has_no_qr: bool,
    pub code: String,
    pub activate: String,
    /// The code is gone, and this came of it.
    pub end: Option<CodeEnd>,
    pub status: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum CodeEnd {
    SignedIn,
    Failed,
}

impl CodeCard {
    fn waiting_for_code() -> Self {
        Self {
            is_waiting: true,
            status: GETTING_CODE.to_owned(),
            ..Self::default()
        }
    }

    /// In place of the code, which can't be used any more.
    fn end(&mut self, end: CodeEnd, status: String) {
        *self = Self {
            end: Some(end),
            status,
            ..Self::default()
        };
    }
}

#[derive(Default)]
struct Pairing {
    /// The code on the card, or the last one while the server is asked for another.
    code: Option<LiveCode>,
    /// The code or the wait that an answer belongs to; 0: none.
    ticket: u64,
    /// The code on its way takes the place of one that ended.
    is_renewed: bool,
}

struct LiveCode {
    /// What the server is asked with. It is worth the login.
    device_code: Text,
    /// Unix seconds.
    ends_at: i64,
    /// Seconds between two questions.
    interval: u64,
    /// Somebody opened its link.
    was_opened: bool,
}

struct Adopting {
    /// Of whoever signed in.
    username: Option<String>,
    is_from_code: bool,
}

impl ServerLogin {
    fn new(address: String, name: String, ticket: u64) -> Self {
        let activate = format!("{address}/activate");
        Self {
            activate: device_code::activate_text(Some(&activate), ""),
            address,
            name,
            options: SignInOptions::default(),
            is_password_only: false,
            card: CodeCard::waiting_for_code(),
            is_declined: false,
            new_code: None,
            notice: None,
            pairing: Pairing::default(),
            held: None,
            adopting: None,
            ticket,
        }
    }

    /// For the debug server.
    pub fn state(&self) -> &'static str {
        match self.card.end {
            Some(CodeEnd::SignedIn) => "signed-in",
            Some(CodeEnd::Failed) if self.is_declined => "declined",
            Some(CodeEnd::Failed) => "ended",
            None if self.card.is_waiting => "waiting",
            None => "live",
        }
    }
}

/// What a server is called: by itself, else by its address.
fn shown_name(name: Option<&str>, address: &str) -> String {
    match name.filter(|name| !is_blank(Some(name))) {
        Some(name) => name.trim().to_owned(),
        None => saved_servers::authority(address).unwrap_or_default(),
    }
}

/// The ways to sign in. A server that can't say takes passwords; None: it says something that can't be read.
pub(super) fn options_of(answer: Result<Answer, ApiError>) -> Option<SignInOptions> {
    match answer {
        Ok(Answer::Options(options)) => Some(options),
        Err(ApiError::NoAnswer(_)) => Some(SignInOptions::default()),
        Err(ApiError::Refused(refusal)) if !refusal.unreadable => Some(SignInOptions::default()),
        _ => None,
    }
}

impl SignInPage {
    pub(super) fn is_password_only(&self) -> bool {
        let login = self.login.as_ref();
        login.is_some_and(|login| login.is_password_only)
    }

    /// Starts signing in to this server, or gets another code from it. `stays`: on the page that shows, with what is typed
    /// there.
    pub(super) fn sign_in_to(&mut self, address: String, stays: bool) {
        let loses_focus = self.at == At::NewCode && self.has_host_focus;
        self.end_login();
        self.search(false);
        let name = shown_name(self.known_name.as_deref(), &address);
        let ticket = self.tickets.issue();
        self.login = Some(ServerLogin::new(address.clone(), name, ticket));
        if stays && self.screen == Screen::Password {
            self.fill_in_username();
            self.page_changed();
            if loses_focus {
                self.focus_at(self.main_button());
            }
        } else {
            self.show_code_page();
        }
        if self.is_sample() {
            self.show_sample_code();
            return;
        }
        self.ask(Request::Connect {
            address: address.clone(),
        });
        self.call(Task::Branding, &address, ticket);
        self.call(Task::Options, &address, ticket);
    }

    /// The sample's code, which nothing waits for.
    fn show_sample_code(&mut self) {
        if let Some(login) = &mut self.login {
            SAMPLE_NAME.clone_into(&mut login.name);
        }
        self.show_code(&Code {
            device_code: Some("preview".to_owned()),
            user_code: Some("K7Q2XMRT".to_owned()),
            verification_uri: Some("https://example.com/activate".to_owned()),
            verification_uri_complete: Some(
                "https://example.com/activate?code=K7Q2XMRT".to_owned(),
            ),
            ..Code::default()
        });
    }

    /// Nothing of it goes on: no question, no password on its way, and no code that could still be approved.
    pub(super) fn end_login(&mut self) {
        let Some(mut login) = self.login.take() else {
            return;
        };
        self.steps.extend([LOGIN, PAIRING, PASSWORD].map(Step::End));
        self.password.flight = None;
        self.withdraw_code(&mut login);
    }

    fn withdraw_code(&mut self, login: &mut ServerLogin) {
        let code = std::mem::take(&mut login.pairing).code;
        if let Some(code) = code.filter(|_| !self.is_sample()) {
            let code = CodeArguments {
                code: code.device_code.0,
            };
            self.call(Task::Withdraw(code), &login.address, login.ticket);
        }
    }

    pub(super) fn show_code_page(&mut self) {
        self.fields.close_keyboard(&mut self.steps);
        self.screen = Screen::Code;
        self.page_changed();
        self.focus_at(self.main_button());
    }

    /// Something else than what is typed is new on the page: what a wrong password hid is there again.
    pub(super) fn page_changed(&mut self) {
        self.password.hides_provider = false;
        self.show();
    }

    // ---- The server

    pub(super) fn server_said(
        &mut self,
        ticket: u64,
        task: Task,
        answer: Result<Answer, ApiError>,
    ) {
        if self
            .login
            .as_ref()
            .is_none_or(|login| login.ticket != ticket)
        {
            return;
        }
        match (task, answer) {
            (_, Ok(Answer::Branding(branding))) => {
                branding.into_iter().for_each(|own| self.take_branding(own));
            }
            // It is only how the server looks.
            (Task::Branding, _) => {}
            (Task::Options, answer) => match options_of(answer) {
                Some(options) => self.take_options(options),
                None => self.code_failed(NO_CODE, TRY_AGAIN),
            },
            (_, Ok(Answer::Capability(has_codes))) => self.take_capability(has_codes),
            _ => self.code_failed(NO_CODE, TRY_AGAIN),
        }
    }

    fn take_branding(&mut self, branding: Branding) {
        let Some(login) = &mut self.login else {
            return;
        };
        login.name = shown_name(branding.server_name.as_deref(), &login.address);
        let address = login.address.clone();
        if branding.server_name.is_some() {
            self.known_name.clone_from(&branding.server_name);
        }
        self.ask(Request::KeepBranding { address, branding });
        self.page_changed();
    }

    fn take_options(&mut self, options: SignInOptions) {
        let Some(login) = &mut self.login else {
            return;
        };
        let closes_form = !options.password_available && self.screen == Screen::Password;
        login.options = options;
        let (address, ticket) = (login.address.clone(), login.ticket);
        if closes_form {
            self.show_code_page();
        } else {
            self.page_changed();
        }
        self.call(Task::Capability, &address, ticket);
    }

    fn take_capability(&mut self, has_codes: bool) {
        let Some(login) = &mut self.login else {
            return;
        };
        login.is_password_only = !has_codes;
        if has_codes {
            self.start_code();
        } else if login.options.password_available {
            self.open_password();
        } else {
            self.code_failed(
                "This server doesn't have sign-in with a code turned on.",
                TRY_AGAIN,
            );
        }
    }

    // ---- Signed in

    fn approved(&mut self, poll: Poll) {
        let Some(login) = &mut self.login else {
            return;
        };
        // No answer is waited for any more.
        login.pairing.ticket = 0;
        let profile = |text: &Option<String>| non_empty(text.as_deref()).map(str::to_owned);
        login.held = poll.tokens.map(|tokens| Login {
            address: login.address.clone(),
            profile: profile(&poll.profile_id),
            proof: profile(&poll.profile_token),
            tokens,
        });
        self.hand_over_approval();
    }

    /// A password on its way goes first. The approval stands if that fails.
    pub(super) fn hand_over_approval(&mut self) {
        if self.is_sending() {
            return;
        }
        let Some(login) = &mut self.login else {
            return;
        };
        if login.adopting.is_none()
            && let Some(approved) = login.held.take()
        {
            // It did its work.
            login.pairing = Pairing::default();
            self.hand_over(approved, true);
        }
    }

    /// Somebody signed in with a password.
    pub(super) fn hand_over_tokens(&mut self, tokens: Tokens) {
        if let Some(login) = &self.login {
            let login = Login {
                address: login.address.clone(),
                tokens,
                profile: None,
                proof: None,
            };
            self.hand_over(login, false);
        }
    }

    /// The session gets the login through the host, and the page has it no more.
    fn hand_over(&mut self, signed_in: Login, is_from_code: bool) {
        if let Some(login) = &mut self.login {
            let user = signed_in.tokens.user.as_ref();
            login.adopting = Some(Adopting {
                username: user.and_then(|user| user.username.clone()),
                is_from_code,
            });
            self.awaits_host = true;
            let ticket = handover::give(signed_in);
            self.ask(Request::SignedIn { ticket });
        }
    }

    /// The host kept the login, and goes on to the next page; or it couldn't.
    pub(super) fn take_kept(&mut self, is_kept: bool) {
        let Some(mut login) = self.login.take() else {
            return;
        };
        let Some(adopting) = login.adopting.take() else {
            self.login = Some(login);
            return;
        };
        if is_kept {
            self.steps.extend([LOGIN, PAIRING, PASSWORD].map(Step::End));
            // A password was faster than the code.
            self.withdraw_code(&mut login);
            login.held = None;
            let username = adopting.username.filter(|name| !is_blank(Some(name)));
            let status = username.map_or_else(
                || "Signed in".to_owned(),
                |name| format!("Signed in as {name}"),
            );
            login.card.end(CodeEnd::SignedIn, status);
            self.login = Some(login);
            self.clear_password();
            self.show();
            return;
        }
        self.login = Some(login);
        self.awaits_host = false;
        if adopting.is_from_code {
            self.code_failed(NOT_KEPT, TRY_AGAIN);
        } else {
            self.password_failed(NOT_KEPT.to_owned());
            self.hand_over_approval();
        }
    }

    // ---- Another server

    pub(super) fn change_server(&mut self) {
        let address = self.login.as_ref().map(|login| login.address.clone());
        self.end_login();
        self.clear_password();
        self.address.found.clear();
        self.is_expired = false;
        // One that nobody ever signed in to is forgotten: else Bale would start with its code the next time.
        let mut saved = self.saved.entries.iter();
        let unused = saved.find(|server| {
            address.as_ref() == Some(&server.url) && accounts_on(&self.saved, &server.id).is_empty()
        });
        if let Some(server) = unused.map(|server| server.id.clone()) {
            self.ask(Request::ForgetServer { server });
        }
        self.open_address("", None);
    }
}
