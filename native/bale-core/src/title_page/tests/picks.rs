//! Which file and tracks Play starts, as the page shows, saves and forgets them. What a pick does to the others is in
//! title_choice/tests.

use serde_json::{Value, json};

use super::*;
use crate::catalog::Page;

const NOT_SAVED: &str = "Couldn't save that playback choice. Try again.";

/// A file in English and Japanese, whose track in the place `effective` the server plays.
fn file(id: &str, effective: i64) -> Value {
    json!({ "file_id": id, "resolution": "2160p", "effective_audio_track_index": effective,
        "audio_tracks": [{ "language": "eng", "codec": "eac3", "layout": "5.1" },
            { "language": "jpn", "codec": "aac", "channels": 2 }],
        "subtitle_tracks": [{ "language": "eng", "codec": "subrip" }] })
}

fn title_of(id: &str, kind: &str, files: Value) -> Value {
    json!({ "content_id": id, "type": kind, "title": "Title", "versions": files })
}

fn page_of(kind: &str, files: Value) -> Driven {
    let mut server = Server::series(&[]);
    server.put("title m", title_of("m", kind, files));
    let mut page = Driven::new(server);
    page.event(viewer());
    page.open("m", kind);
    page.answer_all();
    page
}

fn movie() -> Driven {
    page_of("movie", json!([file("a", 0)]))
}

/// The episodes of the first season each have a file. Nobody is credited, so the details line is the file's alone.
fn series() -> Driven {
    let mut server = Server::series(&[4]);
    server.set("title s", "cast", Value::Null);
    for id in ["1.1", "1.2", "1.3", "1.4"] {
        server.set(&format!("title {id}"), "versions", json!([file(id, 0)]));
    }
    let mut page = Driven::new(server);
    page.event(viewer());
    page.open("s", "series");
    page.answer_all();
    page
}

/// They speak English, want no subtitles, and their console plays every track.
fn viewer() -> Value {
    let subtitles = json!({ "preferred_language": "en", "mode": "off", "show_forced": false });
    let audio = json!({ "decode_codecs": ["eac3"] });
    json!({ "event": "viewer", "match": null,
        "auto": { "audio_language": "en", "subtitles": subtitles, "audio": audio } })
}

impl Driven {
    fn pick(&mut self, kind: &str, name: &str, value: Value) {
        self.event(json!({ "event": "pick", "kind": kind, name: value }));
    }

    fn pick_audio(&mut self, track: impl Into<Option<i64>>) {
        self.pick("audio", "track", json!(track.into()));
    }

    fn pick_subtitles(&mut self, track: impl Into<Option<i64>>) {
        self.pick("subtitles", "track", json!(track.into()));
    }

    /// The titles of a selector's rows.
    fn menu(&mut self, kind: &str) -> Vec<String> {
        let menu = self.ask("menu", json!({ "kind": kind }));
        let rows = menu.as_array().into_iter().flatten();
        rows.map(|row| row["title"].as_str().unwrap().to_owned())
            .collect()
    }

    /// The server plays the track in this place of the title's file from now on.
    fn plays(&mut self, id: &str, effective: i64) {
        let file = json!([file(if id == "m" { "a" } else { id }, effective)]);
        self.server.set(&format!("title {id}"), "versions", file);
    }

    /// What a start of the title with this id is given; null when it has to be read first.
    fn start(&mut self, id: &str) -> Value {
        let title = self.page.title_to_start(id).cloned();
        let start = title.map(|title| self.page.launch(&title));
        serde_json::to_value(start).unwrap()
    }
}

#[test]
fn a_picked_track_shows_at_once_is_saved_and_its_title_is_read_again() {
    let mut page = movie();
    assert_eq!(page.details(), "English 5.1 · Subtitles off · 4K");
    page.pick_audio(1);
    assert_eq!(page.drew, "top");
    assert_eq!(page.details(), "Japanese Stereo · Subtitles off · 4K");
    let (ask, save) = page.saves[0].clone();
    let body = json!({ "audio_track_index": 1, "audio_language": "jpn",
        "track_signature": { "language": "jpn", "codec": "aac", "channels": 2 } });
    let expected =
        json!({ "step": "save", "ask": ask, "owner_id": "m", "kind": "audio", "body": body });
    assert_eq!(save, expected);
    assert_eq!(page.asked(), names(&[]));

    // Its flags may have changed since, and so may its text.
    page.toggle("favorite");
    page.plays("m", 1);
    page.server
        .set("title m", "overview", json!("Another text"));
    page.end_save(0, true);
    assert_eq!(page.drew, "");
    assert_eq!(page.asked(), names(&["tracks m"]));
    page.answer("tracks m");
    assert_eq!(page.drew, "top");
    assert_eq!(page.synopsis(), "");
    assert_eq!(page.more()[2], "Remove from Favorites");
    // The server's own track is this one now, so Auto names it.
    page.pick_audio(None);
    page.end_save(0, false);
    page.event(json!({ "event": "saved", "audio": true, "subtitle": false }));
    assert_eq!(page.more()[0], "Audio: Auto · Japanese · AAC · Stereo");
}

#[test]
fn a_pick_stays_when_the_server_refuses_it() {
    let mut page = movie();
    page.pick_audio(1);
    page.end_save(0, false);
    assert_eq!(
        (page.drew.as_str(), page.alert().as_str()),
        ("top", NOT_SAVED)
    );
    assert_eq!(page.asked(), names(&[]));
    // The next one starts without the message.
    page.pick_subtitles(0);
    assert_eq!(page.alert(), "");
    assert_eq!(page.details(), "Japanese Stereo · Subtitles English · 4K");
    // Landing and reading are told apart.
    page.end_save(0, true);
    page.server.refuse("title m");
    page.answer("tracks m");
    assert_eq!(
        (page.drew.as_str(), page.alert().as_str()),
        (
            "top",
            "Saved, but couldn't refresh playback choices. Try again."
        )
    );
    page.pick("edition", "edition", Value::Null);
    assert_eq!(page.alert(), "");
    assert_eq!(page.details(), "Japanese Stereo · Subtitles English · 4K");
}

#[test]
fn only_a_movies_and_an_episodes_tracks_are_saved() {
    let mut page = page_of("video", json!([file("a", 0)]));
    page.pick_audio(1);
    assert!(page.saves.is_empty());
    assert_eq!(page.asked(), names(&["tracks m"]));

    let mut page = page_of("movie", json!([file("a", 0), file("b", 0)]));
    page.pick("version", "file", json!("b"));
    assert_eq!(page.drew, "top");
    // The file has no such track: nothing is sent.
    page.pick_audio(7);
    assert_eq!(page.alert(), NOT_SAVED);
    assert!(page.saves.is_empty());
    assert_eq!(page.asked(), names(&[]));
}

#[test]
fn a_pick_and_a_watched_write_run_beside_each_other() {
    // The answers come in either order.
    for reads in [["state", "tracks m"], ["tracks m", "state"]] {
        for is_pick_first in [true, false] {
            let mut page = movie();
            if is_pick_first {
                page.pick_audio(1);
                page.toggle("watched");
            } else {
                page.toggle("watched");
                page.pick_audio(1);
            }
            page.end_save(0, true);
            assert_eq!(page.asked(), names(&["tracks m"]));
            // The state is read anew after it, and what is being read of the tracks still counts.
            page.end_write(true);
            assert_eq!(page.asked(), names(&["tracks m", "state"]));
            assert!(page.dropped.is_empty());
            page.plays("m", 1);
            let watched = json!({ "played": true });
            page.server.set("title m", "user_state", watched);
            for read in reads {
                page.answer(read);
            }
            assert_eq!(page.details(), "Japanese Stereo · Subtitles off · 4K");
            assert_eq!(page.more()[3], "Mark Movie Unwatched");
            assert_eq!(page.alert(), "");
        }
    }
}

#[test]
fn the_last_pick_counts_whatever_the_server_says_of_an_older_one() {
    // It took the older one, or refused it, after the newer one.
    for is_taken in [true, false] {
        let mut page = movie();
        page.pick_audio(1);
        page.pick_subtitles(0);
        page.end_save(1, true);
        assert_eq!(page.asked(), names(&["tracks m"]));
        page.end_save(0, is_taken);
        assert_eq!((page.drew.as_str(), page.alert().as_str()), ("", ""));
        assert_eq!(page.asked(), names(&["tracks m"]));
    }
    // What is being read for the older one says nothing of the newer one.
    let mut page = movie();
    page.pick_audio(1);
    page.end_save(0, true);
    page.pick_subtitles(0);
    assert_eq!(page.asked(), names(&[]));
    assert_eq!(page.dropped.len(), 1);
    page.asked = std::mem::take(&mut page.dropped);
    page.server.refuse("title m");
    page.answer("tracks m");
    assert_eq!((page.drew.as_str(), page.alert().as_str()), ("", ""));
    // The newer one's own failure counts, also when the older one was taken.
    page.end_save(0, false);
    assert_eq!(page.alert(), NOT_SAVED);
    // A file or an edition is no choice of the server's: the save goes on.
    let mut page = movie();
    page.pick_audio(1);
    page.pick("version", "file", Value::Null);
    page.end_save(0, true);
    assert_eq!(page.asked(), names(&["tracks m"]));
}

#[test]
fn a_pick_whose_title_no_longer_plays_goes_on_and_changes_nothing_else() {
    let mut page = series();
    assert_eq!(page.play(), "Play S01E02");
    page.pick_audio(1);
    page.on_episode("1.3");
    page.answer("episode 1.3");
    // The choice is the series'.
    let details = "Japanese Stereo · Subtitles off · 4K";
    assert_eq!(page.details(), details);
    assert_eq!(page.saves[0].1["owner_id"], "s");
    page.plays("1.2", 1);
    page.end_save(0, true);
    assert_eq!(page.asked(), names(&["tracks 1.2"]));
    page.answer("tracks 1.2");
    assert_eq!(page.details(), details);
    assert_eq!(page.start("1.2"), Value::Null);
    assert_eq!(page.start("1.3")["audio_index"], Value::Null);

    // The episode it was picked for keeps it.
    page.on_episode("1.2");
    page.answer("episode 1.2");
    assert_eq!(page.start("1.2")["audio_index"], 1);

    // Another page may have taken this one's place on screen meanwhile.
    page.pick_audio(0);
    page.leave();
    page.end_save(0, true);
    assert_eq!(page.asked(), names(&["tracks 1.2"]));
    page.answer("tracks 1.2");
    page.come_back(false, Value::Null);
    assert_eq!(page.details(), "English 5.1 · Subtitles off · 4K");
}

#[test]
fn a_pick_is_of_the_title_as_its_menu_showed_it() {
    let mut page = page_of("movie", json!([file("a", 0)]));
    assert_eq!(page.menu("audio").len(), 3);
    // The library got the tracks the other way round while the menu was open.
    let mut turned = file("a", 0);
    turned["audio_tracks"].as_array_mut().unwrap().reverse();
    page.server.set("title m", "versions", json!([turned]));
    page.leave();
    page.come_back(true, Value::Null);
    page.answer_all();
    page.pick_audio(1);
    assert_eq!(page.saves[0].1["body"]["audio_language"], "jpn");

    // Play has gone on to another episode: the menu's rows say nothing about that one.
    let mut page = series();
    page.menu("subtitles");
    page.on_episode("1.3");
    page.answer("episode 1.3");
    page.pick_subtitles(0);
    assert_eq!(page.drew, "");
    assert!(page.saves.is_empty());
    page.pick_subtitles(0);
    assert_eq!(page.details(), "English 5.1 · Subtitles English · 4K");
}

#[test]
fn what_the_player_saved_ends_the_pages_picks_of_that_kind() {
    let mut page = series();
    page.pick_audio(1);
    page.pick_subtitles(0);
    let saved = json!({ "event": "saved", "audio": true, "subtitle": false });
    page.leave();
    page.event(saved);
    page.come_back(true, Value::Null);
    assert_eq!(page.details(), "English 5.1 · Subtitles English · 4K");
    page.plays("1.2", 1);
    page.answer("state");
    assert_eq!(page.details(), "Japanese Stereo · Subtitles English · 4K");
    let start = page.start("1.2");
    assert_eq!(
        (&start["audio_index"], &start["subtitle_index"]),
        (&Value::Null, &json!(0))
    );
    // A page without its title has nothing to forget.
    let mut page = Driven::new(Server::series(&[1]));
    page.open("s", "series");
    page.event(json!({ "event": "saved", "audio": true, "subtitle": true }));
    assert_eq!(page.drew, "");
}

#[test]
fn the_details_line_waits_for_the_next_episodes_own_title() {
    let mut page = series();
    page.pick_audio(1);
    let mut other = file("1.3", 0);
    other["resolution"] = json!("1080p");
    page.server.set("title 1.3", "versions", json!([other]));
    let before = "Japanese Stereo · Subtitles off · 4K";
    page.on_episode("1.3");
    assert_eq!(
        (page.play().as_str(), page.details().as_str()),
        ("Play S01E03", before)
    );
    // It has no tracks to pick yet, and nothing to start.
    assert_eq!(page.menu("audio"), names(&[]));
    assert_eq!(page.more()[0], "Show Series Info");
    assert_eq!(page.start("1.3"), Value::Null);
    page.answer("episode 1.3");
    assert_eq!(page.details(), "Japanese Stereo · Subtitles off · HD");
    assert!(page.more()[0].starts_with("Audio: "));

    // One that can't be read is no longer waited for.
    page.server.refuse("title 1.4");
    page.on_episode("1.4");
    assert_eq!(page.details(), "Japanese Stereo · Subtitles off · HD");
    page.answer("episode 1.4");
    assert_eq!((page.drew.as_str(), page.details().as_str()), ("top", ""));
}

#[test]
fn a_start_after_a_return_waits_for_the_title_to_be_read_again() {
    let mut page = movie();
    let start = json!({ "file_id": null, "edition_id": null, "audio_index": null, "subtitle_index": -1,
        "starts_over": false });
    assert_eq!(page.start("m"), start);
    assert_eq!(page.start("other"), Value::Null);
    page.leave_and_return(false, Value::Null);
    assert_eq!(page.start("m"), start);
    page.leave_and_return(true, Value::Null);
    assert_eq!(page.start("m"), Value::Null);
    page.answer("state");
    assert_eq!(page.start("m"), start);
    // After a state that can't be read each start reads its title by itself.
    page.leave_and_return(true, Value::Null);
    page.server.refuse("state");
    page.answer("state");
    assert_eq!(page.start("m"), Value::Null);
    page.pick_audio(1);
    page.end_save(0, true);
    page.answer("tracks m");
    assert_eq!(page.start("m")["audio_index"], 1);
}

#[test]
fn only_the_state_after_a_return_brings_other_tracks() {
    for has_left in [false, true] {
        let mut page = series();
        page.plays("1.2", 1);
        if has_left {
            page.leave_and_return(true, Value::Null);
        } else {
            page.toggle("watched");
            page.end_write(true);
        }
        page.answer("state");
        let track = if has_left {
            "Japanese Stereo"
        } else {
            "English 5.1"
        };
        assert_eq!(page.details(), format!("{track} · Subtitles off · 4K"));
    }
    // A title that plays itself takes them alike.
    let mut page = movie();
    page.plays("m", 1);
    page.leave_and_return(true, Value::Null);
    page.answer("state");
    assert_eq!(page.details(), "Japanese Stereo · Subtitles off · 4K");
}

#[test]
fn more_has_the_selectors_that_can_open_above_the_pages_own_rows() {
    let mut extended = file("b", 0);
    extended["edition_key"] = json!("extended");
    extended["resolution"] = json!("1080p");
    let files = json!([file("a", 0), file("c", 0), extended]);
    let mut page = page_of("movie", files.clone());
    let rows = [
        "Audio: Auto · English · EAC3 · 5.1",
        "Subtitles: Auto · None",
        "Edition: Standard",
        "Version: Auto · 4K",
        "Add to Favorites",
        "Mark Movie Watched",
    ];
    assert_eq!(page.more(), rows);
    let more = page.ask("more", json!({}));
    assert_eq!(more["divider_before"], 4);
    let kinds: Vec<_> = (0..4).map(|row| &more["rows"][row]["selector"]).collect();
    assert_eq!(kinds, ["audio", "subtitles", "edition", "version"]);
    // The extended edition has one file.
    page.pick("edition", "edition", json!("extended"));
    let rows = page.more();
    assert_eq!(rows[2..4], ["Edition: Extended", "Add to Favorites"]);
    assert_eq!(page.menu("version"), names(&[]));

    // An audiobook can't play yet; a title without files has nothing to choose from.
    let mut book = page_of("audiobook", files);
    assert_eq!(book.more(), ["Add to Favorites", "Mark as Watched"]);
    assert_eq!(book.ask("more", json!({}))["divider_before"], 0);
    let mut empty = page_of("movie", json!([]));
    assert_eq!(empty.more(), ["Add to Favorites", "Mark Movie Watched"]);
}

#[test]
fn what_auto_goes_by_may_come_before_the_page_opens_and_outlives_a_retry() {
    let mut page = Driven::new(Server::series(&[]));
    page.event(viewer());
    assert_eq!((page.asked(), page.steps.len()), (names(&[]), 0));
    page.open("m", "movie");
    page.answer("title m");
    page.server
        .put("title m", title_of("m", "movie", json!([file("a", 0)])));
    page.open("m", "movie");
    page.answer_all();
    assert_eq!(page.details(), "English 5.1 · Subtitles off · 4K");
    page.pick_audio(1);
    page.open("m", "movie");
    page.answer_all();
    assert_eq!(page.details(), "Japanese Stereo · Subtitles off · 4K");
    // Another language in Settings.
    let mut other = viewer();
    other["auto"]["subtitles"]["mode"] = json!("always");
    page.event(other.clone());
    assert_eq!(page.drew, "top");
    assert_eq!(page.details(), "Japanese Stereo · Subtitles English · 4K");
    // Read again on each visit, it mostly says the same.
    page.event(other);
    assert_eq!(page.drew, "");
}

#[test]
fn the_shown_file_is_named_when_it_is_an_av1_one() {
    let mut av1 = file("a", 0);
    av1["codec_video"] = json!(" AV1 ");
    let mut page = page_of("movie", json!([av1, file("b", 0)]));
    let shown = |page: &mut Driven| page.ask("av1_file", json!({}));
    assert_eq!(shown(&mut page), json!({ "title": "m", "file": "a" }));
    page.pick("version", "file", json!("b"));
    assert_eq!(shown(&mut page), Value::Null);
    assert_eq!(shown(&mut Driven::new(Server::default())), Value::Null);
}

/// The debug server's `play` with a file, which has read the title for it.
#[test]
fn a_file_the_page_did_not_know_is_picked_with_the_title_it_was_found_in() {
    let mut page = movie();
    page.menu("version");
    let mut read = title_of("m", "movie", json!([file("a", 0), file("b", 1)]));
    read["user_data"] =
        json!({ "position_seconds": 600, "duration_seconds": 3600, "last_file_id": "b" });
    page.server.put("title m", read);
    let read = Page::Title(page.server.title("m").unwrap());
    let pick = json!({ "event": "pick", "kind": "version", "file": "b" });
    let steps = page
        .page
        .step_json(pick.to_string().as_bytes(), Some(&read))
        .unwrap();
    assert_eq!(steps, br#"[{"step":"draw","what":"top"}]"#);
    assert_eq!(page.start("m")["file_id"], "b");
    assert_eq!(page.ask("debug", json!({}))["file"], "b");
    let title = page.page.title_to_start("m").unwrap();
    assert_eq!(title.playback_position_seconds, Some(600.0));
}

#[test]
fn a_page_names_its_title_whose_choices_it_keeps_and_plays_episode() {
    let mut page = series();
    let ids = page.ask("ids", json!({}));
    assert_eq!(ids, json!({ "title": "s", "owner": "s", "play": "1.2" }));
    let ids = movie().ask("ids", json!({}));
    assert_eq!(ids, json!({ "title": "m", "owner": "m", "play": null }));
    let mut page = Driven::new(Server::series(&[1]));
    page.open("s", "series");
    assert_eq!(page.ask("ids", json!({})), Value::Null);
}
