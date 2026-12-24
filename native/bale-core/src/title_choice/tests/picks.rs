//! Which picks hold, and what a pick does to the others.

use super::*;

#[test]
fn version_change_carries_off_and_only_an_audio_ordinal_the_new_file_has() {
    // TVItemDetailView.swift selectVersion (Apple 417508d9): "other" has no audio tracks, so ordinal 1 goes; Off carries to
    // it and back to Auto's file.
    let mut choice = TitleChoice::default();
    let movie = title(
        "movie",
        "movie",
        json!([file("file"), { "file_id": "other" }]),
    );
    choice.pick(&movie, &audio(1));
    choice.pick(&movie, &subtitle(-1));
    assert_eq!(choice.picks_of(&movie), "audio 1, subtitles -1");
    assert_eq!(choice.pick(&movie, &version(Some("other"))), Picked::Kept);
    assert_eq!(choice.picks_of(&movie), "file other, subtitles -1");
    choice.pick(&movie, &version(None));
    assert_eq!(choice.picks_of(&movie), "subtitles -1");
}

#[test]
fn a_version_pick_moves_the_subtitle_and_keeps_the_audio_ordinal() {
    let audio_tracks = json!([{ "language": "en" }, { "language": "fr" }]);
    let subtitles = |languages: &[&str]| -> Value {
        let tracks = languages.iter();
        tracks
            .map(|language| json!({ "language": language, "codec": "srt" }))
            .collect()
    };
    let versions = json!([
        { "file_id": "14", "audio_tracks": audio_tracks, "subtitle_tracks": subtitles(&["en", "de", "fr"]) },
        { "file_id": "36", "audio_tracks": audio_tracks, "subtitle_tracks": subtitles(&["en", "de", "zh", "ja", "fr"]) }]);
    let last = json!({ "user_data": { "last_file_id": "14" } });
    let movie = titled("movie", "movie", versions, last);
    let mut choice = TitleChoice::default();
    choice.pick(&movie, &audio(1));
    choice.pick(&movie, &subtitle(2));
    choice.pick(&movie, &version(Some("36")));
    assert_eq!(choice.picks_of(&movie), "file 36, audio 1, subtitles 4");
    // A file without that track: Auto.
    choice.pick(&movie, &subtitle(3));
    choice.pick(&movie, &version(Some("14")));
    assert_eq!(choice.picks_of(&movie), "file 14, audio 1");
}

#[test]
fn next_up_selections_are_keyed_to_episode_and_do_not_leak_across_focused_targets() {
    let mut choice = TitleChoice::default();
    let first = episode("episode-a", json!([file("file")]));
    let second = episode("episode-b", json!([file("file")]));
    choice.pick(&first, &audio(1));
    choice.pick(&first, &subtitle(-1));
    assert_eq!(choice.picks_of(&second), "");
    assert_eq!(choice.picks_of(&first), "audio 1, subtitles -1");
}

#[test]
fn deleted_version_or_changed_automatic_file_cannot_retain_file_specific_indexes() {
    let mut choice = TitleChoice::default();
    let movie = title("movie", "movie", json!([file("file")]));
    let replaced = title("movie", "movie", json!([file("replacement")]));
    choice.pick(&movie, &audio(1));
    assert_eq!(choice.picks_of(&replaced), "");
    choice.pick(&movie, &version(Some("file")));
    assert_eq!(choice.picks_of(&movie), "file file");
    assert_eq!(choice.picks_of(&replaced), "");
    // It is gone for good, even if the file comes back.
    assert_eq!(choice.picks_of(&movie), "");
}

#[test]
fn a_track_that_the_file_lacks_falls_away() {
    let mut choice = TitleChoice::default();
    let mut both = file("file");
    both["subtitle_tracks"] =
        json!([{ "language": "en", "codec": "srt" }, { "language": "fr", "codec": "srt" }]);
    let movie = title("movie", "movie", json!([both]));
    choice.pick(&movie, &audio(1));
    choice.pick(&movie, &subtitle(1));
    assert_eq!(choice.picks_of(&movie), "audio 1, subtitles 1");
    let one_each = json!([{ "file_id": "file", "audio_tracks": [english()],
        "subtitle_tracks": [{ "language": "en", "codec": "srt" }] }]);
    assert_eq!(choice.picks_of(&title("movie", "movie", one_each)), "");
    // Off needs no track.
    choice.pick(&movie, &subtitle(-1));
    let none = title("movie", "movie", json!([{ "file_id": "file" }]));
    assert_eq!(choice.picks_of(&none), "subtitles -1");
}

#[test]
fn edition_picks_keep_version_on_auto_carry_tracks_and_remain_episode_scoped() {
    let cut = |id: &str, key: &str, resolution: &str| json!({ "file_id": id, "edition_key": key, "resolution": resolution, "audio_tracks": [english()] });
    let files = json!([
        cut("10", "theatrical", "1080p"),
        cut("30", "extended", "2160p"),
        cut("20", "extended", "1080p")
    ]);
    let last = json!({ "user_data": { "last_file_id": "10" } });
    let detail = titled("e", "episode", files.clone(), last);
    let mut choice = TitleChoice::default();
    choice.pick(&detail, &audio(0));
    choice.pick(&detail, &subtitle(-1));
    // TVItemDetailView.swift selectEdition (Apple 417508d9): the file changes, so audio goes and Off carries.
    assert_eq!(choice.pick(&detail, &edition("extended")), Picked::Kept);
    assert_eq!(
        choice.picks_of(&detail),
        "edition \"extended\", subtitles -1"
    );
    assert_eq!(
        choice.of(&detail).version().unwrap().file_id.as_deref(),
        Some("30")
    );
    assert_eq!(
        choice.picks_of(&title("another", "episode", files.clone())),
        ""
    );
    // An edition that shows the same file keeps both tracks.
    choice.pick(&detail, &audio(0));
    choice.pick(&detail, &edition("extended"));
    assert_eq!(
        choice.picks_of(&detail),
        "edition \"extended\", audio 0, subtitles -1"
    );
    // A Version pick inside the edition keeps the edition, and picking the edition puts Version back on Auto.
    choice.pick(&detail, &version(Some("20")));
    assert_eq!(
        choice.picks_of(&detail),
        "file 20, edition \"extended\", audio 0, subtitles -1"
    );
    choice.pick(&detail, &edition("extended"));
    assert_eq!(
        choice.picks_of(&detail),
        "edition \"extended\", subtitles -1"
    );
    // An edition that the title no longer has falls back to history.
    let first = title("e", "episode", json!([files[0]]));
    assert_eq!(choice.picks_of(&first), "");
}

#[test]
fn a_pick_is_no_place_in_a_list() {
    // The rows of a menu that is open while the title is read again keep what they stand for.
    let picks = [
        (json!({ "kind": "version", "file": "b" }), "file b"),
        (json!({ "kind": "audio", "track": 1 }), "file b, audio 1"),
        (
            json!({ "kind": "subtitles", "track": -1 }),
            "file b, audio 1, subtitles -1",
        ),
        (json!({ "kind": "audio" }), "file b, subtitles -1"),
        (json!({ "kind": "version", "file": null }), "subtitles -1"),
    ];
    let movie = title("movie", "movie", json!([file("a"), file("b")]));
    let mut choice = TitleChoice::default();
    for (pick, expected) in picks {
        choice.pick(&movie, &serde_json::from_value(pick).unwrap());
        assert_eq!(choice.picks_of(&movie), expected);
    }
}
