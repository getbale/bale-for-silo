//! The values the Filter panel offers (in C#: `LibraryLoaderReference.FiltersAsync`, `LibraryFacetsReference`).

use serde::{Deserialize, Serialize};

use crate::api::{Api, ApiError};
use crate::catalog::wire::CatalogFilters;
use crate::page_calls::{Query, read_answer};

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct FacetArguments {
    pub library_id: Option<String>,
    pub collection_id: Option<String>,
    pub user_collection: bool,
    /// "favorites", "watchlist" or absent.
    pub personal_list: Option<String>,
}

/// A list the server doesn't send is empty.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Facets {
    pub genres: Vec<String>,
    pub content_ratings: Vec<String>,
    pub resolutions: Vec<String>,
    pub studios: Vec<String>,
    pub networks: Vec<String>,
    pub countries: Vec<String>,
    pub audio_languages: Vec<String>,
    pub subtitle_languages: Vec<String>,
    pub original_languages: Vec<String>,
    pub authors: Vec<String>,
    pub narrators: Vec<String>,
    pub series: Vec<String>,
}

pub fn facets(api: Api, arguments: &FacetArguments) -> Result<Facets, ApiError> {
    let source = match (arguments.personal_list.as_deref(), &arguments.collection_id) {
        (Some(list @ ("favorites" | "watchlist")), _) => Some(list),
        (_, None) => None,
        (_, Some(_)) if arguments.user_collection => Some("user_collection"),
        (_, Some(_)) => Some("library_collection"),
    };
    let mut query = Query(Vec::new());
    query.add("library_id", arguments.library_id.as_deref());
    query.add("collection_id", arguments.collection_id.as_deref());
    query.add("source", source);
    query.add("skip_technical", Some("false"));
    let answer: CatalogFilters = read_answer(&query.get(api, "/api/v2/catalog/filters")?)?;
    let technical = answer.technical.unwrap_or_default();
    Ok(Facets {
        genres: answer.genres.unwrap_or_default(),
        content_ratings: answer.content_ratings.unwrap_or_default(),
        resolutions: technical.resolutions.unwrap_or_default(),
        studios: answer.studios.unwrap_or_default(),
        networks: answer.networks.unwrap_or_default(),
        countries: answer.countries.unwrap_or_default(),
        audio_languages: technical.audio_languages.unwrap_or_default(),
        subtitle_languages: technical.subtitle_languages.unwrap_or_default(),
        original_languages: answer.original_languages.unwrap_or_default(),
        authors: answer.authors.unwrap_or_default(),
        narrators: answer.narrators.unwrap_or_default(),
        series: answer.series.unwrap_or_default(),
    })
}
