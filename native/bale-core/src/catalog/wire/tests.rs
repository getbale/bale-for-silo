use super::*;

fn item(json: &str) -> CatalogItem {
    let answer = format!("{{\"items\": [{{\"items\": [{json}]}}]}}");
    let rows: RecommendationRowCollection = read(answer.as_bytes()).unwrap();
    let row = rows.items.unwrap().remove(0);
    row.items.unwrap().remove(0)
}

#[test]
fn a_field_of_another_type_is_absent_and_costs_nothing_else() {
    let item = item(
        r#"{ "content_id": 5, "title": ["x", {"y": 1}], "type": {"a": [1]}, "year": 2024.5, "runtime": "90",
        "position_seconds": 12, "duration_seconds": true, "genres": ["Drama", null, 3, "Crime"], "user_state": [],
        "overlay_summary": { "resolution": null, "hdr": "DV", "extra": {} }, "unknown": { "deep": [[]] },
        "backdrop_is_episode_still": "true", "rating_imdb": 7, "overview": "kept" }"#,
    );
    assert_eq!((item.content_id, item.title, item.kind), (None, None, None));
    assert_eq!((item.year, item.runtime), (None, None));
    assert_eq!(
        (item.position_seconds, item.duration_seconds),
        (Some(12.0), None)
    );
    assert_eq!(item.genres.unwrap(), ["Drama", "Crime"]);
    assert!(item.user_state.is_none() && item.backdrop_is_episode_still.is_none());
    let overlay = item.overlay_summary.unwrap();
    assert_eq!(
        (overlay.resolution, overlay.hdr.as_deref()),
        (None, Some("DV"))
    );
    assert_eq!(item.rating_imdb, Some(7.0));
    assert_eq!(item.overview.as_deref(), Some("kept"));
}

#[test]
fn integers_read_as_int64_does() {
    let year = |json: &str| item(&format!("{{\"year\": {json}}}")).year;
    assert_eq!(year("-0"), Some(0));
    assert_eq!(year("9223372036854775807"), Some(i64::MAX));
    assert_eq!(year("9223372036854775808"), None);
    assert_eq!(year("1e2"), None);
    assert_eq!(year("1.0"), None);
}

#[test]
fn a_repeated_field_keeps_its_last_value_that_is_not_null() {
    let item = item(r#"{ "title": "a", "title": "b", "title": null, "year": 1, "year": "x" }"#);
    assert_eq!((item.title.as_deref(), item.year), (Some("b"), None));
}

#[test]
fn values_serde_json_cannot_hold_cost_only_their_field() {
    let item = item(
        r#"{ "title": "half \ud83d pair", "position_seconds": 1e999, "half \ud83d key": 1, "overview": "\ud83d\ude00 \"1e999\"",
        "year": 2024 }"#,
    );
    assert_eq!((item.title, item.position_seconds), (None, None));
    assert_eq!(item.overview.as_deref(), Some("😀 \"1e999\""));
    assert_eq!(item.year, Some(2024));

    let sections: SectionCollection =
        read(b"{\"sections\": [{\"id\": \"a\xff\", \"title\": \"kept\"}]}").unwrap();
    let section = &sections.sections.unwrap()[0];
    assert_eq!(
        (section.id.as_deref(), section.title.as_deref()),
        (None, Some("kept"))
    );
}

#[test]
fn entries_that_are_not_objects_are_left_out() {
    let answer =
        br#"{ "sections": [null, 5, "x", { "id": "a", "items": [null, [], { "title": "t" }] }] }"#;
    let sections: SectionCollection = read(answer).unwrap();
    let sections = sections.sections.unwrap();
    assert_eq!(sections.len(), 1);
    assert_eq!(sections[0].items.as_ref().unwrap().len(), 1);
}

#[test]
fn an_answer_without_an_object_is_empty_and_broken_json_an_error_that_quotes_nothing() {
    for answer in ["", "null", "[]", "5", "{}", r#"{"sections": {}}"#] {
        let read: SectionCollection = read(answer.as_bytes()).unwrap();
        assert!(read.sections.is_none(), "{answer}");
    }
    for answer in [r#"{"sections": [{"title": "Secret"#, "Secret", "{} Secret"] {
        let error = read::<SectionCollection>(answer.as_bytes()).unwrap_err();
        assert!(!error.contains("Secret"), "{error}");
    }
}

#[test]
fn stamps_compare_by_instant_and_keep_their_text() {
    let stamp = |text: &str| Stamp::text(Cow::Borrowed(text));
    let utc = stamp("2024-05-06T01:02:03.1234567Z").unwrap();
    for same in [
        "2024-05-06T01:02:03.123456789Z",
        "2024-05-06T03:02:03.1234567+02:00",
        "2024-05-05T19:32:03.1234567-0530",
    ] {
        assert_eq!(stamp(same).unwrap(), utc, "{same}");
        assert_eq!(stamp(same).unwrap().text, same);
    }
    assert_ne!(stamp("2024-05-06T01:02:03Z").unwrap(), utc);
    assert_eq!(stamp("1970-01-01T00:00Z").unwrap().instant, 0);
    assert_eq!(
        stamp("2000-03-01T00:00:00Z").unwrap().instant,
        951_868_800 * 10_000_000
    );
    for bad in [
        "",
        "soon",
        "2024-02-30T00:00:00Z",
        "2024-05-06T25:00:00Z",
        "2024-05-06T01:02:03+15:00",
        "2024-05-06T01:02:03é",
    ] {
        assert!(stamp(bad).is_none(), "{bad}");
    }
}

#[test]
fn dates_must_exist() {
    let date = |text: &str| Date::text(Cow::Borrowed(text)).map(|d| (d.year, d.month, d.day));
    assert_eq!(date("2024-02-29"), Some((2024, 2, 29)));
    assert_eq!(date(" 2024-05-06T10:00:00Z"), Some((2024, 5, 6)));
    for bad in ["2023-02-29", "2024-13-01", "0000-01-01", "2024-05-0", "x"] {
        assert_eq!(date(bad), None, "{bad}");
    }
}
