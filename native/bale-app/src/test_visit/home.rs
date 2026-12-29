//! The app's session on a device of the test's own, with a server that says little.

use std::sync::Arc;

use bale_core::api_session::ApiSession;
use bale_core::app_session::saved_list::{InMemory, SavedList, active};
use bale_core::app_session::{AppSession, Shown};
use bale_core::app_storage::{Stores, device, memory, sign_ins};
use bale_core::saved_servers::{SavedAccount, to_base_url};
use bale_core::test_http::{Reply, Request, TestServer};

use crate::session_calls::Sessions;

pub struct Home {
    pub sessions: Sessions,
    pub server: TestServer,
    /// Its address, as it is saved.
    pub address: String,
}

/// A server that has none of what it is asked for.
pub fn silent(_: &Request) -> Reply {
    Reply::status(404)
}

impl Home {
    /// The viewer agreed to use the server without encryption, and it is the open one. Nobody is signed in.
    pub fn new(answer: impl Fn(&Request) -> Reply + Send + Sync + 'static) -> Self {
        let stores: &'static Stores = Box::leak(Box::new(memory::open()));
        let list = SavedList::empty(Box::new(InMemory::default())).unwrap();
        let device = vec![("X-Silo-Device-Id".to_owned(), "device".to_owned())];
        let app = AppSession::new(stores, list, device);
        // It doesn't ask the server by itself whether it is there.
        app.set_on_screen(false);
        let server = TestServer::start(answer);
        let address = to_base_url(&server.base);
        app.list.approve_http(&address).unwrap();
        app.list.add_and_activate(&address, None, None).unwrap();
        let sessions = Sessions {
            app: Some(app),
            made_up: None,
        };
        Self {
            sessions,
            server,
            address,
        }
    }

    /// Alex is signed in as "p1", which is shown as Alex.
    pub fn signed_in(answer: impl Fn(&Request) -> Reply + Send + Sync + 'static) -> Self {
        let home = Self::new(answer);
        home.add("alex");
        home.connect();
        let shown = Shown {
            name: Some("Alex".to_owned()),
            picture: Some("https://example.com/alex.png".to_owned()),
        };
        home.app().open_profile("p1", None, shown).unwrap();
        home
    }

    pub fn app(&self) -> &Arc<AppSession> {
        self.sessions.app.as_ref().unwrap()
    }

    pub fn stores(&self) -> &'static Stores {
        self.app().stores()
    }

    pub fn server_id(&self) -> String {
        active(&self.app().list.state()).unwrap().id.clone()
    }

    /// Somebody new on the open server, whose login is saved. It is the open account then.
    pub fn add(&self, name: &str) -> SavedAccount {
        let list = &self.app().list;
        list.activate_account(&self.server_id(), None).unwrap();
        let account = list.adopt_sign_in(Some(format!("u-{name}")), Some(name.to_owned()));
        let account = account.unwrap();
        (list.update_account(&account.id, |account| {
            account.access_token_expires_at = Some("2099-01-01T00:00:00Z".to_owned());
        }))
        .unwrap();
        let key = &account.credential_key;
        sign_ins::keep_refresh_token(self.stores(), key, &format!("{name} refresh")).unwrap();
        sign_ins::keep_access_token(self.stores(), key, Some(&format!("{name} access"))).unwrap();
        account
    }

    /// Goes on as the open account.
    pub fn connect(&self) -> Arc<ApiSession> {
        self.app().open_saved(&self.address).unwrap();
        self.app().connect(&self.address).unwrap()
    }

    pub fn client(&self) -> Arc<ApiSession> {
        self.app().client().unwrap()
    }

    pub fn profile(&self) -> Option<String> {
        self.client().sign_in()?.known().profile
    }

    pub fn has_login(&self, account: &SavedAccount) -> bool {
        sign_ins::has_session(self.stores(), &account.credential_key)
    }

    pub fn opens_last_profile(&self) -> bool {
        device::opens_last_profile(self.stores()).unwrap()
    }
}

/// An answer that is JSON.
pub fn json(body: &serde_json::Value) -> Reply {
    Reply::Full {
        status: 200,
        headers: vec![("Content-Type".into(), "application/json".into())],
        body: body.to_string().into_bytes(),
    }
}
