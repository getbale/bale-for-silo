//! The Requests page's rows (`RequestPresentation.Rows`): the own requests by bucket, then the discover shelves, and
//! Request Detail's recommendations. Cards are indexes into the lists C# sent, so it keeps its own objects.

use std::cmp::Reverse;
use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::request_presentation::{
    Display, MediaResult, Progress, Record, can_request, record_progress, supports, title_progress,
};

#[derive(Debug, Deserialize)]
pub struct Section {
    pub key: Option<String>,
    pub title: Option<String>,
    pub results: Option<Vec<MediaResult>>,
}

#[derive(Debug, Deserialize)]
pub struct RowRef {
    pub key: Option<String>,
    #[serde(rename = "type")]
    pub kind: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
pub struct Discover {
    pub items: Option<Vec<Section>>,
    pub row_order: Option<Vec<RowRef>>,
}

#[derive(Debug, Deserialize)]
pub struct RowsArgs {
    pub mine: Vec<Record>,
    /// Each record's creation time in UTC ticks, in `mine`'s order.
    pub created: Vec<Option<i64>>,
    pub discover: Discover,
}

/// One card: the item's place in the list it came from (`section`: the discover section, `None`: the own requests).
#[derive(Debug, PartialEq, Serialize)]
pub struct RowItem {
    pub section: Option<usize>,
    pub index: usize,
    pub progress: Option<Progress>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Row {
    pub key: String,
    pub title: String,
    pub eyebrow: Option<&'static str>,
    pub items: Vec<RowItem>,
}

/// TvRequestsPage.kt / MyRequestsBucket: in motion, needs attention, landed (newest first in each); cancelled
/// disappears. Then the discover shelves that have something to show.
pub fn rows(args: &RowsArgs) -> Vec<Row> {
    let mut rows = Vec::new();
    let own = own_items(args);
    if !own.is_empty() {
        rows.push(Row {
            key: "mine".to_owned(),
            title: "Your requests".to_owned(),
            eyebrow: None,
            items: own,
        });
    }
    let sections = args.discover.items.as_deref().unwrap_or_default();
    let mut eyebrow = Some("Discover");
    for shelf in shelves(sections, args.discover.row_order.as_deref()) {
        let items: Vec<RowItem> = shelf
            .places
            .into_iter()
            .map(|(section, index)| (section, index, &results(&sections[section])[index]))
            .filter(|(_, _, result)| supports(result.media_type.as_deref()))
            .map(|(section, index, result)| RowItem {
                section: Some(section),
                index,
                progress: title_progress(result.availability.as_deref(), result.request.as_ref()),
            })
            .collect();
        if items.is_empty() {
            continue;
        }
        rows.push(Row {
            key: format!("discover:{}", shelf.key),
            title: shelf.title.to_owned(),
            eyebrow: eyebrow.take(),
            items,
        });
    }
    rows
}

fn own_items(args: &RowsArgs) -> Vec<RowItem> {
    let mut own: Vec<(u8, Reverse<Option<i64>>, RowItem)> = args
        .mine
        .iter()
        .enumerate()
        .filter(|(_, record)| supports(record.media_type.as_deref()))
        .filter_map(|(index, record)| {
            let progress = record_progress(record);
            let bucket = match progress.display {
                Display::Unavailable => return None,
                Display::Pending | Display::OnTheWay => 0,
                Display::Declined | Display::Failed => 1,
                Display::InLibrary => 2,
            };
            let item = RowItem {
                section: None,
                index,
                progress: Some(progress),
            };
            let created = args.created.get(index).copied().flatten();
            Some((bucket, Reverse(created), item))
        })
        .collect();
    // Stable, as LINQ's OrderBy is; a record without a time comes last in its bucket.
    own.sort_by_key(|(bucket, created, _)| (*bucket, *created));
    own.into_iter().map(|(_, _, item)| item).collect()
}

struct Shelf<'a> {
    key: &'a str,
    title: &'a str,
    /// (section, index) of each result.
    places: Vec<(usize, usize)>,
}

fn results(section: &Section) -> &[MediaResult] {
    section.results.as_deref().unwrap_or_default()
}

/// RequestCarouselMerge.kt: use the admin layout when supplied; older servers get two interleaved shelves.
fn shelves<'a>(sections: &'a [Section], order: Option<&[RowRef]>) -> Vec<Shelf<'a>> {
    let find = |key: Option<&str>| {
        sections
            .iter()
            .position(|section| section.key.as_deref() == key)
    };
    if let Some(order) = order.filter(|order| !order.is_empty()) {
        return order
            .iter()
            .filter(|row| !matches!(row.kind.as_deref(), Some("studios" | "networks" | "genres")))
            .filter_map(|row| find(row.key.as_deref()))
            .map(|at| Shelf {
                key: sections[at].key.as_deref().unwrap_or_default(),
                title: sections[at].title.as_deref().unwrap_or_default(),
                places: (0..results(&sections[at]).len())
                    .map(|index| (at, index))
                    .collect(),
            })
            .collect();
    }
    let merge = |key, title, movies: &str, series: &str| {
        let pair = [find(Some(movies)), find(Some(series))];
        let count = |at: &Option<usize>| at.map_or(0, |at| results(&sections[at]).len());
        let longest = pair.iter().map(count).max().unwrap_or(0);
        let mut seen = HashSet::new();
        let places = (0..longest)
            .flat_map(|index| pair.iter().flatten().map(move |&at| (at, index)))
            .filter(|&(at, index)| {
                results(&sections[at]).get(index).is_some_and(|result| {
                    seen.insert((result.media_type.as_deref(), result.tmdb_id))
                })
            })
            .collect();
        Shelf { key, title, places }
    };
    vec![
        merge(
            "trending",
            "Trending now",
            "trending_movies",
            "trending_series",
        ),
        merge(
            "popular",
            "Crowd favorites",
            "popular_movies",
            "popular_series",
        ),
    ]
}

/// More like this: the titles that can be requested, with their progress.
pub fn recommendations(results: &[MediaResult]) -> Vec<RowItem> {
    results
        .iter()
        .enumerate()
        .filter(|(_, result)| can_request(result.media_type.as_deref()))
        .map(|(index, result)| RowItem {
            section: None,
            index,
            progress: title_progress(result.availability.as_deref(), result.request.as_ref()),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(json: &str) -> RowsArgs {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn own_rows_sort_stably_with_missing_times_last() {
        let rows = rows(&args(
            r#"{"mine":[{"media_type":"movie"},{"media_type":"movie"},{"media_type":" SERIES "},
                {"media_type":"movie","state":"failed"},{"media_type":"movie"},{"media_type":"ebook"},
                {"media_type":"movie","state":"cancelled"}],
                "created":[null,5,5,9,null,9,9],"discover":{}}"#,
        ));
        assert_eq!(rows.len(), 1);
        let order: Vec<usize> = rows[0].items.iter().map(|item| item.index).collect();
        assert_eq!(order, [1, 2, 0, 4, 3]);
    }

    #[test]
    fn an_admin_order_may_repeat_a_row_and_keyless_rows_match_keyless_sections() {
        let rows = rows(&args(
            r#"{"mine":[],"created":[],"discover":{"items":[{"results":[{"media_type":"movie"}]},
                {"key":"a","title":"A","results":[{"media_type":"movie"}]}],
                "row_order":[{"key":"a"},{"type":"tmdb"},{"key":"a"},{"key":"missing"},{"key":"a","type":"genres"}]}}"#,
        ));
        let keys: Vec<&str> = rows.iter().map(|row| row.key.as_str()).collect();
        assert_eq!(keys, ["discover:a", "discover:", "discover:a"]);
        assert_eq!(rows[0].eyebrow, Some("Discover"));
        assert!(rows[1..].iter().all(|row| row.eyebrow.is_none()));
    }
}
