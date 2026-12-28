//! The two settings that decide what a wide card shows, as the server resolves them for the profile on this device:
//! `ui.title_art` (TitleArtPreferences.swift) and `catalog.hide_unwatched_episode_images` (Android EpisodeSpoilers.kt).

use std::sync::{Arc, Mutex, PoisonError};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::api::{Api, ApiError};
use crate::api_session::ApiSession;
use crate::early_answer::{Early, Taken};

const TITLE_ART: &str = "ui.title_art";
const HIDE_EPISODE_IMAGES: &str = "catalog.hide_unwatched_episode_images";

/// The profile's "episode images" setting, as far as it is known.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EpisodeImages {
    /// Not read: the caller keeps what it knew.
    #[default]
    Unknown,
    Unsupported,
    Show,
    HideUnwatched,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtworkSettings {
    /// None when it could not be read: the caller keeps what it knew.
    pub title_art: Option<bool>,
    pub episode_images: EpisodeImages,
}

impl ArtworkSettings {
    /// These, and what is `known` in place of what could not be read.
    pub fn or(self, known: Self) -> Self {
        Self {
            title_art: self.title_art.or(known.title_art),
            episode_images: match self.episode_images {
                EpisodeImages::Unknown => known.episode_images,
                read => read,
            },
        }
    }
}

/// What the server says about its settings. Remembered while it knows both of them: a server only gains settings.
#[derive(Clone, Copy, Debug)]
struct Contract {
    title_art: bool,
    episode_images: bool,
}

#[derive(Default)]
pub struct KnownContract {
    known: Mutex<Option<Contract>>,
    early: Early<Contract>,
}

impl KnownContract {
    fn known(&self) -> Option<Contract> {
        *self.known.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Asks what the server supports as soon as a login is open: the server says it to an account without a profile too, and the
/// first read of the settings then waits for one answer less. From now on that read waits for this one, which is made by
/// calling the result, on a thread. None: it is known.
pub fn read_contract_early(
    session: Arc<ApiSession>,
) -> Option<impl FnOnce() -> Result<(), ApiError> + Send + 'static> {
    let contract = &session.memory.settings_contract;
    if contract.known().is_some() {
        return None;
    }
    let question = contract.early.begin();
    Some(move || {
        let contract = &session.memory.settings_contract;
        let answer = session.with_login(question.stop(), |api| ask_contract(api, contract));
        let end = answer.as_ref().map(|_| ()).map_err(Clone::clone);
        question.answer(answer);
        end
    })
}

/// Reads both at once. Only a rejected login and the caller's stop are errors; every other failure leaves the values
/// unknown.
pub fn read(api: Api, known: &KnownContract) -> Result<ArtworkSettings, ApiError> {
    match values(api, known) {
        // Without the settings API there is nothing to set: the defaults.
        Err(error) if has_no_settings(&error) => Ok(ArtworkSettings {
            title_art: Some(true),
            episode_images: EpisodeImages::Unsupported,
        }),
        Err(error) if error.is_login_rejected() || matches!(error, ApiError::Stopped) => Err(error),
        Err(_) => Ok(ArtworkSettings {
            title_art: None,
            episode_images: EpisodeImages::Unknown,
        }),
        read => read,
    }
}

fn values(api: Api, known: &KnownContract) -> Result<ArtworkSettings, ApiError> {
    let contract = contract(api, known)?;
    let mut settings = ArtworkSettings {
        title_art: (!contract.title_art).then_some(true),
        episode_images: EpisodeImages::Unsupported,
    };
    let keys: Vec<_> = [
        (contract.title_art, TITLE_ART),
        (contract.episode_images, HIDE_EPISODE_IMAGES),
    ]
    .into_iter()
    .filter_map(|(supported, key)| supported.then_some(("keys", key)))
    .collect();
    if keys.is_empty() {
        return Ok(settings);
    }
    let answer: Value = api.get("/api/v2/settings/values/effective", &keys)?;
    if answer.is_null() {
        return Err(ApiError::Unreadable);
    }
    let value = |key: &str| {
        let items = answer.get("items")?.as_array()?;
        let item = items
            .iter()
            .find(|item| item.get("key").and_then(Value::as_str) == Some(key))?;
        item.get("value")?.as_bool()
    };
    if contract.title_art {
        settings.title_art = Some(value(TITLE_ART) != Some(false));
    }
    if contract.episode_images {
        // Only a JSON true protects (EpisodeSpoilerStore.kt).
        settings.episode_images = if value(HIDE_EPISODE_IMAGES) == Some(true) {
            EpisodeImages::HideUnwatched
        } else {
            EpisodeImages::Show
        };
    }
    Ok(settings)
}

fn contract(api: Api, known: &KnownContract) -> Result<Contract, ApiError> {
    if let Some(contract) = known.known() {
        return Ok(contract);
    }
    match known.early.take(api.stop) {
        // It failed before anybody needed it, maybe long ago: it is asked again.
        Some(Taken {
            answer: Err(error),
            was_awaited: false,
        }) if !has_no_settings(&error) => {}
        Some(taken) => return taken.answer,
        None => {}
    }
    ask_contract(api, known)
}

/// The server is older than the settings API.
fn has_no_settings(error: &ApiError) -> bool {
    matches!(error, ApiError::Refused(refusal) if refusal.status == 404)
}

fn ask_contract(api: Api, known: &KnownContract) -> Result<Contract, ApiError> {
    let answer: Value = api.get("/api/v2/settings/contract/capabilities", &[])?;
    if answer.is_null() {
        return Err(ApiError::Unreadable);
    }
    let batched = answer.get("api_version").and_then(Value::as_i64) == Some(1)
        && answer
            .get("supports_batched_effective")
            .and_then(Value::as_bool)
            == Some(true);
    let revision = answer
        .get("manifest_revision")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    let contract = Contract {
        title_art: batched && revision >= 16,
        episode_images: batched && revision >= 17,
    };
    if contract.episode_images {
        *known.known.lock().unwrap_or_else(PoisonError::into_inner) = Some(contract);
    }
    Ok(contract)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::Stop;
    use crate::test_http::{Reply, TestServer};
    use serde_json::json;

    /// A server that answers the contract with `contract` and the values with `values`.
    fn server(contract: (u16, Value), values: (u16, Value)) -> TestServer {
        TestServer::start(move |request| {
            let (status, body) = if request.path().ends_with("/capabilities") {
                &contract
            } else {
                &values
            };
            Reply::Full {
                status: *status,
                headers: Vec::new(),
                body: body.to_string().into_bytes(),
            }
        })
    }

    fn contract_of(revision: i64) -> Value {
        json!({ "api_version": 1, "manifest_revision": revision, "supports_batched_effective": true })
    }

    fn values(title_art: Value, hide: Value) -> Value {
        json!({ "items": [
            { "key": "other", "value": true },
            { "key": TITLE_ART, "value": title_art },
            { "key": HIDE_EPISODE_IMAGES, "value": hide },
        ] })
    }

    fn settings(server: &TestServer, known: &KnownContract) -> Result<ArtworkSettings, ApiError> {
        read(
            Api {
                server: &server.base,
                headers: &[],
                stop: &Stop::default(),
            },
            known,
        )
    }

    fn of(title_art: Option<bool>, episode_images: EpisodeImages) -> ArtworkSettings {
        ArtworkSettings {
            title_art,
            episode_images,
        }
    }

    #[test]
    fn both_settings_take_one_read_and_the_contract_is_asked_for_once() {
        let server = server(
            (200, contract_of(17)),
            (200, values(json!(false), json!(true))),
        );
        let known = KnownContract::default();
        for _ in 0..2 {
            assert_eq!(
                settings(&server, &known).unwrap(),
                of(Some(false), EpisodeImages::HideUnwatched)
            );
        }
        let targets: Vec<_> = server.requests().into_iter().map(|r| r.target).collect();
        let read = "/api/v2/settings/values/effective?keys=ui.title_art&keys=catalog.hide_unwatched_episode_images";
        assert_eq!(
            targets,
            ["/api/v2/settings/contract/capabilities", read, read]
        );
    }

    #[test]
    fn only_json_booleans_change_the_defaults() {
        let server = server(
            (200, contract_of(17)),
            (200, values(json!("false"), json!("true"))),
        );
        assert_eq!(
            settings(&server, &KnownContract::default()).unwrap(),
            of(Some(true), EpisodeImages::Show)
        );
    }

    #[test]
    fn an_older_server_is_asked_only_for_what_it_knows() {
        let older = server(
            (200, contract_of(16)),
            (200, values(json!(false), json!(true))),
        );
        let known = KnownContract::default();
        assert_eq!(
            settings(&older, &known).unwrap(),
            of(Some(false), EpisodeImages::Unsupported)
        );
        assert!(older.requests()[1].target.ends_with("?keys=ui.title_art"));
        // It may have been updated since: the contract is read again.
        settings(&older, &known).unwrap();
        assert_eq!(older.requests().len(), 4);

        let unbatched = json!({ "api_version": 1, "manifest_revision": 17, "supports_batched_effective": false });
        for contract in [contract_of(15), unbatched, json!({}), json!([])] {
            let server = server((200, contract), (500, json!({})));
            assert_eq!(
                settings(&server, &KnownContract::default()).unwrap(),
                of(Some(true), EpisodeImages::Unsupported)
            );
            assert_eq!(server.requests().len(), 1);
        }
    }

    #[test]
    fn a_failed_read_leaves_the_values_unknown_and_a_missing_api_has_the_defaults() {
        let unknown = of(None, EpisodeImages::Unknown);
        let defaults = of(Some(true), EpisodeImages::Unsupported);
        for (contract, values, expected) in [
            ((500, json!({})), (200, json!({})), unknown),
            ((200, json!(null)), (200, json!({})), unknown),
            ((200, contract_of(17)), (403, json!({})), unknown),
            ((200, contract_of(17)), (200, json!(null)), unknown),
            ((404, json!({})), (200, json!({})), defaults),
            ((200, contract_of(17)), (404, json!({})), defaults),
        ] {
            let server = server(contract, values);
            assert_eq!(
                settings(&server, &KnownContract::default()).unwrap(),
                expected
            );
        }
        let rejected = server((401, json!({})), (200, json!({})));
        let error = settings(&rejected, &KnownContract::default()).unwrap_err();
        assert!(error.is_login_rejected());
    }
}
