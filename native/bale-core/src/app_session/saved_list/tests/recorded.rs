//! A long run of changes to a list, one after the other: what each one leaves, answers and shows, in which order the pages
//! have it, and which page a start would lead to. Recorded from the C# class that did all of this before.

use serde::Deserialize;
use serde_json::json;

use super::rules;
use crate::saved_servers::{SavedAccount, SavedServerState};

#[derive(Deserialize)]
struct Step {
    now: i64,
    change: Change,
    #[serde(default)]
    answer: serde_json::Value,
    state: SavedServerState,
    groups: Vec<Group>,
    route: Route,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Change {
    Add {
        server: String,
        name: Option<String>,
        verified: Option<String>,
    },
    Open {
        server: String,
        account: Option<String>,
    },
    SignIn {
        user: Option<String>,
        name: Option<String>,
        id: String,
    },
    Expire(String),
    Count {
        account: String,
        #[serde(default)]
        profiles: i32,
    },
    Leave {
        account: String,
        #[serde(default)]
        with_server: bool,
    },
    Remove(String),
    Prune(serde::de::IgnoredAny),
}

/// Ids, in the order of the pages.
#[derive(Debug, PartialEq, Deserialize)]
struct Group {
    server: String,
    accounts: Vec<String>,
}

#[derive(Deserialize)]
struct Route {
    #[serde(default)]
    asks: bool,
    /// The accounts with a login in the vault.
    sessions: Vec<String>,
    is: String,
}

fn ids(accounts: &[SavedAccount]) -> Vec<&str> {
    accounts.iter().map(|account| account.id.as_str()).collect()
}

/// The list after the change, and what whoever made it hears.
fn changed(
    state: SavedServerState,
    change: Change,
    now: i64,
) -> (SavedServerState, serde_json::Value) {
    match change {
        Change::Add {
            server,
            name,
            verified,
        } => {
            let state = rules::add_and_activate(state, &server, name, verified, now);
            (state, json!(null))
        }
        Change::Open { server, account } => {
            let state = rules::activate_account(state, &server, account, now);
            (state.unwrap(), json!(null))
        }
        Change::SignIn { user, name, id } => {
            let adopted = rules::adopt_sign_in(state, user, name, now, id).unwrap();
            (adopted.state, json!(adopted.account.id))
        }
        Change::Expire(account) => {
            let state = rules::mark_needs_sign_in(state, &account);
            (state, json!(null))
        }
        Change::Count { account, profiles } => {
            let next = rules::record_profile_count(state.clone(), &account, profiles);
            let is_news = next.is_some();
            (next.unwrap_or(state), json!(is_news))
        }
        Change::Leave {
            account,
            with_server,
        } => {
            let left = rules::remove_account(state, &account, with_server).unwrap();
            (left.state, json!(ids(&left.removed)))
        }
        Change::Remove(server) => {
            let left = rules::remove_server(state, &server);
            (left.state, json!(ids(&left.removed)))
        }
        Change::Prune(_) => {
            let left = rules::remove_accountless_servers(state);
            (left.state, json!(left.removed_count))
        }
    }
}

#[test]
fn a_long_run_of_changes_ends_as_it_did_in_dotnet() {
    let steps = include_str!("../../../../tests/fixtures/saved-server-changes.json");
    let steps: Vec<Step> = serde_json::from_str(steps).unwrap();
    assert_eq!(steps.len(), 220);
    let mut state = SavedServerState::default();
    for (at, step) in steps.into_iter().enumerate() {
        let (next, answer) = changed(state, step.change, step.now);
        assert_eq!(next, step.state, "step {at}");
        assert_eq!(answer, step.answer, "step {at}");
        let groups = rules::groups(&next).into_iter().map(|group| Group {
            server: group.server.id.clone(),
            accounts: ids(&group.accounts)
                .into_iter()
                .map(str::to_owned)
                .collect(),
        });
        assert_eq!(groups.collect::<Vec<_>>(), step.groups, "step {at}");
        let route = rules::route(&next, step.route.asks, &step.route.sessions);
        assert_eq!(format!("{route:?}"), step.route.is, "step {at}");
        state = next;
    }
}
