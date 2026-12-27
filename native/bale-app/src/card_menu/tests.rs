use bale_core::catalog::card::Card;
use bale_core::catalog::landing::{Landing, Position};
use bale_core::catalog::rows::{self, DiscoverOptions};
use serde_json::Value;

use super::*;

/// A card as an answer makes it.
fn card(item: Value) -> Card {
    let body = json!({ "items": [{ "key": "r", "items": [item] }] });
    let options = DiscoverOptions {
        server: "https://media.example".into(),
    };
    let rows = bale_core::catalog::wire::read(body.to_string().as_bytes()).unwrap();
    let landing = Landing::of_rows(rows::from_recommendations(rows, &options));
    Position::new(0, 0).card_in(&landing.rows).unwrap().clone()
}

fn labels(entries: &[Entry]) -> Vec<&str> {
    entries.iter().map(|entry| entry.label).collect()
}

#[test]
fn a_flag_says_what_the_press_does() {
    let plain = card(json!({ "content_id": "a", "type": "movie" }));
    let actions = [
        CardAction::Watched,
        CardAction::Favorite,
        CardAction::Watchlist,
    ];
    assert_eq!(flag_entries(&plain).map(|entry| entry.action), actions);
    assert_eq!(
        labels(&flag_entries(&plain)),
        ["Mark as Watched", "Add to Favorites", "Add to Watchlist"]
    );
    let state = json!({ "played": true, "is_favorite": true, "in_watchlist": true });
    let set = card(json!({ "content_id": "a", "type": "movie", "user_state": state }));
    assert_eq!(
        labels(&flag_entries(&set)),
        [
            "Mark as Unwatched",
            "Remove from Favorites",
            "Remove from Watchlist"
        ]
    );
}

#[test]
fn a_press_turns_one_flag_over_and_watched_ends_the_progress() {
    let state = json!({ "played": true, "is_favorite": false, "in_watchlist": true });
    let card = card(json!({ "content_id": "a", "type": "movie", "user_state": state }));
    let flags = |in_watchlist, favorite, played, clear_progress| Flags {
        content_id: "a".into(),
        in_watchlist,
        favorite,
        played,
        clear_progress,
    };
    let watched = toggled(&card, Flag::Watched);
    assert_eq!(watched, (flags(true, false, false, true), false));
    let favorite = toggled(&card, Flag::Favorite);
    assert_eq!(favorite, (flags(true, true, true, false), true));
    let watchlist = toggled(&card, Flag::Watchlist);
    assert_eq!(watchlist, (flags(false, false, true, false), false));
}

#[test]
fn a_started_title_resumes_and_an_audiobook_does_not_play() {
    let entry = |kind: &str, position: Option<f64>| {
        let item = json!({ "content_id": "a", "type": kind, "position_seconds": position });
        play_entry(&card(item)).map(|entry| entry.label)
    };
    assert_eq!(entry("episode", None), Some("Play"));
    assert_eq!(entry("episode", Some(0.0)), Some("Resume"));
    assert_eq!(entry("movie", Some(60.0)), Some("Resume"));
    assert_eq!(entry("audiobook", Some(60.0)), None);
    assert_eq!(entry(" Audiobooks ", None), None);
}

#[test]
fn play_starts_the_servers_target_or_the_title_itself() {
    let target = |play: Option<&str>| {
        let item = json!({ "content_id": "show", "type": "series", "play_content_id": play });
        play_target(&card(item)).to_owned()
    };
    assert_eq!(target(Some("e7")), "e7");
    assert_eq!(target(None), "show");
    assert_eq!(target(Some(" ")), "show");
}

#[test]
fn a_card_is_dismissed_by_what_the_viewer_saw_of_it() {
    let dismissed = |id: &str, series: Option<&str>, stamp: Option<&str>| {
        let item = json!({
            "content_id": id, "type": "episode", "series_id": series, "progress_updated_at": stamp,
        });
        dismissal(&card(item)).map(|(entry, arguments)| (entry.label, arguments))
    };
    let arguments = |surface: &str, body| DismissArguments {
        surface: surface.into(),
        id: "e".into(),
        body,
    };
    // The server's own text goes back to it.
    let stamp = "2026-10-01T14:00:00.5+02:00";
    let progress = json!({ "progress_updated_at": stamp });
    assert_eq!(
        dismissed("e", Some("show"), Some(stamp)),
        Some((
            "Remove from Continue Watching",
            arguments("continue_watching", progress)
        ))
    );
    assert_eq!(
        dismissed("e", Some("show"), None),
        Some((
            "Remove from Next Up",
            arguments("next_up", json!({ "series_id": "show" }))
        ))
    );
    assert_eq!(dismissed("e", Some(" "), None), None);
    assert_eq!(dismissed("e", None, None), None);
    assert_eq!(dismissed(" ", Some("show"), Some(stamp)), None);
}

/// The .NET tests hold the host to the same text (AppPageTests).
#[test]
fn the_host_gets_the_rows_by_their_names() {
    let menu = CardMenu {
        content_id: "a".into(),
        entries: vec![entry(CardAction::RemoveFromHome, "Remove from Next Up")],
    };
    let sample = include_str!("../../tests/data/card_menu.json");
    let sample: Value = serde_json::from_str(sample).unwrap();
    assert_eq!(serde_json::to_value(&menu).unwrap(), sample);
}
