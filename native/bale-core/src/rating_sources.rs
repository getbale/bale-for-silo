//! Whose ratings the server shows (RatingsCapabilityApi.kt) as a call of `abi_api.rs`: a list is sorted by no other's.

use serde::Serialize;

use crate::api::{Api, ApiError};
use crate::catalog::wire::RatingsCapability;
use crate::dotnet::trim_lower;
use crate::page_calls::read_answer;

#[derive(Serialize)]
pub struct Shown {
    pub sources: Vec<String>,
}

pub fn shown(api: Api) -> Result<Shown, ApiError> {
    let answer = api.get_bytes("/api/v2/capabilities/ratings", &[])?;
    Ok(Shown {
        sources: sources(read_answer(&answer)?),
    })
}

/// The sources count only while the capability is available.
fn sources(capability: RatingsCapability) -> Vec<String> {
    if trim_lower(capability.state.as_deref()).as_deref() != Some("available") {
        return Vec::new();
    }
    let sources = capability.sources.unwrap_or_default().into_iter();
    sources
        .filter_map(|source| source.source)
        .filter(|name| !name.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(answer: &str) -> Vec<String> {
        sources(read_answer(answer.as_bytes()).unwrap())
    }

    #[test]
    fn only_an_available_capability_shows_its_sources() {
        let sources = r#""sources":[{"source":"imdb","name":"IMDb"},{"source":""},{"name":"x"},7,{"source":"rt_critic"}]"#;
        for state in ["available", " Available "] {
            let answer = format!(r#"{{"allowed":true,"state":"{state}",{sources}}}"#);
            assert_eq!(read(&answer), ["imdb", "rt_critic"], "{state}");
        }
        for state in ["disabled", "not_configured", "unsupported", "later", ""] {
            assert!(
                read(&format!(r#"{{"state":"{state}",{sources}}}"#)).is_empty(),
                "{state}"
            );
        }
        for answer in [
            "",
            "null",
            "{}",
            r#"{"state":"available"}"#,
            &format!("{{{sources}}}"),
        ] {
            assert!(read(answer).is_empty(), "{answer}");
        }
    }
}
