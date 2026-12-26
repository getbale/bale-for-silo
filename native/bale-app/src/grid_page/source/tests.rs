//! The pages as the host names them, and what they ask the server for.

use bale_core::catalog::collections::CollectionTarget;
use serde_json::{Value, json};

use super::*;

fn source(json: Value) -> Source {
    serde_json::from_value(json).unwrap()
}

#[test]
fn a_collections_library_picks_its_sorts_and_filters_when_nothing_else_does() {
    for (library_type, media_scope, controls) in [
        (Some("movies"), None, Some("movie")),
        (Some(" Film "), None, Some("movie")),
        (Some("shows"), None, Some("series")),
        (Some("tv"), None, Some("series")),
        (Some("audiobooks"), None, Some("audiobook")),
        (Some("mixed"), None, None),
        (Some("music"), None, None),
        (None, None, None),
        (Some("series"), Some("movie"), Some("movie")),
        (None, Some("audiobook"), Some("audiobook")),
    ] {
        let source = source(
            json!({ "kind": "collection", "id": "1", "title": "", "user_collection": false,
            "library_id": "7", "media_scope": media_scope, "library_type": library_type }),
        );
        assert_eq!(source.controls_type(), controls);
    }
}

#[test]
fn a_collection_is_asked_for_in_its_library_only_for_films_or_series() {
    for (media_scope, is_scoped) in [
        (Some("movie"), true),
        (Some("series"), true),
        (Some("audiobook"), false),
        (None, false),
    ] {
        for user_collection in [false, true] {
            let source = source(
                json!({ "kind": "collection", "id": "12", "title": "", "library_id": "7",
                "user_collection": user_collection, "media_scope": media_scope }),
            );
            let query = source.query().unwrap();
            assert_eq!(query.library_id.is_some(), is_scoped);
            assert_eq!(
                query.media_type.as_deref(),
                media_scope.filter(|_| is_scoped)
            );
            assert_eq!(
                (query.collection_id.as_deref(), query.user_collection),
                (Some("12"), user_collection)
            );
            assert_eq!(query.filter, filter::keeping_order());
            // Its titles still open in that library.
            assert_eq!(source.opens_in(), Some("7"));
        }
    }
}

#[test]
fn a_collections_card_opens_where_it_was_found() {
    let card = |target| Card {
        title: "Heists".to_owned(),
        collection: target,
        ..Card::default()
    };
    let target = |library_id: Option<&str>, user_collection| CollectionTarget {
        id: "12".to_owned(),
        user_collection,
        library_id: library_id.map(str::to_owned),
        creator_profile_id: None,
    };
    let list = source(
        json!({ "kind": "collections", "library_id": "7", "title": "Movies", "media_scope": "movie" }),
    );
    let opened = |library_id: Option<&str>, user_collection, media_scope: Option<&str>| {
        source(
            json!({ "kind": "collection", "id": "12", "title": "Heists", "library_id": library_id,
            "user_collection": user_collection, "media_scope": media_scope }),
        )
    };
    // The list's library and scope go before the card's own.
    let card_of = card(Some(target(Some("3"), true)));
    assert_eq!(
        list.collection(&card_of),
        Some(opened(Some("7"), true, Some("movie")))
    );
    let row = source(
        json!({ "kind": "section", "section_id": "s", "title": "", "library_id": "7",
        "media_scope": "movie", "opens_in": "7" }),
    );
    assert_eq!(
        row.collection(&card_of),
        Some(opened(Some("3"), true, None))
    );
    assert_eq!(
        row.collection(&card(Some(target(None, true)))),
        Some(opened(None, true, None))
    );
    assert_eq!(row.collection(&card(None)), None);
}

#[test]
fn a_row_shares_homes_pictures_and_the_others_have_their_own() {
    let width = |source: &Source| match source.cards(source.query().as_ref()) {
        Cards::Titles { widths, .. } => Some(widths.poster),
        Cards::Collections { .. } => None,
    };
    let row = json!({ "kind": "section", "section_id": "s", "title": "", "library_id": null, "media_scope": null,
        "opens_in": null });
    assert_eq!(width(&source(row)), Some(208));
    assert_eq!(width(&source(json!({ "kind": "history" }))), Some(276));
    assert_eq!(
        width(&source(json!({ "kind": "personal", "list": "favorites" }))),
        Some(276)
    );
    let list =
        json!({ "kind": "collections", "library_id": "7", "title": "", "media_scope": null });
    assert_eq!(width(&source(list)), None);
}

/// The host writes and reads these (GridSource.cs); its test reads the same file.
#[test]
fn the_host_names_the_pages_as_here() {
    let samples: Vec<Value> =
        serde_json::from_str(include_str!("../../../tests/data/grid-sources.json")).unwrap();
    assert_eq!(samples.len(), 9);
    for sample in samples {
        assert_eq!(
            serde_json::to_value(source(sample.clone())).unwrap(),
            sample
        );
    }
}
