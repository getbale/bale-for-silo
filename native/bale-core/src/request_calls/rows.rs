//! The Requests page's rows: the viewer's own requests, then the discover shelves.

use std::cmp::Reverse;
use std::collections::HashSet;
use std::sync::Arc;

use super::card::RequestCard;
use super::list::RequestRow;
use super::own_requests::OwnRequest;
use crate::catalog::wire::requests::{DiscoverRow, DiscoverSection, Discovery, RequestResult};
use crate::request_presentation::{Display, supports};

/// The rows that have something to show.
pub fn rows(own: &[Arc<OwnRequest>], discovery: &Discovery) -> Vec<RequestRow> {
    let own = RequestRow {
        key: "mine".to_owned(),
        title: "Your requests".to_owned(),
        cards: own_cards(own),
    };
    let shelves = shelves(discovery).into_iter().map(|shelf| RequestRow {
        key: format!("discover:{}", shelf.key),
        title: shelf.title.to_owned(),
        cards: shelf.cards(),
    });
    let rows = std::iter::once(own).chain(shelves);
    rows.filter(|row| !row.cards.is_empty()).collect()
}

/// TvRequestsPage.kt / MyRequestsBucket: in motion, needs attention, landed (newest first in each); cancelled
/// disappears.
fn own_cards(own: &[Arc<OwnRequest>]) -> Vec<RequestCard> {
    let supported = own
        .iter()
        .filter(|own| supports(Some(&own.title.media_type)));
    let mut own: Vec<(u8, &Arc<OwnRequest>)> = supported
        .filter_map(|own| {
            let bucket = match own.progress.display {
                Display::Unavailable => return None,
                Display::Pending | Display::OnTheWay => 0,
                Display::Declined | Display::Failed => 1,
                Display::InLibrary => 2,
            };
            Some((bucket, own))
        })
        .collect();
    // Stable; a request without a time comes last in its bucket.
    own.sort_by_key(|(bucket, own)| (*bucket, Reverse(own.created())));
    let own = own.into_iter().map(|(_, own)| RequestCard::of_own(own));
    own.collect()
}

struct Shelf<'a> {
    key: &'a str,
    title: &'a str,
    results: Vec<&'a RequestResult>,
}

impl<'a> Shelf<'a> {
    fn of(section: &'a DiscoverSection) -> Self {
        Self {
            key: section.key.as_deref().unwrap_or_default(),
            title: section.title.as_deref().unwrap_or_default(),
            results: results(section).iter().collect(),
        }
    }

    fn cards(&self) -> Vec<RequestCard> {
        let results = self.results.iter();
        results
            .filter(|result| supports(result.media_type.as_deref()))
            .map(|result| RequestCard::of_result(result))
            .collect()
    }
}

fn results(section: &DiscoverSection) -> &[RequestResult] {
    section.results.as_ref().map_or(&[], |results| &results.0)
}

/// RequestCarouselMerge.kt: use the admin layout when supplied; older servers get two interleaved shelves.
fn shelves(discovery: &Discovery) -> Vec<Shelf<'_>> {
    let sections = discovery.items.as_ref().map_or(&[][..], |items| &items.0);
    let find = |key: Option<&str>| {
        sections
            .iter()
            .find(|section| section.key.as_deref() == key)
    };
    let order = discovery.row_order.as_ref();
    if let Some(order) = order.filter(|order| !order.0.is_empty()) {
        let is_shelf = |row: &&DiscoverRow| {
            !matches!(row.kind.as_deref(), Some("studios" | "networks" | "genres"))
        };
        let rows = order.0.iter().filter(is_shelf);
        let sections = rows.filter_map(|row| find(row.key.as_deref()));
        return sections.map(Shelf::of).collect();
    }
    let merge = |key, title, movies: &str, series: &str| {
        let pair = [movies, series].map(|key| find(Some(key)).map_or(&[][..], results));
        let longest = pair[0].len().max(pair[1].len());
        let interleaved =
            (0..longest).flat_map(|at| pair.into_iter().filter_map(move |results| results.get(at)));
        let mut seen = HashSet::new();
        Shelf {
            key,
            title,
            results: interleaved
                .filter(|result| seen.insert((result.media_type.as_deref(), result.tmdb_id)))
                .collect(),
        }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::wire;
    use crate::request_calls::memory::tests::request;
    use serde_json::json;

    fn discovery(answer: serde_json::Value) -> Discovery {
        wire::read(answer.to_string().as_bytes()).unwrap()
    }

    #[test]
    fn own_requests_sort_stably_with_missing_times_last() {
        let own = |id: &str, media_type: &str, state: Option<&str>, day: Option<u8>| {
            Arc::new(request(json!({
                "id": id, "media_type": media_type, "tmdb_id": 1, "state": state, "status": "queued", "outcome": "active",
                "created_at": day.map(|day| format!("2026-01-0{day}T00:00:00Z")),
            })))
        };
        let own = [
            own("a", "movie", None, None),
            own("b", "movie", None, Some(5)),
            own("c", " SERIES ", None, Some(5)),
            own("landed", "movie", Some("available"), Some(9)),
            own("failed", "movie", Some("failed"), Some(9)),
            own("d", "movie", None, None),
            own("ebook", "ebook", None, Some(9)),
            own("cancelled", "movie", Some("cancelled"), Some(9)),
        ];
        let rows = rows(&own, &Discovery::default());
        assert_eq!(rows.len(), 1);
        let keys: Vec<&str> = rows[0].cards.iter().map(|card| card.key.as_str()).collect();
        assert_eq!(
            keys,
            [
                "request:b",
                "request:c",
                "request:a",
                "request:d",
                "request:failed",
                "request:landed"
            ]
        );
    }

    #[test]
    fn an_admin_order_may_repeat_a_row_and_keyless_rows_match_keyless_sections() {
        let discovery = discovery(json!({
            "items": [{ "results": [{ "media_type": "movie" }] },
                { "key": "a", "title": "A", "results": [{ "media_type": "movie" }] }],
            "row_order": [{ "key": "a" }, { "type": "tmdb" }, { "key": "a" }, { "key": "missing" },
                { "key": "a", "type": "genres" }, { "key": "a", "type": "studios" }, { "key": "a", "type": "networks" }],
        }));
        let rows = rows(&[], &discovery);
        let keys: Vec<&str> = rows.iter().map(|row| row.key.as_str()).collect();
        assert_eq!(keys, ["discover:a", "discover:", "discover:a"]);
    }

    #[test]
    fn without_an_order_movies_and_series_take_turns_and_each_title_shows_once() {
        let title = |media_type: &str, id: u8| json!({ "media_type": media_type, "tmdb_id": id });
        let discovery = discovery(json!({
            "items": [
                { "key": "trending_series", "results": [title("series", 1), title("movie", 2)] },
                { "key": "trending_movies", "results": [title("movie", 1), title("movie", 2), title("movie", 3)] },
                { "key": "popular_movies", "results": [title("ebook", 1)] },
            ],
            "row_order": [],
        }));
        let rows = rows(&[], &discovery);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].title, "Trending now");
        let keys: Vec<&str> = rows[0].cards.iter().map(|card| card.key.as_str()).collect();
        assert_eq!(
            keys,
            [
                "tmdb:movie:1",
                "tmdb:series:1",
                "tmdb:movie:2",
                "tmdb:movie:3"
            ]
        );
    }

    /// Reading Bale can't offer on TV is left out, whoever asked for it.
    #[test]
    fn only_films_series_and_audiobooks_are_shown() {
        for (media_type, is_shown) in [
            (" MOVIE ", true),
            ("series", true),
            ("Series", true),
            ("SERİES", false),
            ("audiobooks", true),
            ("audiobook", true),
            ("ebook", false),
            ("person", false),
        ] {
            let own = request(json!({
                "id": "a", "media_type": media_type, "tmdb_id": 1, "status": "pending", "outcome": "active",
            }));
            let discovery = discovery(json!({
                "items": [{ "key": "shelf", "results": [{ "media_type": media_type, "tmdb_id": 1 }] }],
                "row_order": [{ "key": "shelf" }],
            }));
            let rows = rows(&[Arc::new(own)], &discovery);
            let keys: Vec<&str> = rows.iter().map(|row| row.key.as_str()).collect();
            let expected: &[&str] = match is_shown {
                true => &["mine", "discover:shelf"],
                false => &[],
            };
            assert_eq!(keys, expected, "{media_type}");
        }
    }

    #[test]
    fn without_an_order_only_the_shelves_bale_knows_are_shown() {
        let shelf =
            |key: &str| json!({ "key": key, "results": [{ "media_type": "movie", "tmdb_id": 1 }] });
        let discovery = discovery(json!({
            "items": [shelf("popular_series"), shelf("upcoming_movies"), shelf("trending_movies")],
        }));
        let rows = rows(&[], &discovery);
        let titles: Vec<&str> = rows.iter().map(|row| row.title.as_str()).collect();
        assert_eq!(titles, ["Trending now", "Crowd favorites"]);
    }
}
