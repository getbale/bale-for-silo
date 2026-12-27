//! The server's address: what is typed or found on the network is asked whether it is a Silo server, and the viewer
//! whether it may be used without encryption. Only then is it saved.

use bale_core::api::ApiError;
use bale_core::lan_search::FoundServer;
use bale_core::saved_servers::{self, requires_http_approval};
use bale_core::server_address::{self, Scheme, Unusable};
use bale_core::server_probe::{Contract, Outcome, SetupArguments};

use super::calls::{Answer, PROBE, Task};
use super::focus::At;
use super::sample::SAMPLE_NAME;
use super::texts::{LIST_UNREADABLE, NEEDS_SETUP, SERVER_REFUSED, probe_failure};
use super::{Screen, SignInPage, Step};
use crate::host::{NewServer, ReadyServer, Request};

/// As many as the page has room for.
const LONGEST_LIST: usize = 2;

const CONSENT: &str = "Connect without encryption?";

#[derive(Default)]
pub(super) struct AddressForm {
    pub error: Option<String>,
    pub shows_advanced: bool,
    pub scheme: Scheme,
    /// The servers on the network, as they come and go.
    pub found: Vec<FoundServer>,
    /// The saved servers can't be read: nothing can be added to them.
    pub is_blocked: bool,
    pub is_searching: bool,
    probe: Option<Probe>,
    /// The viewer is asked whether to use it without encryption.
    question: Option<Chosen>,
    /// What the last address said of its API, for the debug server.
    pub last_contract: Option<Contract>,
}

/// The addresses that are being asked, one after the other.
struct Probe {
    tried: Vec<String>,
    index: usize,
    /// It is a server. What it calls itself comes next.
    server: Option<Found>,
    /// Where the viewer chose it.
    opener: At,
    ticket: u64,
}

#[derive(Default)]
struct Found {
    id: Option<String>,
    needs_setup: bool,
}

/// A server that is about to be used.
struct Chosen {
    address: String,
    /// None: it is saved already.
    new: Option<NewServer>,
    /// The control that focus goes back to; None: the page itself asked.
    opener: Option<At>,
}

impl AddressForm {
    pub fn asks_for_consent(&self) -> bool {
        self.question.is_some()
    }
}

impl SignInPage {
    pub(super) fn is_connecting(&self) -> bool {
        self.address.probe.is_some()
    }

    pub(super) fn can_connect(&self) -> bool {
        let is_blank = self.texts.address.trim().is_empty();
        !self.is_connecting() && !self.address.is_blocked && !is_blank
    }

    pub(super) fn uses_cleartext(&self) -> bool {
        let (typed, port) = (&self.texts.address, &self.texts.port);
        server_address::uses_cleartext(typed, self.address.scheme, port)
    }

    // ---- The page

    /// Shows the address form with this in it.
    pub(super) fn open_address(&mut self, address: &str, error: Option<&str>) {
        self.fields.close_keyboard(&mut self.steps);
        self.screen = Screen::Address;
        address.clone_into(&mut self.texts.address);
        self.address.error = error.map(str::to_owned);
        if !self.is_sample() && !self.address.is_blocked {
            self.search(true);
        }
        self.focus_at(At::Address);
    }

    pub(super) fn block_address(&mut self) {
        self.address.is_blocked = true;
        self.open_address("", Some(LIST_UNREADABLE));
    }

    pub(super) fn toggle_advanced(&mut self) {
        if !self.is_connecting() {
            self.address.shows_advanced = !self.address.shows_advanced;
            self.show();
        }
    }

    pub(super) fn choose_scheme(&mut self, scheme: Scheme) {
        if !self.is_connecting() {
            self.address.scheme = scheme;
            self.address.error = None;
            self.show();
        }
    }

    // ---- Servers on the network

    pub(super) fn search(&mut self, on: bool) {
        if std::mem::replace(&mut self.address.is_searching, on) != on {
            self.ask(Request::FindServers { on });
        }
    }

    /// The list is another one. Focus on a server follows it, and goes to Connect when that server is gone.
    pub(super) fn take_found(&mut self, servers: Vec<FoundServer>) {
        if self.screen != Screen::Address {
            return;
        }
        let focused = match self.at {
            At::Nearby(index) if self.has_host_focus => self.address.found.get(index),
            _ => None,
        };
        let focused = focused.map(|server| server.id.clone());
        self.address.found = servers.into_iter().take(LONGEST_LIST).collect();
        let Some(focused) = focused else {
            self.show();
            return;
        };
        let mut found = self.address.found.iter();
        let place = found.position(|server| server.id == focused);
        self.focus_at(place.map_or(At::Connect, At::Nearby));
    }

    /// What was found is only an address: it is asked like one that was typed, before anything is saved.
    pub(super) fn connect_nearby(&mut self, index: usize) {
        if self.is_connecting() {
            return;
        }
        let Some(server) = self.address.found.get(index) else {
            return;
        };
        let address = saved_servers::to_base_url(&server.address);
        self.texts.address.clone_from(&address);
        self.address.error = None;
        self.probe(vec![address], At::Nearby(index));
    }

    // ---- Asking

    pub(super) fn connect(&mut self) {
        if self.is_connecting()
            || self.address.is_blocked
            || self.address.asks_for_consent()
            || self.awaits_host
        {
            return;
        }
        self.fields.close_keyboard(&mut self.steps);
        let (typed, port) = (&self.texts.address, &self.texts.port);
        match server_address::candidates(typed, self.address.scheme, port) {
            Ok(tried) => self.probe(tried, At::Connect),
            Err(why) => {
                self.address.error = Some(why.text().to_owned());
                let at_port = matches!(why, Unusable::Port { in_its_field: true });
                // The error is about the Port field's own value, so that has to be in view.
                self.address.shows_advanced |= at_port;
                self.focus_at(if at_port { At::Port } else { At::Address });
            }
        }
    }

    fn probe(&mut self, tried: Vec<String>, opener: At) {
        self.steps.push(Step::End(PROBE));
        self.address.probe = Some(Probe {
            tried,
            index: 0,
            server: None,
            opener,
            ticket: self.tickets.issue(),
        });
        self.address.last_contract = None;
        if self.is_sample() {
            self.found(Some(SAMPLE_NAME.to_owned()));
            return;
        }
        self.show();
        self.ask_next();
    }

    /// Asks the address whose turn it is.
    fn ask_next(&mut self) {
        let Some(probe) = &self.address.probe else {
            return;
        };
        let last = probe.index + 1 == probe.tried.len();
        let (address, ticket) = (probe.tried[probe.index].clone(), probe.ticket);
        self.call(Task::Setup(SetupArguments { last }), &address, ticket);
    }

    /// Quietly: no error, no question, no further address.
    pub(super) fn stop_connecting(&mut self) {
        if self.address.probe.take().is_some() {
            self.steps.push(Step::End(PROBE));
        }
        self.address.question = None;
    }

    pub(super) fn probed(&mut self, ticket: u64, answer: Result<Answer, ApiError>) {
        let Some(probe) = self.address.probe.as_mut().filter(|p| p.ticket == ticket) else {
            return;
        };
        let setup = match answer {
            Ok(Answer::Setup(setup)) => setup,
            Ok(Answer::Name(name)) => return self.found(name),
            _ => return self.address_failed(SERVER_REFUSED.to_owned()),
        };
        self.address.last_contract = Some(setup.contract);
        probe.server = match setup.outcome {
            Outcome::Ready { server_id, .. } => Some(Found {
                id: server_id,
                needs_setup: false,
            }),
            Outcome::NeedsSetup => Some(Found {
                id: None,
                needs_setup: true,
            }),
            Outcome::TryNext if probe.index + 1 < probe.tried.len() => {
                probe.index += 1;
                return self.ask_next();
            }
            outcome => return self.address_failed(probe_failure(&outcome)),
        };
        let address = probe.tried[probe.index].clone();
        self.call(Task::Name, &address, ticket);
    }

    /// The address is a server's, with this name.
    fn found(&mut self, name: Option<String>) {
        let Some(mut probe) = self.address.probe.take() else {
            return;
        };
        let server = probe.server.take().unwrap_or_default();
        if server.needs_setup {
            // Making the first account is not for this page, and a password wouldn't do it.
            return self.address_failed(NEEDS_SETUP.to_owned());
        }
        self.use_or_ask(Chosen {
            address: probe.tried.swap_remove(probe.index),
            new: Some(NewServer {
                name,
                id: server.id,
            }),
            opener: Some(probe.opener),
        });
    }

    fn address_failed(&mut self, error: String) {
        self.address.probe = None;
        self.address.error = Some(error);
        self.focus_at(At::Connect);
    }

    // ---- Without encryption only when the viewer agrees

    fn use_or_ask(&mut self, server: Chosen) {
        if requires_http_approval(&self.saved, &server.address) {
            self.ask_for_consent(server);
        } else {
            self.use_server(server, false);
        }
    }

    fn ask_for_consent(&mut self, server: Chosen) {
        self.fields.close_keyboard(&mut self.steps);
        self.show();
        let host = saved_servers::authority(&server.address).unwrap_or_default();
        self.address.question = Some(server);
        self.ask(Request::Consent {
            title: CONSENT,
            text: format!(
                "Your password and what you watch will be sent unencrypted to {host}. Only do this on a network you trust."
            ),
            accept: "Connect",
            decline: "Cancel",
        });
    }

    /// The server is saved: sign in to it, after the question if it has none of the viewer's consent yet. What is kept for it
    /// stays kept, and isn't sent before that.
    pub(super) fn sign_in_or_ask(&mut self, server: String) {
        if requires_http_approval(&self.saved, &server) {
            self.open_address(&server, None);
            self.ask_for_consent(Chosen {
                address: server,
                new: None,
                opener: None,
            });
        } else {
            self.sign_in_to(server, false);
        }
    }

    /// The sample's question, as after Connect.
    pub(super) fn ask_about(&mut self, address: &str) {
        self.ask_for_consent(Chosen {
            address: address.to_owned(),
            new: Some(NewServer::default()),
            opener: None,
        });
    }

    pub(super) fn consented(&mut self) {
        if let Some(server) = self.address.question.take() {
            self.use_server(server, true);
        }
    }

    pub(super) fn refused_consent(&mut self) {
        self.focus_after_consent();
        self.address.question = None;
    }

    /// Never on a field: the release of the button that closed the question could open the keyboard there.
    pub(super) fn focus_after_consent(&mut self) {
        let question = self.address.question.as_ref();
        let opener = question.and_then(|server| server.opener);
        let opener = opener.filter(|opener| self.place(*opener).is_some());
        self.focus_at(opener.unwrap_or_else(|| self.main_button()));
    }

    // ---- Using it

    fn use_server(&mut self, server: Chosen, allows_http: bool) {
        self.awaits_host = true;
        // That was about the old one.
        self.is_expired &= server.new.is_none();
        self.show();
        self.ask(Request::UseServer {
            address: server.address,
            new: server.new,
            allows_http,
        });
    }

    pub(super) fn server_ready(&mut self, server: ReadyServer) {
        if !std::mem::take(&mut self.awaits_host) {
            return;
        }
        self.known_name = server.name;
        self.can_go_back = server.can_go_back;
        self.sign_in_to(server.address, false);
    }

    pub(super) fn server_refused(&mut self) {
        if std::mem::take(&mut self.awaits_host) {
            self.address_failed(SERVER_REFUSED.to_owned());
        }
    }
}
