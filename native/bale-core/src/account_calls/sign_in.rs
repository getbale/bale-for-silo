//! Signing in with a name and a password (`PasswordSignIn` in C#). Neither call follows a redirect: a password must not
//! reach another host, not even on a home network.

use serde::{Deserialize, Serialize};
use serde_json::json;

use super::ask;
use super::session::Tokens;
use crate::api::answer::Document;
use crate::api::{Api, ApiError, Rules};

/// The ways to sign in that a server offers.
#[derive(Serialize)]
pub struct SignInOptions {
    password_available: bool,
    /// The service that signs people in on a page of its own.
    provider_name: Option<String>,
    /// The directory whose passwords the server takes, besides its own.
    directory_name: Option<String>,
}

/// A server that doesn't say takes passwords.
pub fn providers(api: Api) -> Result<SignInOptions, ApiError> {
    let problems = [400, 406, 422, 500, 503];
    let path = "/api/v2/auth/providers";
    let answer = ask(api, &Rules::NO_REDIRECTS, "GET", path, b"", &problems)?.unwrap_or_default();
    let providers = answer.list("items");
    let name_of_first = |wanted: fn(&Document) -> bool| {
        let provider = providers.iter().find(|provider| wanted(provider));
        provider.and_then(|provider| provider.get("display_name"))
    };
    Ok(SignInOptions {
        password_available: answer.get("password_login").unwrap_or(true),
        provider_name: name_of_first(|provider| is(provider, "mode", "oauth")),
        directory_name: name_of_first(|provider| {
            is(provider, "mode", "credentials") && !is(provider, "id", "local")
        }),
    })
}

fn is(provider: &Document, field: &str, value: &str) -> bool {
    provider.get::<String>(field).as_deref() == Some(value)
}

#[derive(Deserialize)]
pub struct PasswordArguments {
    username: String,
    password: String,
}

/// Sent once: a second try after a lost answer could open a second session.
pub fn password(api: Api, arguments: &PasswordArguments) -> Result<Option<Tokens>, ApiError> {
    let body = json!({ "username": arguments.username, "password": arguments.password });
    let body = body.to_string();
    let problems = [400, 401, 403, 406, 408, 409, 413, 415, 422, 429, 500, 503];
    let path = "/api/v2/auth/login";
    let answer = ask(api, &Rules::LOGIN, "POST", path, body.as_bytes(), &problems)?;
    Ok(answer.as_ref().map(Tokens::with_account))
}
