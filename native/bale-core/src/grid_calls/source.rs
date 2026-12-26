//! Where a grid's cards come from: the requests of each kind, and which titles it shows.

use serde::{Deserialize, Deserializer, Serialize};

use super::filter::{Filter, Group};
use crate::api::{Api, ApiError};
use crate::catalog::rows::is_visible_with;
use crate::catalog::wire::{CatalogItem, CatalogPage};
use crate::catalog_browse::in_media_scope;
use crate::page_calls::{Query, Widths, read_answer};

const CATALOG: &str = "/api/v2/catalog";

#[derive(Clone, Debug, PartialEq, Hash, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Source {
    /// A row's Explore all (SectionApi.kt).
    Section {
        section_id: String,
        /// Absent for a row of Home.
        library_id: Option<String>,
        /// Applied to the answer: a type in the query would change which titles the row has (SectionBrowseViewModel).
        media_scope: Option<String>,
    },
    /// TvSearchViewModel.kt.
    Search {
        #[serde(deserialize_with = "trimmed")]
        query: String,
        #[serde(rename = "type")]
        media_type: Option<String>,
        show_audiobooks: bool,
    },
    /// The titles of a person (TvPersonDetailViewModel).
    Person {
        person_id: String,
        #[serde(rename = "type")]
        media_type: Option<String>,
        show_audiobooks: bool,
    },
    /// HistoryV2Api.kt: most recent watch first.
    History {},
    Browse(Browse),
}

/// A library's titles, a collection or a saved list (`LibraryBrowseQuery`).
#[derive(Clone, Debug, PartialEq, Hash, Deserialize)]
pub struct Browse {
    pub library_id: Option<String>,
    pub media_type: Option<String>,
    pub collection_id: Option<String>,
    pub user_collection: bool,
    pub personal_list: Option<PersonalList>,
    pub name_prefix: Option<String>,
    pub filter: Filter,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PersonalList {
    Favorites,
    Watchlist,
}

fn trimmed<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    String::deserialize(deserializer).map(|text| text.trim().to_owned())
}

impl Source {
    /// Requests the page at this cursor.
    pub fn read(
        &self,
        api: Api,
        widths: &Widths,
        cursor: Option<&str>,
    ) -> Result<Vec<u8>, ApiError> {
        let mut query = widths.query();
        if let Self::Browse(browse) = self {
            return browse.read(api, query, cursor);
        }
        query.add("cursor", cursor);
        let (path, limit) = match self {
            Self::Section {
                section_id,
                library_id,
                ..
            } => {
                let scope = if library_id.is_none() {
                    "home"
                } else {
                    "library"
                };
                query.add("source", Some("section"));
                query.add("section_id", Some(section_id));
                query.add("scope", Some(scope));
                query.add("library_id", library_id.as_deref());
                (CATALOG, "50")
            }
            Self::Search {
                query: text,
                media_type,
                ..
            } => {
                query.add("source", Some("query"));
                query.add("q", Some(text));
                query.add("type", media_type.as_deref());
                (CATALOG, "40")
            }
            Self::Person {
                person_id,
                media_type,
                ..
            } => {
                query.add("source", Some("person"));
                query.add("person_id", Some(person_id));
                query.add("type", media_type.as_deref());
                (CATALOG, "60")
            }
            Self::History {} | Self::Browse(_) => ("/api/v2/history", "40"),
        };
        query.add("limit", Some(limit));
        query.get(api, path)
    }

    pub fn shows(&self, item: &CatalogItem) -> bool {
        let kind = item.kind.as_deref();
        match self {
            // Unlike Search it does not hide audiobooks.
            Self::Section { media_scope, .. } => {
                is_visible_with(kind, true) && in_media_scope(media_scope.as_deref(), kind)
            }
            Self::Search {
                show_audiobooks, ..
            }
            | Self::Person {
                show_audiobooks, ..
            } => is_visible_with(kind, *show_audiobooks),
            Self::History {} => is_visible_with(kind, false),
            // TvLibraryCollectionDetailViewModel.kt visibleOnTv keeps audiobooks even in an unscoped collection.
            Self::Browse(browse) => {
                let audiobooks = browse.media_type.as_deref() == Some("audiobook");
                is_visible_with(kind, audiobooks || browse.collection_id.is_some())
            }
        }
    }

    pub fn is_history(&self) -> bool {
        matches!(self, Self::History {})
    }

    /// Whether an episode shows its own title instead of its series'.
    pub fn has_own_episode_titles(&self) -> bool {
        !matches!(self, Self::History {} | Self::Browse(_))
    }
}

/// The body of POST /catalog/query (`CatalogQuery`, fields in the generated client's order).
#[derive(Serialize)]
struct Question<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    collection_id: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cursor: Option<&'a str>,
    groups: Vec<Group>,
    #[serde(skip_serializing_if = "Option::is_none")]
    library_id: Option<&'a str>,
    limit: u32,
    #[serde(rename = "match")]
    matching: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    name_prefix: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    order: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    sort: Option<&'a str>,
    source: &'static str,
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    media_type: Option<&'a str>,
}

impl Browse {
    fn read(&self, api: Api, mut query: Query, cursor: Option<&str>) -> Result<Vec<u8>, ApiError> {
        let filter = &self.filter;
        let sort = Some(filter.sort.as_str()).filter(|sort| !sort.is_empty());
        let groups = filter.groups();
        if !groups.is_empty() {
            // CatalogV2Api.kt uses POST for structured facets; only artwork remains in the URL.
            let question = Question {
                collection_id: self.collection_id.as_deref(),
                cursor,
                groups,
                library_id: self.library_id.as_deref(),
                limit: self.page_size(),
                matching: filter.matching(),
                name_prefix: self.name_prefix.as_deref(),
                order: sort.map(|_| if filter.descending { "desc" } else { "asc" }),
                sort,
                source: self.source(),
                media_type: self.media_type.as_deref(),
            };
            let body = serde_json::to_vec(&question).expect("texts and numbers are JSON");
            return query.post(api, "/api/v2/catalog/query", &body);
        }
        self.add_scope(&mut query);
        query.add("name_prefix", self.name_prefix.as_deref());
        let sort = sort.map(|field| format!("{}{field}", if filter.descending { "-" } else { "" }));
        query.add("sort", sort.as_deref());
        query.add("cursor", cursor);
        query.add("limit", Some(&self.page_size().to_string()));
        query.get(api, CATALOG)
    }

    fn add_scope(&self, query: &mut Query) {
        query.add("source", Some(self.source()));
        query.add("library_id", self.library_id.as_deref());
        query.add("collection_id", self.collection_id.as_deref());
        query.add("type", self.media_type.as_deref());
    }

    fn source(&self) -> &'static str {
        match (self.personal_list, &self.collection_id) {
            (Some(PersonalList::Favorites), _) => "favorites",
            (Some(PersonalList::Watchlist), _) => "watchlist",
            (None, None) => "query",
            (None, Some(_)) if self.user_collection => "user_collection",
            (None, Some(_)) => "library_collection",
        }
    }

    /// TvLibraryCollectionDetailViewModel.kt uses sixty-member collection pages, PersonalListViewModels.kt forty.
    fn page_size(&self) -> u32 {
        match (self.personal_list, &self.collection_id) {
            (Some(_), _) => 40,
            (None, Some(_)) => 60,
            (None, None) => 100,
        }
    }

    /// Whether the library has a title that the filter hides. `found`: the last answer had titles, all of them hidden.
    pub fn has_items(&self, api: Api, found: bool) -> Result<bool, ApiError> {
        let is_narrowed = self.name_prefix.is_some() || self.filter.has_facets();
        if found || self.personal_list.is_some() || !is_narrowed {
            return Ok(found);
        }
        let mut query = Query(Vec::new());
        self.add_scope(&mut query);
        query.add("limit", Some("1"));
        let answer: CatalogPage = read_answer(&query.get(api, CATALOG)?)?;
        Ok(answer.items.is_some_and(|items| !items.is_empty()))
    }
}
