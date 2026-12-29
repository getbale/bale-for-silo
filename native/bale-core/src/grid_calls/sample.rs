//! What a made-up search of the library finds (`POST /show/search-request/…`): titles without pictures.

use serde_json::json;

use super::cards;
use super::source::Source;
use crate::api::ApiError;
use crate::catalog::grid_list::Read;
use crate::catalog::wire::CatalogPage;
use crate::page_calls::read_answer;

/// All of a search that finds `count` movies.
pub fn sample_titles(source: &Source, count: usize) -> Result<Read, ApiError> {
    let items = (1..=count).map(|number| {
        json!({
            "content_id": format!("sample-{number}"), "type": "movie", "title": format!("Sample Result {number}"),
            "year": 2010 + number, "watched": number == 2,
        })
    });
    let answer = json!({ "items": items.collect::<Vec<_>>() }).to_string();
    let answer: CatalogPage = read_answer(answer.as_bytes())?;
    let items = answer.items.unwrap_or_default();
    Ok(Read {
        next: None,
        digest: format!("sample-{count}"),
        page: Some(cards(items, source, "")),
        total: i64::try_from(count).ok(),
        total_exact: true,
        library_has_items: None,
    })
}
