//! Sign-in against a server, with the host's answers.

mod address;
mod back;
mod code;
mod consent;
mod nearby;
mod password;
mod recorded_servers;
mod recorded_sign_ins;
mod samples;

use bale_core::app_session::handover;
use bale_core::http_request::Failure;
use bale_core::lan_search::FoundServer;
use bale_core::saved_servers::approve_http;
use bale_core::server_probe::{Contract, Outcome, SetupAnswer};
use bale_core::test_http::Reply;
use serde_json::{Value, json};
use ui::signin_content::Item;

use super::*;
use crate::host::{NewServer, ReadyServer, SignIn};
use crate::test_visit::signin::SignInScreen;
use crate::test_visit::{self, Library, attach};

type Visit<L = Silo> = test_visit::Visit<SignInPage, SignInScreen, L>;

const FOCUS: Request = Request::FocusPage;

/// What the server says when it is asked.
struct Silo {
    needs_setup: bool,
    branding: Value,
    providers: (u16, Value),
    capability: (u16, Value),
    code: (u16, Value),
    poll: (u16, Value),
    login: (u16, Value),
}

impl Default for Silo {
    fn default() -> Self {
        Self {
            needs_setup: false,
            branding: json!({ "server_name": "Cinema" }),
            providers: (200, json!({ "password_login": true })),
            capability: (200, json!({ "state": "available" })),
            code: (201, new_code("dc-1", "4821-7730")),
            poll: (200, json!({ "status": "pending" })),
            login: (200, tokens()),
        }
    }
}

fn new_code(device: &str, shown: &str) -> Value {
    json!({ "device_code": device, "user_code": shown, "expires_in": 600, "interval": 5,
        "verification_uri": "https://silo.example/activate",
        "verification_uri_complete": format!("https://silo.example/activate?code={shown}") })
}

fn tokens() -> Value {
    json!({ "access_token": "at-secret", "refresh_token": "rt-secret", "expires_in": 3600,
        "user": { "id": "u1", "username": "fox", "role": "user" } })
}

fn approval() -> Value {
    json!({ "status": "approved", "poll_after": 3, "opened": true, "profile_id": "p7",
        "profile_token": "", "tokens": tokens() })
}

impl Library for Silo {
    fn answer(&self, target: &str, _: &[u8]) -> Reply {
        let info = json!({ "api_major": 2, "server_version": "1", "contract_digest": "d",
            "links": { "openapi": "/o", "capabilities": "/c" } });
        let (status, body) = match target {
            "/api/v2/system/info" => (200, info),
            "/api/v2/system/setup" => (200, json!({ "needs_setup": self.needs_setup })),
            "/api/v2/auth/signup" => (200, json!({ "enabled": false })),
            "/api/v2/system/identity" => (200, json!({ "server_id": "server-7" })),
            "/api/v2/theme/branding" => (200, self.branding.clone()),
            "/api/v2/auth/providers" => self.providers.clone(),
            "/api/v2/auth/device/capability" => self.capability.clone(),
            "/api/v2/auth/device/start" => self.code.clone(),
            "/api/v2/auth/device/poll" => self.poll.clone(),
            "/api/v2/auth/device/cancel" => (200, json!({})),
            "/api/v2/auth/login" => self.login.clone(),
            _ => panic!("the page asks for {target}"),
        };
        let kind = match status {
            200..300 => "application/json",
            _ => "application/problem+json",
        };
        Reply::Full {
            status,
            headers: vec![("content-type".into(), kind.into())],
            body: body.to_string().into_bytes(),
        }
    }
}

// ---- The host

fn device() -> SignInDevice {
    SignInDevice {
        name: "Living Room".into(),
        platform: "xbox".into(),
        headers: vec![("X-Silo-Client".into(), "Bale".into())],
    }
}

/// One saved server, which is open, with an account whose login is over.
fn saved(url: &str) -> SavedServerState {
    serde_json::from_value(json!({
        "entries": [{ "id": "open", "url": url }],
        "accounts": [{ "id": "account", "server_id": "open", "credential_key": "key",
            "username": "robin", "added_at_epoch_ms": 1, "needs_sign_in": true }],
        "active_server_id": "open", "active_account_id": "account", "approved_http_origins": [],
    }))
    .unwrap()
}

fn on_this_xbox(saved: SavedServerState) -> Attach {
    let mut attach = attach();
    attach.saved = Some(saved);
    attach.look.accent = 0xFF4C_AF50;
    attach.sign_in = Some(SignIn {
        device: device(),
        server_name: None,
    });
    attach
}

fn before(opens: Opens, server: Silo) -> Visit {
    let start = Start {
        opens,
        sample: None,
    };
    Visit::of(SignInPage::new(start), server)
}

/// On the address form, with nothing saved.
fn enter() -> Visit {
    let mut visit = before(Opens::Address, Silo::default());
    visit.enter_as(on_this_xbox(SavedServerState::default()));
    visit
}

/// On the page that signs in to the open server, which the viewer agreed to use without encryption.
fn sign_in(opens: Opens, server: Silo) -> Visit {
    let mut visit = before(opens, server);
    visit.open_login(false);
    visit
}

fn login() -> Visit {
    sign_in(Opens::Login, Silo::default())
}

/// The same with the password's form open.
fn password_form(server: Silo) -> Visit {
    let mut visit = sign_in(Opens::Login, server);
    visit.press("Sign in with a password");
    visit
}

/// How many logins the host was told of.
fn logins(visit: &Visit) -> usize {
    let requests = visit.asked.iter();
    requests
        .filter(|request| matches!(request, Request::SignedIn { .. }))
        .count()
}

const PASSWORD_BUTTON: &str = "Sign in with a password";

impl Visit {
    fn open_login(&mut self, can_go_back: bool) {
        let base = self.server.base.clone();
        let mut attach = on_this_xbox(approve_http(saved(&base), &base));
        attach.can_go_back = can_go_back;
        self.enter_as(attach);
    }

    /// The host has made it the open server.
    fn is_ready(&mut self, address: &str, name: Option<&str>) {
        self.told(Told::ServerReady(ReadyServer {
            address: address.to_owned(),
            name: name.map(str::to_owned),
            can_go_back: false,
        }));
    }

    /// The first call gets this answer instead of the server's.
    fn reply(&mut self, answer: Answer) {
        let call = self.waiting.remove(0);
        let answer = Ok(answer);
        self.step(Event::Answered { call, answer });
    }

    /// Of an address that was asked whether it is a server.
    fn says(&mut self, contract: Contract, outcome: Outcome) {
        self.reply(Answer::Setup(SetupAnswer { contract, outcome }));
    }

    fn found(&mut self, servers: &[(&str, &str, &str)]) {
        let servers = servers.iter().map(|(id, name, address)| FoundServer {
            id: (*id).to_owned(),
            name: (*name).to_owned(),
            address: (*address).to_owned(),
        });
        let servers = servers.collect();
        self.told(Told::ServersFound { servers });
    }

    /// Types into the field with this name.
    fn fill(&mut self, field: &str, text: &str) {
        self.go_to(field);
        self.type_in(text);
    }

    fn fill_in_login(&mut self) {
        self.fill("Username or email", "fox");
        self.fill("Password", "pw-secret");
    }

    /// Enter in the field that is typed in.
    fn submit(&mut self) {
        let id = self.typing.clone().unwrap();
        self.step(Event::Field(Notice::Submit { id }));
    }

    fn code(&self) -> &signin_content::Code {
        self.screen.content().code.as_ref().expect("a code's card")
    }

    /// What was asked for since this many requests, without what a screen reader hears of the text fields.
    fn since(&self, count: usize) -> Vec<&Request> {
        let asked = self.asked[count..].iter();
        asked
            .filter(|request| !matches!(request, Request::FocusedField { .. }))
            .collect()
    }

    /// The paths that were asked for so far.
    fn paths(&self) -> Vec<String> {
        let requests = self.server.requests().into_iter();
        requests.map(|request| request.target).collect()
    }

    fn bodies_of(&self, path: &str) -> Vec<Value> {
        let requests = self.server.requests().into_iter();
        let bodies = requests.filter(|request| request.target == path);
        bodies
            .map(|request| serde_json::from_slice(&request.body).unwrap())
            .collect()
    }

    /// The login that the last ticket is for. It can be had once.
    fn take_login(&self) -> Value {
        let Some(&Request::SignedIn { ticket }) = self.asked.last() else {
            panic!("{:?}", self.asked.last());
        };
        let login = handover::take(ticket).unwrap();
        json!({ "address": login.address, "tokens": login.tokens, "profile": login.profile,
            "proof": login.proof })
    }

    /// The calls the server hasn't answered: their names.
    fn on_their_way(&self) -> Vec<&'static str> {
        self.waiting.iter().map(page::Call::name).collect()
    }
}

impl<L: Library> Visit<L> {
    /// The page from top to bottom, a line for each item: fields in brackets, buttons and options with a mark when they are
    /// dimmed or chosen.
    fn lines(&self) -> Vec<String> {
        let items = self.screen.content().items.iter();
        items.map(|placed| line(&placed.item)).collect()
    }

    fn has_line(&self, line: &str) -> bool {
        self.lines().iter().any(|own| own == line)
    }

    fn title(&self) -> &str {
        let mut titles = self.asked.iter().rev();
        let title = titles.find_map(|request| match request {
            Request::Page { title } => Some(title.as_str()),
            _ => None,
        });
        title.expect("the page has a name")
    }

    fn shows_back(&self) -> bool {
        let mut buttons = self.asked.iter().rev();
        let shown = buttons.find_map(|request| match request {
            Request::BackButton { shown } => Some(*shown),
            _ => None,
        });
        shown.expect("the host was told")
    }
}

fn line(item: &Item) -> String {
    match item {
        Item::Title(text) | Item::Text { text, .. } | Item::Header(text) => text.clone(),
        Item::Field {
            name,
            button: Some(button),
            ..
        } => format!("[{name}] ({})", button.name),
        Item::Field { name, .. } => format!("[{name}]"),
        Item::Notice { text, alert } if alert.is_empty() => format!("! {text}"),
        Item::Notice { text, alert } => format!("! {text}, {alert}"),
        Item::Buttons(buttons) => {
            let buttons = buttons.iter().map(|button| match button.ready {
                true => button.label.clone(),
                false => format!("{} (dimmed)", button.label),
            });
            buttons.collect::<Vec<_>>().join(" | ")
        }
        Item::Pills(pills) => {
            let pills = pills.iter().map(|pill| match pill.checked {
                true => format!("{}*", pill.label),
                false => pill.label.clone(),
            });
            pills.collect::<Vec<_>>().join(" | ")
        }
        Item::Row { name, value, .. } => format!("{name}, {value}"),
    }
}

fn ready(server_id: Option<&str>) -> Outcome {
    Outcome::Ready {
        signup: false,
        server_id: server_id.map(str::to_owned),
    }
}

fn no_network() -> ApiError {
    ApiError::NoAnswer(Failure::Timeout)
}
