//! What the host tells the page besides the menus: another display or look, and what the debug server asks.

use super::*;

fn display(height: i64) -> Option<bale_core::formatting::DisplayMatch> {
    let display = json!({ "display_max_height": height, "video_decode": [] });
    Some(serde_json::from_value(display).unwrap())
}

/// In the app's first seconds the display isn't known yet, and it may be another one after a visit elsewhere.
#[test]
fn a_display_that_is_known_late_is_what_auto_goes_by() {
    let mut visit = film();
    let details = |visit: &Visit| visit.screen.content.hero.details.clone();
    let all = details(&visit);
    assert!(all.ends_with("4K"), "{all}");
    let drawings = (visit.screen.drawings, visit.screen.tops);
    let display = display(1080);
    visit.told(Told::Display { display });
    // Its file for this display has no tracks.
    assert_eq!(details(&visit), "Subtitles off · HD");
    assert_eq!(
        (visit.screen.drawings, visit.screen.tops),
        (drawings.0, drawings.1 + 1)
    );
    visit.go_to(Action::Right, "More");
    visit.select();
    let rows = visit.menu().unwrap().rows;
    let version = rows.iter().find(|row| row.title == "Version").unwrap();
    assert_eq!(version.value.as_deref(), Some("Auto · 1080P"));
    visit.told(Told::Display { display: None });
    assert_eq!(details(&visit), all);
}

#[test]
fn a_display_that_is_known_before_the_page_opens_counts_from_its_first_drawing() {
    let mut visit = before(Silo::default(), start("film", "movie"));
    let mut attach = attach();
    attach.playback.as_mut().unwrap().display = display(1080);
    visit.is_slow = true;
    visit.enter_as(attach);
    visit.answer();
    assert_eq!(visit.screen.content.hero.details, "HD");
}

#[test]
fn a_direction_drops_the_focus_a_return_still_wants_to_give() {
    let mut visit = film();
    visit.select();
    visit.leave();
    // Nothing is told to a page that isn't on screen.
    visit.direction_pressed();
    visit.enter_as(attach());
    visit.key(Action::Down);
    assert_eq!(visit.on(), "Ann Lee");
    answer_all(&mut visit);
    assert_eq!(visit.on(), "Ann Lee");
}

// ---- For the debug server

#[test]
fn the_description_says_when_everything_the_debug_server_waits_for_is_here() {
    let mut visit = before(Silo::default(), start("show", "series"));
    visit.is_slow = true;
    visit.enter_as(attach());
    let state = |visit: &Visit| {
        let described = visit.page.describe();
        let state = described.split("state=").nth(1).unwrap();
        state.split(' ').next().unwrap().to_owned()
    };
    for call in ["a title", "the settings of the tracks", "a title's seasons"] {
        assert_eq!(state(&visit), "loading", "before {call}");
        answer(&mut visit, call);
    }
    answer_all(&mut visit);
    assert_eq!(
        visit.page.describe(),
        "Detail: state=loaded content=show episode=1-1 library=none play=1-1 file=auto cast=false picks=0 opening=false"
    );
}

#[test]
fn a_file_is_picked_with_the_title_it_was_found_in() {
    let mut visit = film();
    // The debug server has just read the title: the page need not.
    let requests = visit.requests().len();
    let file = "g".to_owned();
    visit.is_slow = true;
    visit.told(Told::PickFile { file });
    assert_eq!((waits(&visit).len(), visit.requests().len()), (0, requests));
    assert!(visit.page.describe().contains(" file=g "));
    assert_eq!(visit.screen.content.hero.details, "Subtitles off · HD");
    visit.told(Told::Play { start: Some(12.5) });
    let Some(Request::OpenPlayer(started)) = visit.asked.last() else {
        panic!("{:?}", visit.asked);
    };
    let file = started.tracks.file_id.as_deref();
    assert_eq!(
        (file, started.start, started.is_exact),
        (Some("g"), Some(12.5), true)
    );
}

#[test]
fn a_play_of_the_debug_server_without_a_start_resumes() {
    let mut visit = film();
    visit.told(Told::Play { start: None });
    assert!(visit.page.describe().ends_with(" opening=true"));
    assert_eq!(visit.asked.last(), Some(&Request::OpenPlayer(play("film"))));
}

/// A pick of the viewer's while the debug server looks a file up makes that a matter of the past.
#[test]
fn picks_of_tracks_are_counted() {
    let mut visit = film();
    visit.go_to(Action::Right, "More");
    for (selector, row, picks) in [("Audio", "Japanese", 1), ("Version", "Auto", 1)] {
        visit.select();
        visit.choose(selector);
        visit.choose(row);
        let described = visit.page.describe();
        assert!(
            described.contains(&format!(" picks={picks} ")),
            "{described}"
        );
    }
}
