//! What sign-in asks a server. Nobody is signed in yet, so each call brings the address and the headers itself.

use std::sync::Arc;

use bale_core::account_calls::device::{self, CodeArguments, StartArguments};
use bale_core::account_calls::session::Tokens;
use bale_core::account_calls::sign_in::{self, PasswordArguments, SignInOptions};
use bale_core::api::{Api, ApiError, Rules};
use bale_core::server_probe::{self, Branding, SetupAnswer, SetupArguments};
use bale_core::session_memory::Memory;

use crate::host::SignInDevice;
use crate::page;

/// The calls that the page ends together ([`page::Call::group`]): the questions to an address that was typed.
pub(super) const PROBE: u8 = 0;
/// How the server presents itself, and which ways to sign in it has.
pub(super) const LOGIN: u8 = 1;
/// The code: a new one, and what became of it.
pub(super) const PAIRING: u8 = 2;
/// A password on its way.
pub(super) const PASSWORD: u8 = 3;

pub(super) enum Task {
    /// Whether the address is that of a server.
    Setup(SetupArguments),
    /// What it calls itself.
    Name,
    Branding,
    Options,
    Capability,
    StartCode,
    Poll(CodeArguments),
    /// Withdraws a code, so that nobody can approve it later.
    Withdraw(CodeArguments),
    /// The only place besides the field that has the password. It is sent once, and gone with the call.
    Password(PasswordArguments),
}

pub struct Call {
    pub(super) task: Task,
    pub(super) server: String,
    pub(super) device: Arc<SignInDevice>,
    pub(super) ticket: u64,
}

pub enum Answer {
    Setup(SetupAnswer),
    Name(Option<String>),
    Branding(Option<Branding>),
    Options(SignInOptions),
    /// Whether a code can be had.
    Capability(bool),
    Code(Option<device::Code>),
    Poll(Option<Box<device::Poll>>),
    Withdrawn,
    Password(Option<Box<Tokens>>),
}

impl Task {
    /// An address that may be anything is told nothing about who asks, and is to answer itself and not a proxy's copy.
    /// How a server presents itself is for everyone too.
    fn headers(&self, device: &SignInDevice) -> Vec<(String, String)> {
        match self {
            Self::Setup(_) | Self::Name => {
                vec![("Cache-Control".to_owned(), "no-store, no-cache".to_owned())]
            }
            Self::Branding => Vec::new(),
            _ => device.headers.clone(),
        }
    }
}

impl page::Call for Call {
    type Answer = Answer;

    fn name(&self) -> &'static str {
        match self.task {
            Task::Setup(_) => "server setup",
            Task::Name => "server name",
            Task::Branding => "server branding",
            Task::Options => "sign-in options",
            Task::Capability => "sign-in capability",
            Task::StartCode => "sign-in code",
            Task::Poll(_) => "sign-in poll",
            Task::Withdraw(_) => "sign-in withdraw",
            Task::Password(_) => "sign-in password",
        }
    }

    fn make(&self, api: Api, _: &Memory) -> Result<Answer, ApiError> {
        let headers = self.task.headers(&self.device);
        let api = Api {
            server: &self.server,
            headers: &headers,
            stop: api.stop,
        };
        match &self.task {
            Task::Setup(asked) => server_probe::setup(api, asked).map(Answer::Setup),
            Task::Name => server_probe::name(api, &Rules::UNKNOWN_SERVER).map(Answer::Name),
            Task::Branding => server_probe::branding(api).map(Answer::Branding),
            Task::Options => sign_in::providers(api).map(Answer::Options),
            Task::Capability => device::capability(api).map(|capability| {
                let state = capability.and_then(|capability| capability.state);
                Answer::Capability(state == Some("available"))
            }),
            Task::StartCode => {
                let this_xbox = StartArguments {
                    name: self.device.name.clone(),
                    platform: self.device.platform.clone(),
                };
                device::start(api, &this_xbox).map(Answer::Code)
            }
            Task::Poll(code) => {
                device::poll(api, code).map(|poll| Answer::Poll(poll.map(Box::new)))
            }
            Task::Withdraw(code) => device::cancel(api, code).map(|()| Answer::Withdrawn),
            Task::Password(typed) => {
                sign_in::password(api, typed).map(|tokens| Answer::Password(tokens.map(Box::new)))
            }
        }
    }

    fn outlives_the_visit(&self) -> bool {
        matches!(self.task, Task::Withdraw(_))
    }

    fn group(&self) -> Option<u8> {
        match self.task {
            Task::Setup(_) | Task::Name => Some(PROBE),
            Task::Branding | Task::Options | Task::Capability => Some(LOGIN),
            Task::StartCode | Task::Poll(_) => Some(PAIRING),
            Task::Password(_) => Some(PASSWORD),
            Task::Withdraw(_) => None,
        }
    }
}
