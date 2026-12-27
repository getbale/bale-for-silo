//! Servers and accounts on this Xbox, for the pages about them.

use bale_core::saved_servers::{SavedAccount, SavedServer, SavedServerState};
use bale_core::test_http::Reply;
use serde_json::json;

use super::{Library, attach};
use crate::host::Attach;

/// For a page that asks no server.
pub struct NoServer;

impl Library for NoServer {
    fn answer(&self, target: &str, _: &[u8]) -> Reply {
        panic!("the page asks no server: {target}");
    }
}

fn server(id: &str, name: Option<&str>) -> SavedServer {
    serde_json::from_value(
        json!({ "id": id, "url": format!("https://{id}.example"), "fetched_name": name }),
    )
    .unwrap()
}

/// `added`: accounts are in the order they were added in.
pub fn account(id: &str, server: &str, added: i64) -> SavedAccount {
    serde_json::from_value(
        json!({ "id": id, "server_id": server, "credential_key": "key",
        "username": id, "added_at_epoch_ms": added }),
    )
    .unwrap()
}

/// Two servers: the open one with an account that is open and one whose login is over, and one with a single account.
pub fn household() -> SavedServerState {
    let mut sam = account("sam", "first", 1);
    sam.profile_count = Some(1234);
    let mut robin = account("robin", "first", 2);
    robin.needs_sign_in = true;
    let mut alex = account("alex", "second", 1);
    alex.profile_count = Some(1);
    SavedServerState {
        entries: vec![server("second", None), server("first", Some("Straße"))],
        accounts: vec![alex, robin, sam],
        active_server_id: Some("first".to_owned()),
        active_account_id: Some("sam".to_owned()),
        approved_http_origins: Vec::new(),
    }
}

pub fn with(saved: &SavedServerState) -> Attach {
    let mut attach = attach();
    attach.saved = Some(saved.clone());
    attach
}
