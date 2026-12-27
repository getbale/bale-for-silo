//! What the card menu does to a landing's rows.

use serde_json::{Value, json};

use super::*;
use crate::catalog::landing::tests::{home, sections};

const STAMP: &str = "2026-10-01T12:00:00Z";
const LATER: &str = "2026-10-01T12:01:00Z";

fn section(id: &str, kind: &str, items: Value) -> Value {
    json!({ "id": id, "section_type": kind, "items": items })
}

fn rows(sections: Value) -> Vec<Row> {
    home(sections).rows
}

fn shown(rows: &[Row]) -> Vec<String> {
    let rows = rows.iter().map(|row| {
        let ids: Vec<_> = row.cards.iter().map(|card| &*card.content_id).collect();
        format!("{}:{}", row.id, ids.join(","))
    });
    rows.collect()
}

fn dismissed(rows: &[Row], row: i32, column: i32) -> Vec<String> {
    shown(&dismiss(rows, rows, Position { row, column }))
}

fn set(content_id: &str, played: bool) -> Flags {
    Flags {
        content_id: content_id.to_owned(),
        in_watchlist: false,
        favorite: false,
        played,
        clear_progress: true,
    }
}

// ---- Flags

/// The kind and address of an episode's art, its picture and its backdrop.
fn art(rows: &[Row]) -> [Value; 4] {
    let facts = rows[0].cards[0].facts();
    let path = |url: &Value| match url.as_str() {
        Some(url) => json!(url.strip_prefix("https://silo.example").unwrap()),
        None => Value::Null,
    };
    [
        facts["art"]["kind"].clone(),
        path(&facts["art"]["url"]),
        path(&facts["image_url"]),
        path(&facts["backdrop_url"]),
    ]
}

/// A hidden still gives way to the series' wide art, then its poster, never the episode's own. Both ways of the watched
/// toggle pick the art, and the hero's backdrop, that the next read gives.
#[test]
fn an_episodes_art_follows_the_watched_toggle_as_the_next_read_does() {
    let (wide, poster, still) = (json!("/wide"), json!("/poster"), json!("/still"));
    let none = Value::Null;
    let cases = [
        (
            true,
            &wide,
            &poster,
            [json!("wide"), wide.clone(), wide.clone()],
            &wide,
            &wide,
        ),
        (
            true,
            &none,
            &poster,
            [json!("poster"), poster.clone(), Value::Null],
            &still,
            &none,
        ),
        (
            true,
            &none,
            &none,
            [Value::Null, Value::Null, Value::Null],
            &still,
            &none,
        ),
        (
            true,
            &still,
            &poster,
            [json!("poster"), poster.clone(), Value::Null],
            &still,
            &none,
        ),
        (
            false,
            &wide,
            &poster,
            [json!("still"), still.clone(), still.clone()],
            &wide,
            &wide,
        ),
    ];
    for (hides, series_wide, series_poster, unwatched, started_backdrop, backdrop) in cases {
        let read = |started: bool| {
            let answer = json!({ "sections": [section("nu", "next_up", json!([{
                "content_id": "e", "type": "episode", "backdrop_url": "/still", "backdrop_is_episode_still": true,
                "poster_url": "/still", "poster_is_episode_still": true, "series_backdrop_url": series_wide,
                "series_poster_url": series_poster, "item_source": started.then_some("in_progress"),
                "position_seconds": if started { 900 } else { 0 }, "duration_seconds": 3600,
            }]))] });
            let images = if hides { "hide_unwatched" } else { "show" };
            let options = json!({ "server": "https://silo.example", "episode_images": images });
            sections(&answer.to_string(), options).rows
        };
        let (started, reread) = (read(true), read(false));
        let of_started = [
            json!("still"),
            still.clone(),
            still.clone(),
            started_backdrop.clone(),
        ];
        assert_eq!(art(&started), of_started);
        let [kind, url, image] = unwatched;
        assert_eq!(art(&reread), [kind, url, image, backdrop.clone()]);
        assert_eq!(art(&flags(&started, &set("e", false))), art(&reread));
        assert_eq!(art(&flags(&reread, &set("e", true))), art(&started));
    }
}

#[test]
fn a_restored_title_has_its_own_cards_back_in_every_row() {
    let before = rows(json!([
        section(
            "cw",
            "continue_watching",
            json!([
                { "content_id": "a", "type": "movie", "backdrop_url": "/a-wide.jpg", "poster_url": "/a.jpg",
                    "position_seconds": 5, "duration_seconds": 10 },
                { "content_id": "b", "type": "movie" },
            ])
        ),
        section(
            "new",
            "genre",
            json!([{ "content_id": "a", "type": "movie", "poster_url": "/a.jpg" }])
        ),
    ]));
    let watched = flags(&before, &set("a", true));
    let listed = Flags {
        in_watchlist: true,
        clear_progress: false,
        ..set("b", false)
    };
    let title = |content_id: &str| Restore {
        content_id: content_id.to_owned(),
    };
    let restored = restore(&flags(&watched, &listed), &before, &title("a"));
    assert!(Arc::ptr_eq(&restored[0].cards[0], &before[0].cards[0]));
    assert!(Arc::ptr_eq(&restored[1].cards[0], &before[1].cards[0]));
    // The other title keeps its change.
    assert!(restored[0].cards[1].in_watchlist);

    // The rows restored from may lack the row, or the title.
    let other = rows(json!([section(
        "r",
        "genre",
        json!([{ "content_id": "a", "title": "Other" }])
    )]));
    let moved = restore(&before, &other, &title("a"));
    assert_eq!(
        [&*moved[0].cards[0].title, &*moved[1].cards[0].title],
        ["Other"; 2]
    );
    let untouched = restore(&before, &other, &title("b"));
    assert!(Arc::ptr_eq(&untouched[0].cards[1], &before[0].cards[1]));
}

// ---- Dismissals

#[test]
fn a_dismissed_show_leaves_the_progress_rows_only() {
    for (kind, id) in [("episode", "e1"), ("episodes", "e1"), ("series", "show")] {
        let pressed = json!({ "content_id": id, "type": kind, "series_id": "show", "progress_updated_at": STAMP });
        let other = json!({ "content_id": "e2", "type": "episode", "series_id": "show" });
        let film = json!({ "content_id": "other", "type": "movie" });
        let before = rows(json!([
            section("cw", "continue_watching", json!([pressed, film])),
            section("nu", "next_up", json!([other])),
            section("catalog", "recently_added", json!([pressed, other])),
        ]));
        let left = ["cw:other".to_owned(), format!("catalog:{id},e2")];
        assert_eq!(dismissed(&before, 0, 0), left, "{kind}");
    }
}

#[test]
fn every_progress_card_can_go_and_no_other() {
    let before = rows(json!([
        { "id": "cw", "section_type": "continue_watching", "total_count": 3, "items": [
            { "content_id": "e1", "type": "episode", "series_id": "s", "progress_updated_at": STAMP },
            { "content_id": "m", "type": "movie", "progress_updated_at": STAMP },
            { "content_id": "x", "type": "movie" },
        ] },
        section("nu", "next_up", json!([{ "content_id": "e2", "type": "episode", "series_id": "s" }])),
        section("new", "genre", json!([
            { "content_id": "s", "type": "series" },
            { "content_id": "e1", "type": "episode", "series_id": "s" },
        ])),
    ]));
    let without_show = ["cw:m,x", "new:s,e1"];
    assert_eq!(dismissed(&before, 0, 0), without_show);
    assert_eq!(dismissed(&before, 1, 0), without_show);
    assert_eq!(dismissed(&before, 0, 1), ["cw:e1,x", "nu:e2", "new:s,e1"]);
    // No stamp and no series, a card that no progress row shows, and no card at all.
    for (row, column) in [(0, 2), (2, 0), (9, 0), (0, 9)] {
        assert_eq!(
            dismissed(&before, row, column),
            shown(&before),
            "{row}, {column}"
        );
    }
}

#[test]
fn a_dismissed_book_leaves_its_series_and_its_newer_progress() {
    let book = |id: &str, stamp: Option<&str>| json!({ "content_id": id, "type": "audiobook", "series_id": "books", "progress_updated_at": stamp });
    let books = json!([
        book("book", Some(STAMP)),
        book("book", Some(LATER)),
        book("other", None)
    ]);
    let before = rows(json!([section("cw", "continue_watching", books)]));
    let after = dismiss(&before, &before, Position { row: 0, column: 0 });
    assert_eq!(shown(&after), ["cw:book,other"]);
    assert_eq!(after[0].cards[0].facts()["progress_updated_at"], LATER);
}

#[test]
fn a_dismissal_of_older_progress_leaves_newer_rows_alone() {
    let episode = |stamp: &str| json!({ "content_id": "e", "type": "episode", "series_id": "show", "progress_updated_at": stamp });
    let film = json!({ "content_id": "m", "type": "movie" });
    let watching = |stamp: &str| section("cw", "continue_watching", json!([episode(stamp), film]));
    let pressed = rows(json!([watching(STAMP)]));
    let next = json!([{ "content_id": "e2", "type": "episode", "series_id": "show" }]);
    let newer = rows(json!([watching(LATER), section("nu", "next_up", next)]));
    // Nor does a card without a stamp or a series take anything along.
    for column in [0, 1] {
        let after = dismiss(&newer, &pressed, Position { row: 0, column });
        assert_eq!(shown(&after), ["cw:e,m", "nu:e2"]);
    }
}

/// Android d1c36e7be.
#[test]
fn a_dismissal_from_a_whole_row_lowers_its_count_only() {
    let after = |cards: i64| {
        let items: Vec<Value> = (0..cards)
            .map(|id| json!({ "content_id": id.to_string(), "type": "movie", "progress_updated_at": STAMP }))
            .collect();
        let mut row = section("cw", "continue_watching", json!(items));
        row["total_count"] = json!(cards);
        let before = rows(json!([row]));
        let after = dismiss(&before, &before, Position { row: 0, column: 0 });
        (
            after[0].cards.len(),
            after[0].total_count,
            after[0].offers_explore_all(),
        )
    };
    assert_eq!(after(2), (1, 1, false));
    // A row cut at twenty doesn't turn whole at nineteen.
    assert_eq!(after(20), (19, 20, true));
}
