//! The session on a device of the test's own, with servers of its own.

use std::sync::Weak;
use std::time::{Duration, Instant};

use super::saved_list::{InMemory, Place};
use super::*;
use crate::app_storage::memory::{MemorySecrets, MemorySettings};
use crate::app_storage::{Secrets, Value, names};
use crate::test_http::{Reply, Request, TestServer};

mod client;
mod counts;
mod leaving;
mod profile;
mod renewed;
mod start;

/// The app, and the stores it keeps things in.
struct App {
    session: Arc<AppSession>,
    settings: MemorySettings,
    vault: MemorySecrets,
}

/// An app that was just installed. It asks no server whether it is there.
fn app() -> App {
    let vault = MemorySecrets::default();
    app_with(
        Box::new(InMemory::default()),
        Box::new(vault.clone()),
        vault,
    )
}

/// An app whose list and secrets go through these; `vault` holds the secrets in the end.
fn app_with(place: Box<dyn Place>, secrets: Box<dyn Secrets>, vault: MemorySecrets) -> App {
    let settings = MemorySettings::default();
    let stores: &'static Stores = Box::leak(Box::new(Stores {
        settings: Box::new(settings.clone()),
        secrets,
        folder: Err(StoreError(0)),
    }));
    let list = SavedList::empty(place).unwrap();
    let device = vec![("X-Silo-Device-Id".into(), "device".into())];
    let session = AppSession::new(stores, list, device);
    session.set_on_screen(false);
    App {
        session,
        settings,
        vault,
    }
}

impl App {
    /// A server without encryption, which the viewer agreed to use.
    fn uses(&self, server: &TestServer) -> String {
        let address = to_base_url(&server.base);
        self.session.list.approve_http(&address).unwrap();
        (self.session.list)
            .add_and_activate(&address, None, None)
            .unwrap();
        address
    }

    /// Somebody new on the active server, whose tokens are "<name> refresh" and "<name> access" and last long.
    fn add(&self, name: &str) -> SavedAccount {
        let list = &self.session.list;
        let server = active(&list.state()).unwrap().id.clone();
        list.activate_account(&server, None).unwrap();
        let account = list.adopt_sign_in(Some(format!("u-{name}")), Some(name.into()));
        let account = account.unwrap();
        list.update_account(&account.id, |account| {
            account.access_token_expires_at = moment::text(4_000_000_000_000);
        })
        .unwrap();
        let key = &account.credential_key;
        (self.vault).put(names::REFRESH_TOKEN, key, &format!("{name} refresh"));
        (self.vault).put(names::ACCESS_TOKEN, key, &format!("{name} access"));
        self.account(&account.id).unwrap()
    }

    fn account(&self, id: &str) -> Option<SavedAccount> {
        let state = self.session.list.state();
        state.accounts.iter().find(|a| a.id == id).cloned()
    }

    /// Opens a saved account as the pages do: its login comes from the vault.
    fn open(&self, account: &SavedAccount) -> Arc<ApiSession> {
        let id = Some(account.id.clone());
        (self.session)
            .switch_account(&account.server_id, id)
            .unwrap();
        self.client()
    }

    /// A client for the open account.
    fn client(&self) -> Arc<ApiSession> {
        let server = active(&self.session.list.state()).unwrap().url.clone();
        self.session.open_saved(&server).unwrap();
        self.session.connect(&server).unwrap()
    }

    /// Access token, refresh token and proof in the vault.
    fn stored(&self, account: &SavedAccount) -> [Option<String>; 3] {
        let kinds = [
            names::ACCESS_TOKEN,
            names::REFRESH_TOKEN,
            names::PROFILE_PROOF,
        ];
        kinds.map(|kind| self.vault.read(kind, &account.credential_key))
    }
}

fn sign_in(client: &ApiSession) -> &Arc<SignIn> {
    client.sign_in().unwrap()
}

/// Notes what it hears.
#[derive(Clone, Default)]
struct Hears {
    news: Arc<Mutex<Vec<News>>>,
    over: Arc<Mutex<Vec<Arc<SignIn>>>>,
}

impl Listener for Hears {
    fn heard(&self, news: News) {
        lock(&self.news).push(news);
    }

    fn login_over(&self, sign_in: &Arc<SignIn>) {
        lock(&self.over).push(sign_in.clone());
    }
}

fn shown(name: &str) -> Shown {
    Shown {
        name: some(name),
        picture: some("https://example.com/picture.png"),
    }
}

fn some(text: &str) -> Option<String> {
    Some(text.to_owned())
}

/// Access and refresh token of the login.
fn held(client: &ApiSession) -> Option<(Option<String>, String)> {
    let kept = sign_in(client).kept()?;
    Some((kept.access_token, kept.refresh_token))
}

fn json(body: impl Into<String>) -> Reply {
    Reply::Full {
        status: 200,
        headers: vec![("Content-Type".into(), "application/json".into())],
        body: body.into().into_bytes(),
    }
}

/// Tokens for a renewal of `sent`: it becomes "<sent> 2", with the access token "new".
fn renewed(sent: &str) -> Reply {
    json(format!(
        r#"{{"access_token":"new","refresh_token":"{sent} 2","expires_in":3600}}"#
    ))
}

fn refresh_token_of(request: &Request) -> String {
    let body: serde_json::Value = serde_json::from_slice(&request.body).unwrap();
    body["refresh_token"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

fn is_renewal(request: &Request) -> bool {
    request.path().ends_with("/auth/refresh")
}

fn bearer(request: &Request) -> Option<&str> {
    let mut headers = request.headers.iter();
    let header = headers.find(|(name, _)| name.eq_ignore_ascii_case("Authorization"))?;
    header.1.strip_prefix("Bearer ")
}

/// The path and the bearer of each request but for what everybody may ask, in their order.
fn asked(server: &TestServer) -> Vec<(String, Option<String>)> {
    let requests = server.requests().into_iter();
    let of_viewer = requests.filter(|request| !request.path().contains("/system/"));
    let shown = |request: Request| {
        let path = request.path().replace("/api/v2/", "");
        (path, bearer(&request).map(str::to_owned))
    };
    of_viewer.map(shown).collect()
}

/// Holds the answers of a server back until it is opened.
#[derive(Clone, Default)]
struct Gate(Arc<std::sync::atomic::AtomicBool>);

impl Gate {
    fn open(&self) {
        self.0.store(true, std::sync::atomic::Ordering::Release);
    }

    fn wait(&self) {
        wait_until("the gate", || {
            self.0.load(std::sync::atomic::Ordering::Acquire)
        });
    }
}

fn wait_until(what: &str, is_it: impl Fn() -> bool) {
    let end = Instant::now() + Duration::from_secs(10);
    while !is_it() {
        assert!(Instant::now() < end, "never: {what}");
        std::thread::sleep(Duration::from_millis(2));
    }
}
