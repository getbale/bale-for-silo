//! The words and clocks over the film.

use serde_json::json;

use super::visit::title;
use crate::player_face::texts::{change, clock, eyebrow, headline, whole};

#[test]
fn a_clock_has_hours_once_there_are_any_or_the_film_has() {
    for (seconds, has_hours, text) in [
        (0.0, false, "0:00"),
        (9.99, false, "0:09"),
        (61.0, false, "1:01"),
        (3599.0, false, "59:59"),
        (3600.0, false, "1:00:00"),
        (3671.0, false, "1:01:11"),
        (61.0, true, "0:01:01"),
        (f64::NAN, false, "0:00"),
        (f64::INFINITY, false, "0:00"),
        (-1.0, false, "0:00"),
    ] {
        assert_eq!(clock(whole(seconds), has_hours), text);
    }
}

#[test]
fn a_skip_says_which_way_it_went() {
    assert_eq!((change(-10), change(30)), ("−10s".into(), "+30s".into()));
}

/// A series' extra has its series over its name and no episode code; a film's extra is no "MOVIE".
#[test]
fn an_extra_is_named_by_its_series_or_its_year() {
    let extra = |more: serde_json::Value| {
        let mut detail =
            json!({ "content_id": "x", "type": "extra", "title": "Behind the Scenes" });
        detail
            .as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        let title = title(&detail);
        assert_eq!(headline(&title), "Behind the Scenes");
        eyebrow(&title, None)
    };
    let of_a_series = json!({ "series_id": "s", "series_title": "Example Show", "year": 2022 });
    assert_eq!(extra(of_a_series), "EXAMPLE SHOW");
    assert_eq!(extra(json!({ "year": 2019 })), "2019");
    assert_eq!(extra(json!({})), "");
}
