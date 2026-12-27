//! The account's profiles, and the libraries they can be given.

use serde::{Deserialize, Serialize};
use serde_json::json;

use super::ask;
use crate::api::answer::{self, Document};
use crate::api::{Api, ApiError, Rules, encoded};
use crate::dotnet::is_blank;

/// The failures of a profile's changes that openapi.json has a problem document for.
const CHANGE_PROBLEMS: [u16; 13] = [
    400, 401, 403, 404, 406, 408, 409, 413, 415, 422, 429, 500, 503,
];

#[derive(Clone, Default, PartialEq, Serialize)]
pub struct Profile {
    pub id: Option<String>,
    pub name: Option<String>,
    pub avatar: Option<String>,
    pub avatar_url: Option<String>,
    pub has_pin: Option<bool>,
    pub is_primary: Option<bool>,
    pub is_child: Option<bool>,
    pub max_content_rating: Option<String>,
    pub library_restrictions_enabled: Option<bool>,
    pub allowed_library_ids: Option<Vec<Option<String>>>,
    pub quality_preference: Option<String>,
    pub language: Option<String>,
    pub subtitle_language: Option<String>,
    pub subtitle_mode: Option<String>,
    pub show_forced_subtitles: Option<bool>,
}

impl From<&Document> for Profile {
    fn from(answer: &Document) -> Self {
        Profile {
            id: answer.get("id"),
            name: answer.get("name"),
            avatar: answer.get("avatar"),
            avatar_url: answer.get("avatar_url"),
            has_pin: answer.get("has_pin"),
            is_primary: answer.get("is_primary"),
            is_child: answer.get("is_child"),
            max_content_rating: answer.get("max_content_rating"),
            library_restrictions_enabled: answer.get("library_restrictions_enabled"),
            allowed_library_ids: answer.texts("allowed_library_ids"),
            quality_preference: answer.get("quality_preference"),
            language: answer.get("language"),
            subtitle_language: answer.get("subtitle_language"),
            subtitle_mode: answer.get("subtitle_mode"),
            show_forced_subtitles: answer.get("show_forced_subtitles"),
        }
    }
}

#[derive(Serialize)]
pub struct Profiles {
    pub profiles: Vec<Profile>,
    /// How many the account can have.
    pub max_profiles: Option<i64>,
}

pub fn list(api: Api) -> Result<Profiles, ApiError> {
    let problems = [400, 401, 403, 404, 406, 422, 429, 500, 503];
    let path = "/api/v2/profiles";
    let answer = ask(api, &Rules::USUAL, "GET", path, b"", &problems)?.unwrap_or_default();
    Ok(Profiles {
        profiles: answer.list("items").iter().map(Profile::from).collect(),
        max_profiles: answer.get("max_profiles"),
    })
}

#[derive(Serialize)]
pub struct UserLibrary {
    pub id: Option<String>,
    pub name: Option<String>,
    #[serde(rename = "type")]
    pub kind: Option<String>,
    pub sort_order: Option<i64>,
}

/// In their order, those without one first. None when the server answers with nothing: that lets no closed profile back in
/// (`SiloClient.ClosedProfile`).
pub fn libraries(api: Api) -> Result<Option<Vec<UserLibrary>>, ApiError> {
    let problems = [400, 401, 403, 404, 406, 422, 429, 500, 503];
    let path = "/api/v2/user/libraries";
    let answer = ask(api, &Rules::USUAL, "GET", path, b"", &problems)?;
    Ok(answer.map(|answer| {
        let libraries = answer.list("items");
        let mut libraries: Vec<_> = libraries
            .iter()
            .map(|library| UserLibrary {
                id: library.get("id"),
                name: library.get("name"),
                kind: library.get("type"),
                sort_order: library.get("sort_order"),
            })
            .collect();
        libraries.sort_by_key(|library| library.sort_order);
        libraries
    }))
}

#[derive(Deserialize)]
pub struct PinArguments {
    pub id: String,
    pub pin: String,
}

/// The proof that the PIN is right, or None when it isn't.
pub fn verify_pin(api: Api, arguments: &PinArguments) -> Result<Option<String>, ApiError> {
    let path = format!("{}/verify-pin", path(&arguments.id));
    let body = json!({ "pin": arguments.pin }).to_string();
    let problems = [400, 401, 403, 404, 406, 408, 413, 415, 422, 429, 500, 503];
    let answer = ask(
        api,
        &Rules::USUAL,
        "POST",
        &path,
        body.as_bytes(),
        &problems,
    )?;
    let answer = answer.unwrap_or_default();
    let proof: Option<String> = answer.get("profile_token");
    let valid = answer.get("valid") == Some(true);
    Ok(proof.filter(|proof| valid && !is_blank(Some(proof))))
}

/// The bodies are JSON (`ProfileForm::creation` and `ProfileForm::change`), sent as it is: what a change leaves out and what it sets
/// to null are two things.
#[derive(Deserialize)]
pub struct CreateArguments {
    pub body: String,
}

#[derive(Deserialize)]
pub struct UpdateArguments {
    pub id: String,
    pub body: String,
}

#[derive(Deserialize)]
pub struct DeleteArguments {
    pub id: String,
}

/// None when the server doesn't show what it made.
pub fn create(api: Api, arguments: &CreateArguments) -> Result<Option<Profile>, ApiError> {
    let body = arguments.body.as_bytes();
    let path = "/api/v2/profiles";
    let answer = ask(api, &Rules::ONCE, "POST", path, body, &CHANGE_PROBLEMS)?;
    Ok(answer.as_ref().map(Profile::from))
}

/// None when the server doesn't show what it made of the profile.
pub fn update(api: Api, arguments: &UpdateArguments) -> Result<Option<Profile>, ApiError> {
    let path = path(&arguments.id);
    let body = arguments.body.as_bytes();
    let answer = ask(api, &Rules::ONCE, "PATCH", &path, body, &CHANGE_PROBLEMS)?;
    Ok(answer.as_ref().map(Profile::from))
}

pub fn delete(api: Api, arguments: &DeleteArguments) -> Result<(), ApiError> {
    let answer = api.answer(&Rules::ONCE, "DELETE", &path(&arguments.id), &[], b"")?;
    answer::accept(&answer, &[400, 401, 403, 404, 406, 409, 422, 429, 500, 503])
}

fn path(id: &str) -> String {
    format!("/api/v2/profiles/{}", encoded(id))
}
