//! The life of a code: it is shown, asked about after each wait, and renewed when it ends without an answer.

use std::time::Duration;

use bale_core::account_calls::device::{Code, CodeArguments, Poll};
use bale_core::api::ApiError;
use bale_core::device_code;
use bale_core::dotnet::is_blank;

use super::{CodeCard, CodeEnd, LiveCode, NO_CODE, Pairing, SHOW_NEW_CODE, TRY_AGAIN};
use crate::host::Request;
use crate::sign_in_page::calls::{Answer, Task};
use crate::sign_in_page::focus::At;
use crate::sign_in_page::{Screen, SignInPage, Step};
use crate::text_fields::Text;

/// The page's only timer: until the server may be asked again what became of the code.
const POLL: u8 = 0;

impl SignInPage {
    pub(super) fn start_code(&mut self) {
        let ticket = self.tickets.issue();
        if let Some(login) = &mut self.login {
            login.pairing.ticket = ticket;
            let address = login.address.clone();
            self.call(Task::StartCode, &address, ticket);
        }
    }

    pub(in crate::sign_in_page) fn paired(
        &mut self,
        ticket: u64,
        task: Task,
        answer: Result<Answer, ApiError>,
    ) {
        let login = self.login.as_ref();
        if login.is_none_or(|login| login.pairing.ticket != ticket) {
            return;
        }
        let failure = match (task, answer) {
            (_, Ok(Answer::Code(Some(code)))) if code.device_code.is_some() => {
                return self.show_code(&code);
            }
            (_, Ok(Answer::Poll(poll))) => return self.take_poll(poll),
            // The server doesn't know the code any more: it ended.
            (Task::Poll(_), Err(ApiError::Refused(refusal)))
                if refusal.status == 404 && !refusal.unreadable =>
            {
                return self.renew_code();
            }
            _ => self.code_failure(),
        };
        self.code_failed(failure, TRY_AGAIN);
    }

    fn code_failure(&self) -> &'static str {
        let login = self.login.as_ref();
        if login.is_some_and(|login| login.pairing.code.is_some()) {
            "Couldn't finish signing in on this Xbox."
        } else {
            NO_CODE
        }
    }

    pub(super) fn show_code(&mut self, code: &Code) {
        let Some(login) = &mut self.login else {
            return;
        };
        let ticket = self.tickets.issue();
        let link = code
            .verification_uri_complete
            .as_deref()
            .unwrap_or_default();
        let place = code.verification_uri.as_deref().unwrap_or_default();
        login.activate = device_code::activate_text(Some(place), link);
        login.pairing.code = Some(LiveCode {
            device_code: Text(code.device_code.clone().unwrap_or_default()),
            ends_at: code.ends_at(self.now),
            interval: code.interval(),
            was_opened: false,
        });
        login.pairing.ticket = ticket;
        let user_code = code.user_code.as_deref().unwrap_or_default();
        let status = if login.pairing.is_renewed {
            "New code. Waiting for approval."
        } else {
            "Waiting for approval"
        };
        login.card = CodeCard {
            is_waiting: true,
            // The space between the two halves is a wider one than in a text.
            code: device_code::display(user_code).replace(' ', "\u{2002}"),
            activate: login.activate.clone(),
            status: status.to_owned(),
            ..CodeCard::default()
        };
        self.page_changed();
        // With the code in it. The address alone is for a server that doesn't have such a link.
        let text = if is_blank(Some(link)) { place } else { link };
        self.ask(Request::QrCode {
            ticket,
            text: Text(text.to_owned()),
        });
        self.wait_for_approval();
    }

    pub(in crate::sign_in_page) fn take_qr(&mut self, ticket: u64, svg: Option<String>) {
        let Some(login) = &mut self.login else {
            return;
        };
        if login.pairing.ticket == ticket && login.card.end.is_none() {
            login.card.is_waiting = false;
            login.card.has_no_qr = svg.is_none();
            login.card.qr = svg;
            self.show();
        }
    }

    /// The server is asked after a while, never at once.
    fn wait_for_approval(&mut self) {
        let is_sample = self.is_sample();
        let Some(login) = self.login.as_ref().filter(|_| !is_sample) else {
            return;
        };
        if let Some(code) = &login.pairing.code {
            self.steps.push(Step::Wait {
                timer: POLL,
                ticket: login.pairing.ticket,
                after: Duration::from_secs(code.interval),
            });
        }
    }

    /// The wait is over.
    pub(in crate::sign_in_page) fn look_at_code(&mut self, ticket: u64) {
        let Some(login) = &self.login else {
            return;
        };
        let code = login.pairing.code.as_ref();
        let Some(code) = code.filter(|_| login.pairing.ticket == ticket) else {
            return;
        };
        if self.now >= code.ends_at {
            self.renew_code();
            return;
        }
        let code = CodeArguments {
            code: code.device_code.0.clone(),
        };
        let address = login.address.clone();
        self.call(Task::Poll(code), &address, ticket);
    }

    fn take_poll(&mut self, poll: Option<Box<Poll>>) {
        let Some(poll) = poll else {
            self.wait_for_approval();
            return;
        };
        if poll.opened == Some(true) {
            self.code_opened();
        }
        match poll.status {
            Some("approved") if poll.tokens.is_some() => self.approved(*poll),
            Some("denied") => {
                self.code_failed("Sign-in was declined.", SHOW_NEW_CODE);
                if let Some(login) = &mut self.login {
                    login.is_declined = true;
                }
                self.show();
            }
            Some("canceled") => self.code_failed("Sign-in paused.", SHOW_NEW_CODE),
            Some("expired" | "consumed") => self.renew_code(),
            _ => {
                let interval = poll.interval();
                let login = self.login.as_mut();
                if let Some(code) = login.and_then(|login| login.pairing.code.as_mut()) {
                    code.interval = interval.unwrap_or(code.interval);
                }
                self.wait_for_approval();
            }
        }
    }

    fn code_opened(&mut self) {
        let Some(login) = &mut self.login else {
            return;
        };
        let code = login.pairing.code.as_mut();
        if code.is_some_and(|code| !std::mem::replace(&mut code.was_opened, true)) {
            "Continue on your phone".clone_into(&mut login.card.status);
            self.show();
        }
    }

    /// The code ended without an answer: another one takes its place.
    fn renew_code(&mut self) {
        if let Some(login) = &mut self.login {
            login.pairing.is_renewed = true;
            login.card = CodeCard::waiting_for_code();
            self.show();
            self.start_code();
        }
    }

    /// The code is no more. `action`: what the button for another one says.
    pub(super) fn code_failed(&mut self, status: &str, action: &'static str) {
        let Some(login) = &mut self.login else {
            return;
        };
        login.pairing = Pairing::default();
        login.card.end(CodeEnd::Failed, status.to_owned());
        login.new_code = Some(action);
        self.page_changed();
        // Beside the password's form the viewer may be typing.
        if self.screen != Screen::Password {
            self.focus_at(At::NewCode);
        }
    }

    pub(in crate::sign_in_page) fn ask_for_new_code(&mut self) {
        let address = self.login.as_ref().map(|login| login.address.clone());
        if let Some(address) = address.filter(|_| !self.is_sending()) {
            self.sign_in_to(address, true);
        }
    }
}
