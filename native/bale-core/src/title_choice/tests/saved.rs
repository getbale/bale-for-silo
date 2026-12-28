//! What the server keeps of a pick, and how long a pick stays over the server's own answers.

use super::*;
use crate::track_preferences::{PlayedTitle, PlayerTrackPick, player_write_for};

#[test]
fn page_auto_reset_outlives_its_write_until_the_same_items_effective_audio_changes() {
    // TvTrackSelectionPersistenceTest.kt: DELETE can land before loaded detail fields are refreshed.
    let detail = episode("e1", json!([file("file")]));
    let mut choice = TitleChoice::default();
    choice.set_viewer(viewer(json!("en"), Value::Null, &["aac", "ac3"]));
    assert_eq!(choice.audio_of(&detail), "Auto · Japanese · AC3 · 5.1");
    choice.pick(&detail, &audio(None));
    assert_eq!(choice.audio_of(&detail), "Auto · English · AAC · Stereo");
    assert_eq!(choice.checked(&detail, SelectorKind::Audio), ["Auto"]);

    let mut refreshed = file("file");
    refreshed["effective_audio_track_index"] = json!(0);
    let refreshed = episode("e1", json!([refreshed]));
    choice.set_viewer(viewer(json!("ja"), Value::Null, &["aac", "ac3"]));
    assert_eq!(choice.audio_of(&refreshed), "Auto · English · AAC · Stereo");
}

#[test]
fn pending_series_pick_follows_signatures_across_episodes_and_versions_without_changing_menu_checks()
 {
    let mut choice = TitleChoice::default();
    choice.set_viewer(viewer(json!("en"), Value::Null, &["aac", "ac3"]));
    let first = episode("e1", json!([file("file")]));
    // Its effective track is another ordinal, and isn't the same series' answer to the pick.
    let second = episode("e2", json!([turned("other", json!(1))]));
    choice.pick(&first, &audio(1));
    assert_eq!(choice.audio_of(&second), "Auto · Japanese · AC3 · 5.1");
    assert_eq!(choice.picks_of(&second), "");
    assert_eq!(choice.checked(&second, SelectorKind::Audio), ["Auto"]);
    let other_series = json!({ "series_id": "another-show" });
    let other_series = titled(
        "e2",
        "episode",
        json!([turned("other", json!(1))]),
        other_series,
    );
    assert_eq!(
        choice.audio_of(&other_series),
        "Auto · English · AAC · Stereo"
    );
    assert_eq!(choice.audio_of(&second), "Auto · Japanese · AC3 · 5.1");
}

#[test]
fn version_and_edition_changes_keep_the_series_overlay() {
    let mut choice = TitleChoice::default();
    choice.set_viewer(viewer(json!("en"), Value::Null, &["aac", "ac3"]));
    let movie = title(
        "movie",
        "movie",
        json!([file("file"), turned("other", json!(1))]),
    );
    choice.pick(&movie, &audio(1));
    choice.pick(&movie, &version(Some("other")));
    // Apple's selectVersion keeps an ordinal the new file has.
    assert_eq!(choice.picks_of(&movie), "file other, audio 1");
    let picked = choice.audio["movie"].choice.clone().unwrap();
    assert_eq!(picked.audio_language.as_deref(), Some("jpn"));
    choice.pick(&movie, &audio(None));
    assert!(choice.audio["movie"].choice.is_none());
    choice.pick(&movie, &version(None));
    choice.pick(&movie, &edition(""));
    assert_eq!(choice.picks_of(&movie), "edition \"\"");
    assert!(choice.audio["movie"].choice.is_none());
}

#[test]
fn next_up_picks_write_series_signatures_and_auto_takes_them_back() {
    let mut both = file("file");
    both["subtitle_tracks"] = json!([{ "index": 10, "language": "eng", "codec": "srt" },
        { "index": 0, "language": "fre", "codec": "srt", "title": "SDH", "external": true }]);
    let detail = episode("episode-42", json!([both]));
    let mut choice = TitleChoice::default();
    let signature = json!({ "language": "jpn", "title": "Director Commentary", "codec": "ac3", "layout": "5.1" });
    let body =
        json!({ "audio_track_index": 1, "audio_language": "jpn", "track_signature": signature });
    assert_eq!(
        write(choice.pick(&detail, &audio(1))),
        json!({ "owner_id": "show", "kind": "audio", "body": body })
    );
    let signature = json!({ "source": "external", "language": "fre", "codec": "srt", "label": "SDH", "forced": false,
        "hearing_impaired": true });
    let body = json!({ "subtitle_language": "fre", "subtitle_track_index": 0, "subtitle_mode": "always",
        "track_signature": signature });
    assert_eq!(
        write(choice.pick(&detail, &subtitle(0))),
        json!({ "owner_id": "show", "kind": "subtitles", "body": body })
    );
    let nothing = |kind: &str| json!({ "owner_id": "show", "kind": kind, "body": null });
    assert_eq!(write(choice.pick(&detail, &audio(None))), nothing("audio"));
    assert_eq!(
        write(choice.pick(&detail, &subtitle(None))),
        nothing("subtitles")
    );
}

#[test]
fn subtitle_off_and_movie_owner_match_official_server_choice() {
    let movie = title("movie", "movie", json!([file("file")]));
    let off =
        json!({ "subtitle_language": "", "subtitle_track_index": -1, "subtitle_mode": "off" });
    assert_eq!(
        write(TitleChoice::default().pick(&movie, &subtitle(-1))),
        json!({ "owner_id": "movie", "kind": "subtitles", "body": off })
    );
}

#[test]
fn container_version_and_edition_selections_never_write_server_preferences() {
    let files = || json!([file("a"), file("b")]);
    let mut choice = TitleChoice::default();
    let movie = title("movie", "movie", files());
    assert_eq!(choice.pick(&movie, &version(Some("b"))), Picked::Kept);
    assert_eq!(choice.pick(&movie, &edition("")), Picked::Kept);
    // Only a movie's and an episode's tracks are kept; the others are read again all the same.
    for kind in ["series", "season", "extra", "video"] {
        let other = title(kind, kind, files());
        assert_eq!(choice.pick(&other, &audio(1)), Picked::Track(None));
        assert_eq!(choice.pick(&other, &subtitle(-1)), Picked::Track(None));
        assert_eq!(choice.picks_of(&other), "audio 1, subtitles -1");
        assert!(!choice.audio.contains_key(kind));
    }
    // Without a file there is no track to keep.
    let empty = title("empty", "movie", json!([]));
    assert_eq!(choice.pick(&empty, &audio(None)), Picked::Kept);
}

#[test]
fn a_track_the_file_lacks_is_refused() {
    let movie = title("movie", "movie", json!([file("file")]));
    let mut choice = TitleChoice::default();
    for pick in [audio(2), audio(-1), subtitle(0)] {
        assert_eq!(choice.pick(&movie, &pick), Picked::Refused);
    }
    assert_eq!(choice.picks_of(&movie), "");
    assert!(choice.audio.is_empty());
}

#[test]
fn detail_puts_its_picks_of_the_saved_kinds_back_on_auto() {
    let mut other = file("43");
    other["subtitle_tracks"] = json!([{ "language": "fre", "codec": "srt" }]);
    let movie = title("movie-7", "movie", json!([file("42"), other]));
    let mut choice = TitleChoice::default();
    choice.pick(&movie, &version(Some("43")));
    choice.pick(&movie, &audio(1));
    choice.pick(&movie, &subtitle(0));
    assert_eq!(choice.picks_of(&movie), "file 43, audio 1, subtitles 0");
    let saved = |audio, subtitle| PlayerTrackChoiceReturn {
        owner_id: "movie-7".to_owned(),
        audio,
        subtitle,
    };
    // Roku 3ae62aa reseedTracks: the player saved a subtitle; the page's Subtitles pick goes back to Auto.
    choice.forget_tracks(&saved(false, true));
    assert_eq!(choice.picks_of(&movie), "file 43, audio 1");
    assert!(choice.of(&movie).picked_audio.is_some());
    // ...and audio: the page's pick and its overlay over stale details go, so Auto follows the server again.
    choice.forget_tracks(&saved(true, false));
    assert_eq!(choice.picks_of(&movie), "file 43");
    assert!(choice.of(&movie).picked_audio.is_none());
}

#[test]
fn a_pick_in_the_player_saves_what_the_same_pick_on_the_page_does() {
    let mut both = file("42");
    // The server lists the embedded tracks first, and numbers the external one first: 0 is French.
    both["subtitle_tracks"] = json!([{ "index": 3, "language": "eng", "codec": "hdmv_pgs_subtitle", "title": "English" },
        { "index": 4, "language": "eng", "codec": "subrip", "title": "English SDH", "hearing_impaired": true },
        { "index": 5, "language": "fre", "codec": "subrip", "external": true }]);
    let detail = episode("episode-42", json!([both]));
    let inventory = json!([
        { "source": "external", "combined_index": 0, "track_id": "file:42:subtitle:0", "language": "fre", "codec": "subrip" },
        { "source": "embedded", "stream_index": 3, "combined_index": 1, "track_id": "file:42:subtitle:1",
            "language": "eng", "codec": "hdmv_pgs_subtitle" },
        { "source": "embedded", "stream_index": 4, "combined_index": 2, "track_id": "file:42:subtitle:2",
            "language": "eng", "codec": "subrip" }]);
    let saved_by_player = |kind: &str, index: i32| {
        let selected =
            json!({ (kind): { "id": format!("file:42:{kind}:{index}"), "index": index } });
        let plan = json!({ "source": { "media_file_id": "42" }, "selected_tracks": selected, "subtitle": { "inventory": inventory } });
        let pick = PlayerTrackPick {
            kind: serde_json::from_value(json!(kind)).unwrap(),
            index,
            file_id: "42".to_owned(),
        };
        let title = PlayedTitle {
            owner_id: Some("show".to_owned()),
            versions: detail.versions(),
        };
        let write = player_write_for(
            &title,
            &serde_json::from_value(plan).unwrap(),
            &pick,
            Some("42"),
        );
        let mut write = serde_json::to_value(write.unwrap()).unwrap();
        // The page has the server's word for the kind.
        if kind == "subtitle" {
            write["kind"] = json!("subtitles");
        }
        write
    };
    let mut choice = TitleChoice::default();
    let mut saved_by_page = |pick: Pick| write(choice.pick(&detail, &pick));
    assert_eq!(saved_by_page(audio(1)), saved_by_player("audio", 1));
    for track in [-1, 0, 1, 2] {
        assert_eq!(
            saved_by_page(subtitle(track)),
            saved_by_player("subtitle", track),
            "{track}"
        );
    }
}
