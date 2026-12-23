//! A library's Sort and Filter as the server's query (what C# hands over is `LibraryBrowsePreferences.Serialize`'s; the
//! rules were `LibraryLoaderReference.QueryGroups`).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::dotnet::ordinal_cmp;
use crate::subtitle_appearance::dotnet_parse_long;

/// As `LibraryBrowsePreferences.Serialize` writes it.
#[derive(Hash, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Filter {
    /// The server's name of the field; empty keeps the list's own order.
    pub sort: String,
    pub descending: bool,
    match_all: bool,
    /// The chosen values by the name of their `LibraryFacet`. A facet without one is left out.
    facets: BTreeMap<String, Vec<String>>,
}

#[derive(Serialize)]
pub struct Group {
    #[serde(rename = "match")]
    matching: &'static str,
    rules: Vec<Rule>,
}

#[derive(Serialize)]
struct Rule {
    field: &'static str,
    op: &'static str,
    value: RuleValue,
}

#[derive(Serialize)]
#[serde(untagged)]
enum RuleValue {
    Text(String),
    Range([String; 2]),
    Flag(bool),
}

/// The facets whose values go to the server as they are.
const TEXT_FACETS: [(&str, &str, &str); 12] = [
    ("Genre", "genre", "contains"),
    ("Studio", "studio", "is"),
    ("Network", "network", "is"),
    ("Country", "country", "is"),
    ("ContentRating", "content_rating", "is"),
    ("Resolution", "resolution", "is"),
    ("AudioLanguage", "audio_language", "is"),
    ("SubtitleLanguage", "subtitle_language", "is"),
    ("OriginalLanguage", "original_language", "is"),
    ("Author", "author", "is"),
    ("Narrator", "narrator", "is"),
    ("Series", "series", "is"),
];

impl Filter {
    pub fn has_facets(&self) -> bool {
        self.facets.values().any(|values| !values.is_empty())
    }

    /// How the groups are combined.
    pub fn matching(&self) -> &'static str {
        if self.match_all { "all" } else { "any" }
    }

    /// One group per facet with a value, its values alternatives of each other. Empty when the filter needs none.
    pub fn groups(&self) -> Vec<Group> {
        let mut groups = Vec::new();
        let mut add = |rules: Vec<Rule>| {
            if !rules.is_empty() {
                groups.push(Group {
                    matching: "any",
                    rules,
                });
            }
        };
        for (facet, field, op) in TEXT_FACETS {
            let values = self.selected(facet).into_iter();
            add(values
                .map(|value| Rule {
                    field,
                    op,
                    value: RuleValue::Text(value.to_owned()),
                })
                .collect());
        }
        add(self
            .selected("Decade")
            .into_iter()
            .filter_map(decade)
            .collect());
        let ranges = self.selected("DynamicRange").into_iter();
        add(ranges
            .filter_map(|value| match value {
                "hdr" => Some(flag("hdr", true)),
                "dolby_vision" => Some(flag("dolby_vision", true)),
                _ => None,
            })
            .collect());
        if let Some(status) = self.selected("WatchStatus").first() {
            let field = match *status {
                "in_progress" => "in_progress",
                "favorited" => "favorited",
                "watchlist" => "in_watchlist",
                _ => "watched",
            };
            groups.push(Group {
                matching: "all",
                rules: vec![flag(field, *status != "unwatched")],
            });
        }
        groups
    }

    fn selected(&self, facet: &str) -> Vec<&str> {
        let values = self.facets.get(facet).into_iter().flatten();
        let mut values: Vec<&str> = values.map(String::as_str).collect();
        values.sort_by(|a, b| ordinal_cmp(Some(a), Some(b)));
        values
    }
}

fn flag(field: &'static str, value: bool) -> Rule {
    Rule {
        field,
        op: "is",
        value: RuleValue::Flag(value),
    }
}

/// The ten years from this one on.
fn decade(value: &str) -> Option<Rule> {
    let first = i32::try_from(dotnet_parse_long(value)?).ok()?;
    let last = first.wrapping_add(9).to_string();
    Some(Rule {
        field: "year",
        op: "between",
        value: RuleValue::Range([value.to_owned(), last]),
    })
}
