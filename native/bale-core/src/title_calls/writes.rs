//! What the viewer changes on a title: their flags, and the tracks its next playback starts with. The writes have no
//! result.

use serde::Deserialize;
use serde::de::IgnoredAny;
use serde_json::Value;

use crate::api::{Api, ApiError, encoded};

#[derive(Deserialize)]
pub struct FavoriteArguments {
    id: String,
}

/// For an episode, whose list doesn't say.
pub fn is_favorite(api: Api, arguments: &FavoriteArguments) -> Result<bool, ApiError> {
    let path = format!("/api/v2/favorites/{}", encoded(&arguments.id));
    match api.get_bytes(&path, &[]) {
        Ok(entry) if entry.is_empty() => Ok(false),
        // A page of a proxy is no entry.
        Ok(entry) => match serde_json::from_slice::<IgnoredAny>(&entry) {
            Ok(_) => Ok(true),
            Err(_) => Err(ApiError::Unreadable),
        },
        Err(ApiError::Refused(refusal)) if refusal.status == 404 => Ok(false),
        Err(error) => Err(error),
    }
}

#[derive(Deserialize)]
pub struct FlagArguments {
    id: String,
    flag: Flag,
    on: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Flag {
    Watchlist,
    Favorite,
    /// Of a season or a series: all its episodes.
    Watched,
}

pub fn set_flag(api: Api, arguments: &FlagArguments) -> Result<(), ApiError> {
    let flags = match arguments.flag {
        Flag::Watchlist => "watchlist",
        Flag::Favorite => "favorites",
        Flag::Watched => "watched",
    };
    let path = format!("/api/v2/{flags}/{}", encoded(&arguments.id));
    match arguments.flag {
        _ if !arguments.on => api.delete(&path),
        Flag::Watched => api.post_bytes(&path, &[], b"").map(drop),
        Flag::Watchlist | Flag::Favorite => api.put(&path, b""),
    }
}

#[derive(Deserialize)]
pub struct TrackChoiceArguments {
    /// The movie or the series.
    owner_id: String,
    kind: TrackKind,
    /// As track_preferences.rs makes it; null takes the choice back.
    body: Option<Value>,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum TrackKind {
    Audio,
    Subtitles,
}

pub fn choose_track(api: Api, arguments: &TrackChoiceArguments) -> Result<(), ApiError> {
    let choices = match arguments.kind {
        TrackKind::Audio => "audio-prefs",
        TrackKind::Subtitles => "subtitle-prefs",
    };
    let path = format!("/api/v2/{choices}/{}", encoded(&arguments.owner_id));
    match &arguments.body {
        Some(body) => api.put(&path, body.to_string().as_bytes()),
        None => api.delete(&path),
    }
}
