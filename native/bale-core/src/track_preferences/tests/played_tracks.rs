//! Which plan plays a pick of the player's, and what then remembers it.

use serde_json::{Value, json};

use super::*;
use crate::catalog::title::Title;

/// The server lists the file's own subtitles before the external one, while the combined indices begin with that: French 0,
/// English PGS 1, English SDH 2.
fn file() -> Value {
    json!({ "file_id": "42",
        "audio_tracks": [{ "language": "eng", "codec": "aac", "channels": 2, "title": "Main", "default": true },
            { "language": "jpn", "codec": "ac3", "layout": "5.1", "title": "Japanese" }],
        "subtitle_tracks": [{ "index": 3, "language": "eng", "codec": "hdmv_pgs_subtitle", "title": "English" },
            { "index": 4, "language": "eng", "codec": "subrip", "title": "English SDH", "hearing_impaired": true },
            { "index": 5, "language": "fre", "codec": "subrip", "external": true }] })
}

/// A plan of file 42 with the server's list of its subtitles, and of one that was downloaded.
fn plan(audio: Option<i32>, subtitle: Option<i32>) -> Value {
    let named = |kind: &str, index: Option<i32>| {
        index.map(|index| json!({ "id": format!("file:42:{kind}:{index}"), "index": index }))
    };
    json!({ "source": { "media_file_id": "42" },
        "selected_tracks": { "audio": named("audio", audio), "subtitle": named("subtitle", subtitle) },
        "subtitle": { "inventory": [
            { "track_id": "file:42:subtitle:0", "combined_index": 0, "source": "external", "language": "fr", "codec": "subrip" },
            { "track_id": "file:42:subtitle:1", "combined_index": 1, "source": "embedded", "stream_index": 3, "language": "en",
                "codec": "hdmv_pgs_subtitle" },
            { "track_id": "file:42:subtitle:2", "combined_index": 2, "source": "embedded", "stream_index": 4, "language": "en",
                "codec": "subrip" },
            { "track_id": "file:42:subtitle:3", "combined_index": 3, "source": "downloaded", "language": "de", "codec": "subrip" }] } })
}

fn pick(kind: PlayerTrackKind, index: i32) -> PlayerTrackPick {
    PlayerTrackPick {
        kind,
        index,
        file_id: "42".to_owned(),
    }
}

fn audio_pick(index: i32) -> PlayerTrackPick {
    pick(PlayerTrackKind::Audio, index)
}

fn subtitle_pick(index: i32) -> PlayerTrackPick {
    pick(PlayerTrackKind::Subtitle, index)
}

fn plays(pick: &PlayerTrackPick, plan: &Value) -> bool {
    player_plays(
        pick,
        &serde_json::from_value(plan.clone()).unwrap(),
        Some("42"),
    )
}

fn episode(series: Option<&str>, file: Value) -> Title {
    let title =
        json!({ "content_id": "e", "type": "episode", "series_id": series, "versions": [file] });
    Title::read(title.to_string().as_bytes(), "https://s").unwrap()
}

/// What remembers the pick for the series whose episode has this file. Null: nothing.
fn written(file: Value, plan: Value, pick: &PlayerTrackPick) -> Value {
    let title = episode(Some("show"), file);
    let plan = serde_json::from_value(plan).unwrap();
    let write = player_write_for(&title.played(), &plan, pick, Some("42"));
    serde_json::to_value(write).unwrap()
}

#[test]
fn a_pick_plays_when_the_plan_names_its_track() {
    assert!(plays(&audio_pick(1), &plan(Some(1), None)));
    assert!(!plays(&audio_pick(1), &plan(Some(0), None)));
    assert!(!plays(&audio_pick(1), &plan(None, None)));
    assert!(plays(&subtitle_pick(2), &plan(Some(1), Some(2))));
    assert!(!plays(&subtitle_pick(2), &plan(Some(2), None)));
    // The id goes before an index that says something else.
    let mut named = plan(Some(1), None);
    named["selected_tracks"]["audio"]["index"] = json!(0);
    assert!(plays(&audio_pick(1), &named));
    assert!(!plays(&audio_pick(0), &named));
    for id in [json!(null), json!("")] {
        named["selected_tracks"]["audio"]["id"] = id;
        assert!(plays(&audio_pick(0), &named));
        assert!(!plays(&audio_pick(1), &named));
    }
}

#[test]
fn off_plays_when_the_plan_has_no_subtitle_whatever_the_file() {
    let mut other_file = plan(Some(0), None);
    other_file["source"]["media_file_id"] = json!("43");
    assert!(plays(&subtitle_pick(-1), &other_file));
    assert!(plays(&subtitle_pick(-1), &json!({})));
    assert!(!plays(&subtitle_pick(-1), &plan(Some(0), Some(1))));
    // A selection that names nothing is none.
    let nothing = json!({ "selected_tracks": { "subtitle": { "id": "", "index": -1 } } });
    assert!(plays(&subtitle_pick(-1), &nothing));
}

#[test]
fn the_same_place_in_another_file_is_another_track() {
    let second = json!({ "audio": { "index": 1 } });
    let of = |source: Value, effective: Value| json!({ "source": source, "effective_media_file_id": effective, "selected_tracks": second });
    let other = json!({ "media_file_id": "43" });
    assert!(!plays(&audio_pick(1), &of(other, json!("42"))));
    assert!(!plays(&audio_pick(1), &of(json!(null), json!("43"))));
    // A blank name is none, and a plan without any plays the file of the start.
    let blank = json!({ "media_file_id": " " });
    assert!(plays(&audio_pick(1), &of(blank.clone(), json!("42"))));
    assert!(plays(&audio_pick(1), &of(blank, json!(""))));
    let unnamed = serde_json::from_value(of(json!(null), json!(null))).unwrap();
    assert!(!player_plays(&audio_pick(1), &unnamed, Some("43")));
    assert!(!player_plays(&audio_pick(1), &unnamed, None));
}

#[test]
fn an_audio_track_is_remembered_as_the_file_describes_it() {
    assert_eq!(
        written(file(), plan(Some(1), None), &audio_pick(1)),
        json!({ "owner_id": "show", "kind": "audio", "body": { "audio_track_index": 1, "audio_language": "jpn",
            "track_signature": { "language": "jpn", "title": "Japanese", "codec": "ac3", "layout": "5.1" } } })
    );
    assert!(written(file(), plan(Some(5), None), &audio_pick(5)).is_null());
}

#[test]
fn a_subtitle_of_the_file_is_found_by_its_stream() {
    assert_eq!(
        written(file(), plan(None, Some(2)), &subtitle_pick(2)),
        json!({ "owner_id": "show", "kind": "subtitle", "body": { "subtitle_language": "eng",
            "subtitle_track_index": 2, "subtitle_mode": "always",
            "track_signature": { "source": "embedded", "language": "eng", "codec": "subrip", "label": "English SDH",
                "forced": false, "hearing_impaired": true } } })
    );
    // The file names its tracks in another order than the server numbers them: what plays is remembered, at its own place.
    let mut moved = file();
    moved["subtitle_tracks"].as_array_mut().unwrap().swap(0, 1);
    let write = written(moved, plan(None, Some(2)), &subtitle_pick(2));
    assert_eq!(write["body"]["track_signature"]["label"], "English SDH");
    assert_eq!(write["body"]["subtitle_track_index"], 1);
    // The server leaves out index 0.
    let first =
        json!({ "file_id": "42", "subtitle_tracks": [{ "language": "eng", "codec": "ass" }] });
    let mut of_first = plan(None, Some(1));
    of_first["subtitle"]["inventory"][1]["stream_index"] = json!(0);
    let write = written(first, of_first, &subtitle_pick(1));
    assert_eq!(write["body"]["track_signature"]["codec"], "ass");
}

#[test]
fn an_external_subtitle_is_found_by_its_place_among_them_if_it_is_still_the_same() {
    let write = written(file(), plan(None, Some(0)), &subtitle_pick(0));
    assert_eq!(write["body"]["subtitle_track_index"], 0);
    assert_eq!(write["body"]["subtitle_language"], "fre");
    assert_eq!(write["body"]["track_signature"]["source"], "external");
    let changes = [
        ("language", json!("de")),
        ("codec", json!("ass")),
        ("combined_index", json!(1)),
        ("combined_index", json!(-1)),
        ("combined_index", json!(null)),
        ("source", json!(null)),
    ];
    for (field, value) in changes {
        let mut changed = plan(None, Some(0));
        changed["subtitle"]["inventory"][0][field] = value.clone();
        let write = written(file(), changed, &subtitle_pick(0));
        assert!(write.is_null(), "{field} {value}: {write}");
    }
}

#[test]
fn what_the_file_doesnt_describe_is_not_remembered() {
    // It was downloaded during the film.
    assert!(written(file(), plan(None, Some(3)), &subtitle_pick(3)).is_null());
    let mut partial = file();
    partial["subtitle_tracks"].as_array_mut().unwrap().remove(0);
    assert!(written(partial, plan(None, Some(1)), &subtitle_pick(1)).is_null());
    let mut other = file();
    other["file_id"] = json!("43");
    assert!(written(other, plan(Some(1), None), &audio_pick(1)).is_null());
    let mut unlisted = plan(None, Some(1));
    unlisted["subtitle"]["inventory"] = json!(null);
    assert!(written(file(), unlisted, &subtitle_pick(1)).is_null());
}

/// Without ids the list is searched by the index.
#[test]
fn a_subtitle_without_an_id_is_the_one_with_its_index() {
    let mut unnamed = plan(None, Some(1));
    unnamed["selected_tracks"]["subtitle"]["id"] = json!(null);
    let write = written(file(), unnamed, &subtitle_pick(1));
    assert_eq!(
        write["body"]["track_signature"]["codec"],
        "hdmv_pgs_subtitle"
    );
}

/// The player has no row for Auto, so Off is a choice that the server keeps.
#[test]
fn off_is_remembered_as_off() {
    let off = json!({ "owner_id": "show", "kind": "subtitle",
        "body": { "subtitle_language": "", "subtitle_track_index": -1, "subtitle_mode": "off" } });
    assert_eq!(
        written(file(), plan(None, None), &subtitle_pick(-1)),
        off,
        "it needs no track of the file"
    );
}

#[test]
fn without_an_owner_nothing_is_remembered() {
    let title = episode(None, file());
    let title = title.played();
    let plan = serde_json::from_value(plan(Some(1), None)).unwrap();
    for pick in [audio_pick(1), subtitle_pick(-1)] {
        assert_eq!(player_write_for(&title, &plan, &pick, Some("42")), None);
    }
}
