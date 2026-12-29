//! The cards as they are drawn from memory, against the JSON the pages of the host still give the same view.

use bale_core::api::{Api, Stop};
use bale_core::catalog::grid_json::{GridOptions, grid_json};
use bale_core::catalog::grid_list::Ask;
use bale_core::grid_calls::{self, Cards};
use bale_core::test_http::{Reply, TestServer};
use serde_json::{Value, json};

use super::*;

fn cards(cards: &Cards, body: Value) -> Landing {
    let server = TestServer::start(move |_| Reply::ok(body.to_string().into_bytes()));
    let api = Api {
        server: &server.base,
        headers: &[],
        stop: &Stop::default(),
    };
    let ask = Ask {
        generation: 1,
        after: None,
        shown: None,
        append: false,
    };
    grid_calls::read(api, cards, &ask).unwrap().page.unwrap()
}

fn titles() -> Landing {
    let history: crate::grid_page::source::Source =
        serde_json::from_value(json!({ "kind": "history" })).unwrap();
    let items = json!([
        { "content_id": "a", "type": "movie", "title": "Plain", "poster_url": "/a.jpg", "overlay_summary": { "resolution": "2160p" },
            "position_seconds": 600, "duration_seconds": 6000 },
        { "content_id": "b", "type": "series", "title": "Watched", "user_state": { "played": true } },
        { "content_id": "c", "type": "series", "title": "Left", "overlay_summary": { "resolution": "1080p" },
            "user_state": { "watched_count": 3, "unplayed_count": 12 } },
    ]);
    cards(
        &history.cards(None),
        json!({ "items": items, "page": { "has_more": false } }),
    )
}

fn collections() -> Landing {
    let list = Cards::Collections {
        library_id: "7".to_owned(),
    };
    let shelf = |name: &str, order, ids: &[&str]| {
        let cards: Vec<_> = ids
            .iter()
            .map(|id| json!({ "id": id, "title": id }))
            .collect();
        json!({ "name": name, "sort_order": order, "collections": cards })
    };
    cards(
        &list,
        json!({ "groups": [shelf("Sagas", 1, &["a", "b"]), shelf("Empty", 2, &[])],
        "ungrouped": { "sort_order": 3, "collections": [{ "id": "c", "title": "c" }] } }),
    )
}

pub fn preferences() -> CardOverlayPreferencesData {
    let item =
        |position: &str| json!({ "enabled": true, "position": position, "value_images": {} });
    let preferences = json!({ "enabled": true, "source": "profile", "source_document": null, "preset": "classic",
        "style": null, "items": { "resolution": item("top_left") }, "order": ["resolution"], "images": {} });
    serde_json::from_value(preferences).unwrap()
}

fn colour(value: &Value) -> u32 {
    value.as_u64().unwrap() as u32
}

/// What the drawn page takes of the JSON (bale-native's drawn_page.rs).
fn same(item: &Item, json: &Value) {
    let text = |value: &Value| value.as_str().map(str::to_owned);
    assert_eq!(
        (Some(item.id.clone()), Some(item.name.clone())),
        (text(&json["id"]), text(&json["name"]))
    );
    assert_eq!(
        (Some(item.face.title.clone()), item.picture.clone()),
        (text(&json["title"]), text(&json["picture"]))
    );
    assert_eq!(
        item.face.progress,
        json["progress"].as_f64().map(|share| share as f32)
    );
    assert_eq!(item.face.watched, json["watched"]);
    assert_eq!(
        item.face.episodes_left.map(u64::from),
        json["episodes_left"].as_u64()
    );
    assert_eq!(item.section as u64, json["section"].as_u64().unwrap_or(0));
    let badges = json["badges"].as_array().unwrap();
    assert_eq!(item.face.badges.len(), badges.len());
    for (badge, json) in item.face.badges.iter().zip(badges) {
        assert_eq!(badge.text, json["text"]);
        assert_eq!(
            [badge.fill, badge.ink, badge.edge],
            [&json["fill"], &json["ink"], &json["edge"]].map(colour)
        );
    }
}

#[test]
fn a_card_is_drawn_as_the_json_says_it() {
    let preferences = preferences();
    for (page, badges) in [
        (titles(), Some(&preferences)),
        (titles(), None),
        (collections(), Some(&preferences)),
    ] {
        let shelves = page.layout == Layout::Shelves;
        for (from, count) in [(0, usize::MAX), (1, 1), (2, usize::MAX)] {
            let width = layout::Layout::new(XBOX).poster.width;
            let options = json!({ "from": from, "count": (count == 1).then_some(1), "preferences": badges,
                "poster_width": width, "raster_scale": 2.0 });
            let options: GridOptions = serde_json::from_value(options).unwrap();
            let expected = serde_json::to_value(grid_json(&page.rows, shelves, &options)).unwrap();
            let drawn = drawn(&page, from, count, badges, 2.0);
            let items = expected["items"].as_array().unwrap();
            assert_eq!(drawn.items.len(), items.len());
            for (item, json) in drawn.items.iter().zip(items) {
                same(item, json);
            }
            let names = expected["sections"].as_array().cloned().unwrap_or_default();
            assert_eq!(
                serde_json::to_value(&drawn.sections).unwrap(),
                Value::from(names)
            );
            assert_eq!(drawn.badges.is_some(), !expected["badge_style"].is_null());
            if let Some(style) = &drawn.badges {
                let json = &expected["badge_style"];
                let numbers = [
                    ("font_size", style.font_size),
                    ("tracking", style.tracking),
                    ("height", style.height),
                    ("pad_x", style.pad_x),
                    ("pad_y", style.pad_y),
                    ("border", style.border),
                    ("radius", style.radius),
                    ("gap", style.gap),
                    ("inset", style.inset),
                    ("status_reserve", style.status_reserve),
                    ("scale", style.scale),
                    ("weight", f32::from(style.weight)),
                ];
                for (name, value) in numbers {
                    assert_eq!(value, json[name].as_f64().unwrap() as f32, "{name}");
                }
                assert_eq!(
                    (style.band, style.flush_edges),
                    (json["band"] == true, json["flush_edges"] == true)
                );
            }
        }
    }
}

#[test]
fn the_samples_have_what_a_card_can_show() {
    let drawn = drawn(&titles(), 0, usize::MAX, Some(&preferences()), 2.0);
    let faces: Vec<_> = drawn.items.iter().map(|item| &item.face).collect();
    assert_eq!(faces[0].progress, Some(0.1));
    assert!(faces[1].watched && faces[1].episodes_left.is_none());
    assert_eq!(faces[2].episodes_left, Some(12));
    assert_eq!(
        (
            faces[0].badges.len(),
            faces[1].badges.len(),
            faces[2].badges.len()
        ),
        (1, 0, 1)
    );
    assert!(drawn.items[0].picture.is_some() && drawn.items[1].picture.is_none());
    assert_eq!(
        super::drawn(&collections(), 0, usize::MAX, None, 2.0).sections,
        [Some("Sagas".to_owned()), None]
    );
}
