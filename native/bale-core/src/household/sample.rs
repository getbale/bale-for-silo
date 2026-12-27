//! Made-up profiles for the debug server's previews: they are changed like real ones, and nobody's are touched.

use std::collections::HashMap;

use serde_json::Value;

use super::{Libraries, Manager, Member, Members};
use crate::account_calls::profiles::{PinArguments, Profile, UserLibrary};
use crate::api::ApiError;
use crate::avatar_presets::parse;

const PRIMARY: &str = "fixture-primary";
const PIN: &str = "1234";
const PROVEN: &str = "fixture-proof";
const UNKNOWN: ApiError = ApiError::Invalid("no such profile");
const PRIMARY_STAYS: ApiError = ApiError::Invalid("the primary profile stays");

pub struct Sample {
    profiles: Vec<Profile>,
    pins: HashMap<String, String>,
    made: usize,
}

fn text(text: &str) -> Option<String> {
    Some(text.to_owned())
}

pub fn manager() -> Manager {
    Manager {
        id: PRIMARY.to_owned(),
        proof: text(PROVEN),
    }
}

pub fn libraries() -> Libraries {
    let library = |id, name, kind, order| UserLibrary {
        id: text(id),
        name: text(name),
        kind: text(kind),
        sort_order: Some(order),
    };
    super::libraries(vec![
        library("fixture-movies", "Movies", "movies", 0),
        library("fixture-shows", "TV Shows", "shows", 1),
        library("fixture-books", "Books", "books", 2),
    ])
}

fn member(profile: &Profile) -> Member {
    let preset = parse(profile.avatar.as_deref());
    Member {
        picture: preset.and_then(|preset| preset.picture()),
        profile: profile.clone(),
    }
}

impl Sample {
    pub fn new() -> Self {
        let primary = Profile {
            id: text(PRIMARY),
            name: text("Alex"),
            is_primary: Some(true),
            has_pin: Some(true),
            avatar: text("preset:dicebear:bottts-neutral:cosmic-otter"),
            ..Profile::default()
        };
        let viewer = Profile {
            id: text("fixture-viewer"),
            name: text("Sam"),
            avatar: text("preset:dicebear:fun-emoji:pepper-pebble"),
            ..Profile::default()
        };
        let child = Profile {
            id: text("fixture-child"),
            name: text("Kids"),
            is_child: Some(true),
            max_content_rating: text("PG"),
            library_restrictions_enabled: Some(true),
            allowed_library_ids: Some(vec![text("fixture-movies")]),
            avatar: text("preset:dicebear:pixel-art-neutral:bubble-fox"),
            ..Profile::default()
        };
        Self {
            profiles: vec![primary, viewer, child],
            pins: HashMap::from([(PRIMARY.to_owned(), PIN.to_owned())]),
            made: 0,
        }
    }

    pub fn members(&self) -> Members {
        Members {
            all: self.profiles.iter().map(member).collect(),
            limit: None,
        }
    }

    pub fn check_pin(&self, pin: &PinArguments) -> Option<String> {
        let is_right = self.pins.get(&pin.id) == Some(&pin.pin);
        is_right.then(|| PROVEN.to_owned())
    }

    pub fn create(&mut self, body: &str) -> Member {
        self.made += 1;
        let mut profile = Profile {
            id: Some(format!("fixture-created-{}", self.made)),
            ..Profile::default()
        };
        self.fill(&mut profile, body);
        let made = member(&profile);
        self.profiles.push(profile);
        made
    }

    pub fn update(&mut self, id: &str, body: &str) -> Result<Member, ApiError> {
        let at = self.index_of(id)?;
        let mut profile = self.profiles[at].clone();
        self.fill(&mut profile, body);
        let changed = member(&profile);
        self.profiles[at] = profile;
        Ok(changed)
    }

    pub fn delete(&mut self, id: &str) -> Result<(), ApiError> {
        let at = self.index_of(id)?;
        if !member(&self.profiles[at]).can_be_deleted() {
            return Err(PRIMARY_STAYS);
        }
        self.profiles.remove(at);
        self.pins.remove(id);
        Ok(())
    }

    fn index_of(&self, id: &str) -> Result<usize, ApiError> {
        let mut profiles = self.profiles.iter();
        let at = profiles.position(|profile| profile.id.as_deref() == Some(id));
        at.ok_or(UNKNOWN)
    }

    /// As the server does: a null takes something away, and what is left out stays.
    fn fill(&mut self, profile: &mut Profile, body: &str) {
        let body: Value = serde_json::from_str(body).unwrap_or_default();
        let has = |key: &str| body.get(key).is_some();
        let text = |key: &str| body[key].as_str().map(str::to_owned);
        if let Some(name) = body["name"].as_str() {
            profile.name = Some(name.trim().to_owned());
        }
        if has("avatar") {
            profile.avatar = text("avatar");
        }
        if has("pin") {
            let id = profile.id.clone().unwrap_or_default();
            let pin = text("pin").filter(|pin| !pin.is_empty());
            profile.has_pin = Some(pin.is_some());
            match pin {
                Some(pin) => self.pins.insert(id, pin),
                None => self.pins.remove(&id),
            };
        }
        if has("is_child") {
            profile.is_child = body["is_child"].as_bool();
        }
        if has("max_content_rating") {
            profile.max_content_rating = text("max_content_rating");
        }
        if has("library_restrictions_enabled") {
            profile.library_restrictions_enabled = body["library_restrictions_enabled"].as_bool();
        }
        if let Some(allowed) = body["allowed_library_ids"].as_array() {
            let ids = allowed.iter().map(|id| id.as_str().map(str::to_owned));
            profile.allowed_library_ids = Some(ids.collect());
        }
        if has("subtitle_mode") {
            profile.subtitle_mode = text("subtitle_mode");
        }
    }
}
