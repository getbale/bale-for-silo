//! What a server tells everyone, as calls of `abi_api.rs`: whether it is a Silo server Bale can use, its version, its
//! identity, its name and mark. C# only reads the last of these (`ServerBranding`). No login goes with them,
//! and no answer is an answer too: only the caller's end is an error.
//!
//! An address that somebody typed or that the network offers may be anything. It can't send Bale elsewhere and can't keep it
//! busy (`Rules::UNKNOWN_SERVER`). The server Bale is connected to may redirect.

use serde::Serialize;
use serde_json::Value;

use crate::api::{Api, ApiError, Rules};
use crate::catalog::wire::readable;
use crate::hls::split_url;
use crate::http_redirect::resolve;
use crate::http_request::{Failure, Response};

mod setup;
pub use setup::{Contract, Outcome, SetupAnswer, SetupArguments, setup};

const INFO: &str = "/api/v2/system/info";
const IDENTITY: &str = "/api/v2/system/identity";
const BRANDING: &str = "/api/v2/theme/branding";

/// The headers for what a server tells everyone: they say nothing of who asks, and want the server's own answer, not a
/// proxy's copy.
pub(crate) fn uncached() -> Vec<(String, String)> {
    vec![("Cache-Control".into(), "no-store, no-cache".into())]
}

/// The answer to one question, or why no whole one came.
type Reply = Result<Response, Failure>;

fn ask(api: Api, rules: &Rules, path: &str) -> Result<Reply, ApiError> {
    match api.answer(rules, "GET", path, &[], b"") {
        Ok(answer) => Ok(Ok(answer.response)),
        Err(ApiError::NoAnswer(failure)) => Ok(Err(failure)),
        Err(error) => Err(error),
    }
}

/// The JSON of an answer. Null when it holds none, or was cut because it was too long.
fn document(response: &Response) -> Value {
    if response.truncated {
        return Value::Null;
    }
    // As .NET reads text: a byte that is no UTF-8 costs only itself.
    let body = String::from_utf8_lossy(&response.body);
    let body = body.strip_prefix('\u{feff}').unwrap_or(&body);
    serde_json::from_slice(&readable(body.as_bytes())).unwrap_or_default()
}

/// The JSON of a 2xx answer, else null.
fn facts(api: Api, rules: &Rules, path: &str) -> Result<Value, ApiError> {
    let reply = ask(api, rules, path)?;
    Ok(good(&reply).map_or(Value::Null, document))
}

fn good(reply: &Reply) -> Option<&Response> {
    let response = reply.as_ref().ok()?;
    (200..300).contains(&response.status).then_some(response)
}

fn text<'a>(document: &'a Value, name: &str) -> Option<&'a str> {
    document.get(name)?.as_str()
}

/// All that API v2 says of itself (ApiV2Models.kt). A proxy's own 200 and another contract don't.
fn is_v2(info: &Value) -> bool {
    let has = |document: Option<&Value>, name| document.is_some_and(|d| text(d, name).is_some());
    let links = info.get("links");
    info.get("api_major").and_then(Value::as_i64) == Some(2)
        && has(Some(info), "server_version")
        && has(Some(info), "contract_digest")
        && has(links, "openapi")
        && has(links, "capabilities")
}

/// Whether the server Bale is connected to is there, and still one it can use (ApiV2Probe.kt, `probeFresh`).
pub fn info(api: Api) -> Result<bool, ApiError> {
    let reply = ask(api, &Rules::PUBLIC, INFO)?;
    Ok(reply.is_ok_and(|response| response.status == 200 && is_v2(&document(&response))))
}

/// The build a server runs: a short revision, perhaps with "+dirty", or "unavailable". The server calls it diagnostic, so it
/// is for the log and reports, and nothing depends on it.
pub fn version(api: Api) -> Result<Option<String>, ApiError> {
    let info = facts(api, &Rules::UNKNOWN_SERVER, INFO)?;
    let is_plain = |version: &&str| {
        (1..=64).contains(&version.len())
            && version
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b".-+_".contains(&byte))
    };
    let version = text(&info, "server_version").filter(is_plain);
    Ok(version.map(str::to_owned))
}

/// Which server this is, whatever its address.
pub fn identity(api: Api, rules: &Rules) -> Result<Option<String>, ApiError> {
    let identity = facts(api, rules, IDENTITY)?;
    Ok(text(&identity, "server_id").map(str::to_owned))
}

/// What a server calls itself, just as it writes it.
pub fn name(api: Api, rules: &Rules) -> Result<Option<String>, ApiError> {
    let branding = facts(api, rules, BRANDING)?;
    Ok(text(&branding, "server_name").map(str::to_owned))
}

/// How a server presents itself. What it leaves blank is absent.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Branding {
    pub server_name: Option<String>,
    pub mark_url: Option<String>,
    pub accent_color: Option<String>,
}

/// None when the server doesn't say.
pub fn branding(api: Api) -> Result<Option<Branding>, ApiError> {
    let facts = facts(api, &Rules::PUBLIC, BRANDING)?;
    if !facts.is_object() {
        return Ok(None);
    }
    let shown = |name| {
        let value = text(&facts, name)?.trim();
        (!value.is_empty()).then(|| value.to_owned())
    };
    Ok(Some(Branding {
        server_name: shown("server_name"),
        mark_url: shown("mark_url").and_then(|mark| asset(api.server, &mark)),
        accent_color: shown("accent_color"),
    }))
}

/// The address of a picture, if it is on `server` itself (ServerBranding.kt). A path is one below the server's own path, also
/// with a slash before it: behind a proxy the server doesn't know that it has one.
pub fn asset(server: &str, address: &str) -> Option<String> {
    let address = address.trim();
    if address.is_empty() {
        return None;
    }
    let root = format!("{server}/");
    let asset = resolve(&root, address.strip_prefix('/').unwrap_or(address))?;
    let origin = |url: &str| split_url(url).map(|(scheme, _, host, port, _)| (scheme, host, port));
    (origin(&asset)? == origin(&root)?).then_some(asset)
}

#[cfg(test)]
mod tests;
