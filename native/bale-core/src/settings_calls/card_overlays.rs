//! The badges on cards: the profile's own choices, and what the server gives everyone (in C#:
//! `SiloClient.ReadCardOverlaysAsync`).

use std::panic::resume_unwind;

use serde::Deserialize;
use serde_json::value::RawValue;

use super::effective;
use crate::api::{Api, ApiError};
use crate::card_overlay::{CardOverlayPreferencesData, FromResponsesArgs, from_responses};

#[derive(Deserialize)]
pub struct CardOverlayArguments {
    /// Someone watches, who may have chosen otherwise than the server.
    pub has_profile: bool,
}

pub fn card_overlays(
    api: Api,
    arguments: &CardOverlayArguments,
) -> Result<CardOverlayPreferencesData, ApiError> {
    let (config, chosen) = std::thread::scope(|scope| {
        let chosen = scope.spawn(|| match arguments.has_profile {
            true => {
                let keys = ["ui.card_overlays", "ui.card_overlays_enabled"];
                document(effective(api, &keys))
            }
            false => Ok(None),
        });
        let config = document(api.get_bytes("/api/v2/settings/overlay-config", &[]));
        let chosen = chosen.join().unwrap_or_else(|panic| resume_unwind(panic));
        (config, chosen)
    });
    Ok(from_responses(&FromResponsesArgs {
        config: config?,
        effective: chosen?,
    }))
}

/// None from a server that doesn't know the route or the settings.
fn document(answer: Result<Vec<u8>, ApiError>) -> Result<Option<Box<RawValue>>, ApiError> {
    match answer {
        Ok(json) => serde_json::from_slice(&json).map_err(|_| ApiError::Unreadable),
        Err(ApiError::Refused(refusal)) if matches!(refusal.status, 404 | 501) => Ok(None),
        Err(error) => Err(error),
    }
}
