//! The Options shelf.

use bale_core::api::ApiError;
use bale_core::playback_closed_captions::ClosedCaptionsState;
use bale_core::viewer_settings::NextEpisodeMode;
use serde_json::json;
use ui::shelf::{Content, Info, Shelf};

use super::visit::*;
use crate::player_face::calls::Call;
use crate::player_face::facts::{Facts, Media};
use crate::player_face::{Opened, PlayerFace};

fn shelf(visit: &Visit) -> &Shelf {
    visit.screen.shelf.as_ref().expect("the shelf is open")
}

fn tab(visit: &Visit) -> &str {
    let shelf = shelf(visit);
    &shelf.tabs[shelf.tab]
}

/// The pills of the tab: checked ones with a star, and those that can't be chosen in brackets.
fn pills(visit: &Visit) -> Vec<String> {
    let Content::Pills(pills) = &shelf(visit).content else {
        panic!("no pills: {:?}", shelf(visit).content);
    };
    let pill = |pill: &ui::shelf::Pill| {
        let star = if pill.selected { "*" } else { "" };
        let label = format!("{star}{}", pill.label);
        if pill.enabled {
            label
        } else {
            format!("({label})")
        }
    };
    pills.items.iter().map(pill).collect()
}

/// Opens it from the button with this glyph.
fn open_from(visit: &mut Visit, glyph: &str) {
    if !visit.screen.are_controls_shown {
        visit.tap(ENTER);
    }
    for _ in 0..9 {
        visit.tap(LEFT);
    }
    for _ in 0..9 {
        if visit.screen.at() != glyph {
            visit.tap(RIGHT);
        }
    }
    assert_eq!(visit.screen.at(), glyph);
    visit.tap(ENTER);
}

/// Goes to this tab from the first one.
fn go_to(visit: &mut Visit, name: &str) {
    visit.tap(PAD_MENU);
    while tab(visit) != name {
        visit.tap(RIGHT);
    }
}

#[test]
fn its_tabs_are_those_with_something_to_show() {
    let mut visit = Visit::plays(&film());
    visit.tap(PAD_MENU);
    assert_eq!(
        shelf(&visit).tabs,
        ["INFO", "STATS", "VIDEO", "AUDIO", "SUBTITLES", "CHAPTERS"]
    );
    assert_eq!((tab(&visit), shelf(&visit).on_tab), ("INFO", true));
    assert_eq!(shelf(&visit).opener, "options");
    assert_eq!(visit.said(), "Info");

    // One audio track still has a tab; Off alone has none, unless its button asks for it.
    let mut visit = Visit::plays(&episode());
    visit.figures = None;
    visit.tap(PAD_MENU);
    assert_eq!(shelf(&visit).tabs, ["INFO", "VIDEO", "AUDIO"]);
    visit.tap(PAD_MENU);
    assert!(visit.screen.shelf.is_none());
    open_from(&mut visit, "subtitles");
    assert_eq!(shelf(&visit).tabs, ["INFO", "VIDEO", "AUDIO", "SUBTITLES"]);
    assert_eq!(pills(&visit), ["*Off"]);

    let mut bare = film();
    bare["versions"] = json!([]);
    let mut visit = Visit::plays(&bare);
    visit.figures = None;
    visit.tap(PAD_MENU);
    assert_eq!(shelf(&visit).tabs, ["INFO", "VIDEO"]);
}

#[test]
fn left_and_right_walk_the_tabs_to_their_ends() {
    let mut visit = Visit::plays(&film());
    visit.tap(PAD_MENU);
    visit.tap(LEFT);
    assert_eq!(tab(&visit), "INFO");
    for name in [
        "STATS",
        "VIDEO",
        "AUDIO",
        "SUBTITLES",
        "CHAPTERS",
        "CHAPTERS",
    ] {
        visit.tap(RIGHT);
        assert_eq!(tab(&visit), name);
    }
    assert_eq!(visit.said(), "Chapters");
    // Down on a tab without anything to choose stays.
    for _ in 0..5 {
        visit.tap(LEFT);
    }
    visit.tap(DOWN);
    assert!(shelf(&visit).on_tab);
}

#[test]
fn a_tracks_button_opens_on_the_track_that_plays() {
    let mut visit = Visit::plays(&film());
    open_from(&mut visit, "audio");
    assert_eq!(
        pills(&visit),
        ["*English · AAC · Stereo · Default", "Japanese · AC3 · 5.1"]
    );
    assert_eq!((shelf(&visit).item, shelf(&visit).on_tab), (Some(0), false));
    // Narrator tells tracks of one language apart as the screen does.
    assert_eq!(visit.said(), "English, AAC · Stereo · Default, Selected");
    visit.tap(LEFT);
    assert_eq!(shelf(&visit).item, Some(0));
    visit.tap(RIGHT);
    visit.tap(RIGHT);
    assert_eq!(shelf(&visit).item, Some(1));
    // Down stays, Up goes back to the tab.
    visit.tap(DOWN);
    assert_eq!(shelf(&visit).item, Some(1));
    visit.tap(UP);
    assert!(shelf(&visit).on_tab);
    assert_eq!(visit.said(), "Audio");
    visit.tap(DOWN);
    assert_eq!(shelf(&visit).item, Some(0));
}

#[test]
fn a_track_is_picked_and_the_shelf_stays() {
    let mut visit = Visit::plays(&film());
    open_from(&mut visit, "audio");
    visit.take();
    visit.tap(RIGHT);
    visit.key(ENTER, true, true);
    visit.key(ENTER, true, false);
    assert_eq!(visit.take_deeds(), ["audio 1"]);
    // The one that plays can be picked too: that is a choice to remember.
    visit.tap(LEFT);
    visit.tap(ENTER);
    assert_eq!(visit.take_deeds(), ["audio 0"]);
    let mut plan = plan();
    plan["selected_tracks"]["audio"]["index"] = json!(1);
    visit.take_plan(&plan);
    visit.with(PlayerFace::pick_ended);
    assert_eq!(pills(&visit)[1], "*Japanese · AC3 · 5.1");
    visit.back();
    open_from(&mut visit, "subtitles");
    visit.take();
    visit.tap(RIGHT);
    visit.tap(ENTER);
    assert_eq!(visit.take_deeds(), ["subtitle 0"]);
}

#[test]
fn a_subtitle_that_cant_be_shown_is_listed_and_stepped_over() {
    let mut film = film();
    film["versions"][0]["subtitle_tracks"] = json!([
        { "index": 3, "language": "eng", "codec": "subrip" },
        { "index": 4, "language": "fre", "codec": " " },
        { "index": 5, "language": "ger", "codec": "subrip" }]);
    let mut visit = Visit::plays(&film);
    open_from(&mut visit, "subtitles");
    let rows = pills(&visit);
    let disabled = rows.iter().position(|row| row.starts_with('('));
    let Some(disabled) = disabled else {
        panic!("every subtitle can be chosen: {rows:?}");
    };
    visit.tap(UP);
    visit.tap(DOWN);
    for _ in 0..4 {
        visit.tap(RIGHT);
        assert_ne!(shelf(&visit).item, Some(disabled));
    }
    assert_eq!(shelf(&visit).item, Some(rows.len() - 1));
}

#[test]
fn closed_captions_have_a_row_for_each_channel_after_the_servers() {
    let mut visit = Visit::plays(&film());
    open_from(&mut visit, "subtitles");
    let captions = |found, channel, is_on| ClosedCaptionsState {
        channel,
        found,
        selected: u8::from(is_on),
        ..ClosedCaptionsState::new()
    };
    let mut rows = |captions| {
        visit.with(|face, now| face.tracks(captions, now));
        visit.with(PlayerFace::pick_ended);
        pills(&visit).split_off(1)
    };
    let servers = ["English · SRT", "French · SRT"];
    let with = |captions: &[&'static str]| [&servers[..], captions].concat();
    assert_eq!(rows(captions(0, 1, false)), servers);
    // The first channel alone is just "CC".
    assert_eq!(rows(captions(1, 1, false)), with(&["CC"]));
    assert_eq!(rows(captions(5, 1, false)), with(&["CC1", "CC3"]));
    assert_eq!(rows(captions(4, 3, false)), with(&["CC3"]));
    // While they are on theirs is the only one that is checked, also one that wasn't found.
    assert_eq!(rows(captions(5, 3, true)), with(&["CC1", "*CC3"]));
    assert_eq!(rows(captions(0, 2, true)), with(&["*CC2"]));
    assert_eq!(pills(&visit)[0], "Off");
    assert_eq!(visit.button("subtitles").unwrap().value, "CC2");
    // Each has an index that no track of the server's has.
    visit.with(|face, now| face.tracks(captions(15, 1, false), now));
    visit.with(PlayerFace::pick_ended);
    visit.take();
    for _ in 0..9 {
        visit.tap(RIGHT);
    }
    visit.tap(ENTER);
    assert_eq!(visit.take_deeds(), ["subtitle -5"]);
}

#[test]
fn captions_alone_are_worth_a_tab() {
    let mut visit = Visit::plays(&episode());
    let captions = ClosedCaptionsState {
        found: 1,
        ..ClosedCaptionsState::new()
    };
    visit.with(|face, now| face.tracks(captions, now));
    visit.tap(PAD_MENU);
    assert!(shelf(&visit).tabs.contains(&"SUBTITLES".to_owned()));
}

#[test]
fn auto_play_goes_between_two_of_its_settings() {
    let mut visit = Visit::plays(&episode());
    visit.wait(100);
    visit.calls.clear();
    go_to(&mut visit, "VIDEO");
    assert_eq!(pills(&visit), ["*Auto-play next · On"]);
    let Content::Pills(row) = &shelf(&visit).content else {
        unreachable!()
    };
    assert_eq!(row.hint, "Plays the next episode when this one ends");
    visit.tap(DOWN);
    assert_eq!(visit.said(), "Auto-play next On");
    visit.tap(ENTER);
    assert_eq!(pills(&visit), ["*Auto-play next · Off"]);
    assert_eq!(visit.said(), "Auto-play next Off");
    let save = |mode| Call::SaveMode {
        attempt: 1,
        viewer: 0,
        mode,
    };
    assert_eq!(visit.calls, [save(NextEpisodeMode::Ask)]);
    // One that can't be saved: what is known counts again.
    visit.answer(Err(ApiError::Unreadable));
    assert_eq!(pills(&visit), ["*Auto-play next · On"]);
    visit.tap(ENTER);
    visit.tap(ENTER);
    assert_eq!(visit.calls[1], save(NextEpisodeMode::AutoPlay));
}

#[test]
fn a_chapter_closes_it_and_seeks() {
    let mut visit = Visit::plays(&film());
    go_to(&mut visit, "CHAPTERS");
    let Content::Chapters(tiles) = &shelf(&visit).content else {
        panic!("no chapters");
    };
    let captions: Vec<&str> = tiles.iter().map(|tile| tile.caption.as_str()).collect();
    assert_eq!(captions, ["01 · 0:00", "02 · 5:00", "03 · 10:00"]);
    visit.tap(DOWN);
    assert_eq!(visit.said(), "Opening");
    visit.tap(RIGHT);
    assert_eq!(visit.said(), " ");
    visit.tap(RIGHT);
    visit.tap(RIGHT);
    assert_eq!(visit.said(), "The end");
    visit.take();
    visit.tap(ENTER);
    assert!(visit.screen.shelf.is_none());
    assert!(visit.screen.are_controls_shown);
    assert_eq!(visit.screen.at(), "options");
    assert_eq!(visit.take_deeds(), ["seek 600"]);
}

#[test]
fn chapters_come_in_their_order_with_the_films_own_clock() {
    let mut film = film();
    film["versions"][0]["chapters"] = json!([
        { "start_seconds": 3600 }, { "title": "Nowhere" }, { "start_seconds": 151 }, { "start_seconds": -4 }]);
    let mut visit = Visit::plays(&film);
    visit.facts.duration = 7200.0;
    go_to(&mut visit, "CHAPTERS");
    let Content::Chapters(tiles) = &shelf(&visit).content else {
        panic!("no chapters");
    };
    let captions: Vec<&str> = tiles.iter().map(|tile| tile.caption.as_str()).collect();
    assert_eq!(captions, ["01 · 0:02:31", "02 · 1:00:00"]);
    visit.tap(DOWN);
    assert_eq!(visit.said(), "Chapter 1");
}

#[test]
fn the_chapters_pictures_come_one_after_another() {
    let mut visit = Visit::plays(&film());
    visit.tap(PAD_MENU);
    assert!(visit.pictures.is_empty());
    for _ in 0..5 {
        visit.tap(RIGHT);
    }
    // One without a picture is passed over.
    assert_eq!(visit.pictures.len(), 1);
    assert_eq!(visit.picture(Some("/one")), "https://s.example/c/1.jpg");
    assert_eq!(visit.picture(None), "https://s.example/c/3.jpg");
    assert!(visit.pictures.is_empty());
    let pictures = &visit.screen.shelf_pictures;
    assert_eq!(pictures[0], ("0".to_owned(), Some("/one".into())));
    assert_eq!(pictures[1], ("2".to_owned(), None));
    // They are asked for once for each opening.
    visit.tap(LEFT);
    visit.tap(RIGHT);
    assert!(visit.pictures.is_empty());
    visit.back();
    go_to(&mut visit, "CHAPTERS");
    visit.back();
    // One that comes after the shelf went is dropped, and so is the rest.
    visit.picture(Some("/late"));
    assert_eq!(visit.screen.shelf_pictures.len(), 2);
    assert!(visit.pictures.is_empty());
}

#[test]
fn a_picture_can_have_an_address_of_its_own_but_no_other_kind() {
    let mut film = film();
    film["versions"][0]["chapters"] = json!([
        { "start_seconds": 0, "thumbnail_url": "file:///c/a.jpg" },
        { "start_seconds": 9, "thumbnail_url": " " },
        { "start_seconds": 20, "thumbnail_url": "https://cdn.example/a.jpg" }]);
    let mut visit = Visit::plays(&film);
    go_to(&mut visit, "CHAPTERS");
    assert_eq!(visit.picture(None), "https://cdn.example/a.jpg");
    assert!(visit.pictures.is_empty());
}

#[test]
fn info_says_what_plays_and_when_it_ends() {
    let mut visit = Visit::plays(&film());
    visit.wait(100);
    visit.tap(PAD_MENU);
    let info = |visit: &Visit| match &shelf(visit).content {
        Content::Info(info) => info.clone(),
        content => panic!("no info: {content:?}"),
    };
    assert_eq!(
        info(&visit),
        Info {
            eyebrow: "MOVIE · 2026".to_owned(),
            title: "Night Drive".to_owned(),
            facts: "16:40 · 1080p · Direct play · H.264 · AAC · Stereo".to_owned(),
            ends: "Ends at 8:15 PM".to_owned(),
        }
    );
    // It goes with the film, once a second.
    visit.facts.position = 220.0;
    visit.wait(100);
    assert_eq!(info(&visit).ends, "Ends at 8:15 PM");
    visit.read_figures();
    assert_eq!(info(&visit).ends, "Ends at 8:13 PM");

    let mut plan = plan();
    plan["selected_tracks"]["subtitle"] = json!({ "index": 0 });
    visit.take_plan(&plan);
    visit.with(PlayerFace::pick_ended);
    assert!(info(&visit).facts.ends_with(" · English subtitles"));
}

#[test]
fn the_figures_turn_page_by_page() {
    let mut visit = Visit::plays(&film());
    go_to(&mut visit, "STATS");
    let page = |visit: &Visit| match &shelf(visit).content {
        Content::Stats(stats) => stats.clone(),
        content => panic!("no figures: {content:?}"),
    };
    let first = page(&visit);
    assert_eq!((first.page, first.pages, first.rows.len()), (0, 3, 6));
    assert_eq!(first.label, "‹ 1 / 3 ›");
    visit.tap(DOWN);
    assert_eq!((shelf(&visit).item, visit.said()), (Some(0), "‹ 1 / 3 ›"));
    visit.tap(LEFT);
    assert_eq!(visit.said(), "‹ 1 / 3 ›");
    for label in ["‹ 2 / 3 ›", "‹ 3 / 3 ›", "‹ 3 / 3 ›"] {
        visit.tap(RIGHT);
        assert_eq!(visit.said(), label);
    }
    // Fewer pages than before: the last one.
    visit.figures = None;
    visit.read_figures();
    assert_eq!(
        (page(&visit).page, page(&visit).label.as_str()),
        (0, "‹ 1 / 1 ›")
    );
    visit.tap(UP);
    assert!(shelf(&visit).on_tab);
    // Without a page there is nowhere to go down to.
    visit.tap(DOWN);
    assert!(shelf(&visit).on_tab);
}

#[test]
fn it_keeps_the_controls_from_hiding_and_the_bar_going() {
    let mut visit = Visit::plays(&film());
    visit.tap(PAD_MENU);
    assert!(visit.face.shows_figures());
    visit.facts.position = 300.0;
    visit.wait(60_000);
    assert!(visit.screen.shelf.is_some());
    assert_eq!(visit.screen.progress.as_ref().unwrap().elapsed, "5:00");
    // Media keys still act.
    visit.take();
    visit.tap(MEDIA_PLAY_PAUSE);
    assert_eq!(visit.facts.media(), Media::Paused);
    assert!(visit.screen.shelf.is_some());
}

#[test]
fn it_opens_only_over_a_film_with_a_plan() {
    let mut visit = Visit::plays(&film());
    visit.with(|face, now| face.begin_attempt(2, now));
    visit.tap(PAD_MENU);
    assert!(visit.screen.shelf.is_none());
    visit.take_plan(&plan());
    visit.set(Facts::HAS_ATTEMPT, false);
    visit.tap(PAD_MENU);
    assert!(visit.screen.shelf.is_none());
}

#[test]
fn a_film_of_the_debug_server_has_no_auto_play_to_choose() {
    let opened = Opened {
        is_debug_url: true,
        ..opened(&film())
    };
    let mut visit = Visit::plays_with(opened, &[]);
    go_to(&mut visit, "VIDEO");
    assert_eq!(pills(&visit), ["(*Auto-play next · On)"]);
    visit.tap(DOWN);
    assert!(shelf(&visit).on_tab);
}

#[test]
fn a_new_layer_begins_without_it() {
    let mut visit = Visit::plays(&film());
    visit.tap(PAD_MENU);
    visit.screen.is_open = false;
    visit.wait(100);
    assert!(!visit.face.shows_figures());
}
