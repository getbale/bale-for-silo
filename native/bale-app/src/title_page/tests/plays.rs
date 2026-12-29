//! What Play, Resume, Restart and the episodes' cards start.

use super::*;
use crate::host::ToastKind;

const LOAD_FAILED: &str = "Couldn't load playback details. Try again.";

fn plays(visit: &mut Visit) -> Vec<Request> {
    let mut asked = asked(visit);
    asked.retain(|request| {
        matches!(
            request,
            Request::PreparePlayer | Request::OpenPlayer(_) | Request::Toast { .. }
        )
    });
    asked
}

fn started(play: Play) -> [Request; 2] {
    [Request::PreparePlayer, Request::OpenPlayer(play)]
}

#[test]
fn resume_plays_a_movie_where_it_was_left_and_restart_from_its_start() {
    let mut visit = film();
    assert_eq!(visit.buttons()[..2], ["Resume", "Start Over"]);
    let reads = visit.requests().len();
    visit.select();
    assert_eq!(plays(&mut visit), started(play("film")));
    // Its title was here already, and the player gets that one.
    assert_eq!(visit.requests().len(), reads);
    let title = page::Page::handed_title(&visit.page, "film").unwrap();
    assert_eq!(title.playback_position_seconds, Some(600.0));

    return_to(&mut visit);
    visit.go_to(Action::Right, "Start Over");
    visit.select();
    let start = Some(0.0);
    assert_eq!(
        plays(&mut visit),
        started(Play {
            start,
            ..play("film")
        })
    );
}

#[test]
fn play_starts_a_movie_nobody_has_seen() {
    let mut silo = Silo::default();
    let mut film = silo.film();
    film["user_data"] = json!(null);
    silo.answers.insert("catalog/items/film".to_owned(), film);
    let mut visit = visit(silo, "film", "movie");
    assert_eq!(visit.on(), "Play");
    visit.select();
    assert_eq!(plays(&mut visit), started(play("film")));
}

#[test]
fn play_on_a_series_starts_the_episode_with_the_viewer() {
    let mut visit = series();
    visit.select();
    assert_eq!(plays(&mut visit), started(play("1-1")));
}

/// An episode's page is its series', on that episode.
#[test]
fn an_episodes_page_plays_that_episode() {
    let mut visit = visit(Silo::default(), "3-2", "episode");
    assert_eq!(visit.on(), "Resume S03E02");
    visit.select();
    assert_eq!(plays(&mut visit), started(play("3-2")));
}

#[test]
fn an_episodes_card_plays_it_once_its_title_is_here() {
    let mut visit = on_episodes();
    visit.is_slow = true;
    visit.go_to(Action::Right, "1  Part 2-1");
    visit.waiting.clear();
    visit.go_to(Action::Right, "2  Part 2-2");
    visit.waiting.clear();
    visit.select();
    assert_eq!(plays(&mut visit), [Request::PreparePlayer]);
    assert_eq!(waits(&visit), ["a title to play"]);
    visit.answer();
    assert_eq!(plays(&mut visit), [Request::OpenPlayer(play("2-2"))]);
}

/// The last episode of a file with several, which its own title doesn't say.
#[test]
fn a_file_with_several_episodes_says_where_it_ends() {
    let path = "catalog/series/show/seasons/1/episodes";
    let double = json!({ "items": [{ "content_id": "1-1", "title": "Part 1-1", "episode_number": 1, "episode_number_end": 2,
        "spanned_episodes": [{ "content_id": "1-2", "episode_number": 2 }] }] });
    let mut visit = visit(Silo::with(path, double), "show", "series");
    let label = play_label(&visit);
    visit.select();
    let play = || Play {
        episode_number_end: Some(2),
        ..play("1-1")
    };
    assert_eq!(plays(&mut visit), started(play()));
    return_to(&mut visit);
    assert_eq!(visit.on(), label);
    visit.go_to(Action::Down, "1–2  Part 1-1");
    visit.select();
    assert_eq!(plays(&mut visit), started(play()));
}

#[test]
fn a_press_while_something_opens_does_nothing() {
    let mut visit = film();
    visit.select();
    assert_eq!(plays(&mut visit).len(), 2);
    visit.select();
    visit.go_to(Action::Down, "Ann Lee");
    visit.go_to(Action::Down, "Making Of");
    visit.select();
    // A person whose page needs no read opens no more than the rest.
    visit.go_to(Action::Up, "Ann Lee");
    asked(&mut visit);
    visit.select();
    assert_eq!(asked(&mut visit), []);
    // The next visit can start again.
    return_to(&mut visit);
    visit.select();
    let person_id = "7".to_owned();
    assert_eq!(visit.asked.last(), Some(&Request::Person { person_id }));
}

#[test]
fn a_start_that_failed_says_so_on_the_details_line_until_the_next_one() {
    let mut visit = on_episodes();
    visit.memory.titles.forget_all();
    visit.is_slow = true;
    visit.go_to(Action::Right, "2  Part 1-2");
    visit.waiting.clear();
    visit.select();
    visit.library().refuse("catalog/items/1-2");
    answer(&mut visit, "a title to play");
    assert_eq!(visit.screen.content.hero.alert, LOAD_FAILED);
    assert_eq!(plays(&mut visit), [Request::PreparePlayer]);

    visit.library().refused.clear();
    visit.select();
    assert_eq!(visit.screen.content.hero.alert, "");
    answer(&mut visit, "a title to play");
    assert_eq!(
        plays(&mut visit),
        [Request::PreparePlayer, Request::OpenPlayer(play("1-2"))]
    );
}

#[test]
fn a_player_that_did_not_open_says_so_too_and_the_page_goes_on() {
    let mut visit = film();
    visit.select();
    visit.told(Told::PlayFailed);
    assert_eq!(visit.screen.content.hero.alert, LOAD_FAILED);
    asked(&mut visit);
    visit.select();
    assert_eq!(plays(&mut visit), started(play("film")));
}

/// What opens the player answers a page that was left.
#[test]
fn a_page_that_was_left_opens_nothing() {
    let mut visit = on_episodes();
    visit.is_slow = true;
    visit.go_to(Action::Right, "1  Part 2-1");
    visit.waiting.clear();
    visit.select();
    let read = visit.waiting.pop().unwrap();
    visit.leave();
    asked(&mut visit);
    visit.waiting.push(read);
    visit.answer();
    assert_eq!(asked(&mut visit), []);
}

/// Bale's player never takes a series or a season.
#[test]
fn a_title_that_only_plays_its_episodes_is_never_given_to_the_player() {
    let mut visit = on_episodes();
    visit.is_slow = true;
    visit.go_to(Action::Right, "1  Part 2-1");
    visit.waiting.clear();
    let season = json!({ "content_id": "2-1", "type": "season", "series_id": "show" });
    let path = "catalog/items/2-1".to_owned();
    visit.library().answers.insert(path, season);
    visit.select();
    answer(&mut visit, "a title to play");
    assert_eq!(plays(&mut visit), [Request::PreparePlayer]);
    assert_eq!(visit.screen.content.hero.alert, LOAD_FAILED);
}

// ---- Trailers

fn extra() -> Play {
    Play {
        tracks: Launch {
            file_id: Some("5".to_owned()),
            subtitle_index: Some(-1),
            ..auto()
        },
        // Neither its saved position nor the way back to a scene counts.
        start: Some(0.0),
        ..play("extra-1")
    }
}

#[test]
fn an_extra_of_the_server_plays_from_its_start_on_its_own_file() {
    let mut visit = film();
    visit.is_slow = true;
    visit.go_to(Action::Down, "Ann Lee");
    visit.go_to(Action::Down, "Making Of");
    visit.select();
    assert_eq!(plays(&mut visit), [Request::PreparePlayer]);
    answer(&mut visit, "a trailer");
    assert_eq!(plays(&mut visit), [Request::OpenPlayer(extra())]);
}

#[test]
fn an_extra_that_cannot_be_read_says_so_on_the_details_line_until_the_next_press() {
    let alert = |visit: &Visit| visit.screen.content.hero.alert.clone();
    let mut visit = film();
    visit.library().refuse("catalog/items/extra-1");
    visit.go_to(Action::Down, "Ann Lee");
    visit.go_to(Action::Down, "Making Of");
    visit.select();
    assert_eq!(plays(&mut visit), [Request::PreparePlayer]);
    assert_eq!(alert(&visit), LOAD_FAILED);
    // Whatever is pressed next removes it, also what opens a page.
    visit.go_to(Action::Up, "Ann Lee");
    visit.select();
    assert_eq!(alert(&visit), "");
    // One that the server plays nowhere starts nothing.
    visit.go_to(Action::Down, "Making Of");
    visit.go_to(Action::Right, "Broken");
    visit.select();
    assert_eq!(plays(&mut visit), []);
    assert_eq!(alert(&visit), LOAD_FAILED);
    visit.go_to(Action::Right, "First Look");
    visit.select();
    assert_eq!(alert(&visit), "");
    visit.told(Told::Link { opened: true });
    // Nor does one that is a series.
    let series = json!({ "content_id": "extra-1", "type": "series" });
    visit.library().refused.clear();
    let path = "catalog/items/extra-1".to_owned();
    visit.library().answers.insert(path, series);
    visit.go_to(Action::Left, "Making Of");
    visit.select();
    assert_eq!(plays(&mut visit), [Request::PreparePlayer]);
    assert_eq!(alert(&visit), LOAD_FAILED);
}

#[test]
fn a_youtube_trailer_goes_to_the_app_that_opens_it() {
    let link = || Request::Link {
        url: "https://www.youtube.com/watch?v=abc".to_owned(),
    };
    let mut visit = film();
    // The button takes the first video.
    visit.go_to(Action::Right, "Trailer");
    asked(&mut visit);
    visit.select();
    assert_eq!(asked(&mut visit), [link()]);
    // Until the host answers, another press does nothing.
    visit.select();
    assert_eq!(asked(&mut visit), []);
    visit.told(Told::Link { opened: true });
    assert_eq!(asked(&mut visit), []);

    visit.go_to(Action::Down, "Ann Lee");
    visit.go_to(Action::Down, "Making Of");
    visit.go_to(Action::Right, "First Look");
    visit.select();
    assert_eq!(visit.asked.last(), Some(&link()));
    visit.told(Told::Link { opened: false });
    let text = "No app is available to open this trailer".to_owned();
    let kind = ToastKind::Info;
    assert_eq!(visit.asked.last(), Some(&Request::Toast { text, kind }));
}

// ---- The decoder

#[test]
fn an_av1_file_warms_the_decoder_once_a_visit() {
    let mut silo = Silo::default();
    let mut film = silo.film();
    film["versions"][0]["codec_video"] = json!("AV1");
    silo.answers.insert("catalog/items/film".to_owned(), film);
    let mut visit = before(silo, start("film", "movie"));
    visit.enter_as(attach());
    let warms = |visit: &mut Visit| {
        let mut asked = asked(visit);
        asked.retain(|request| matches!(request, Request::WarmDecoder { .. }));
        asked
    };
    let warm = || Request::WarmDecoder {
        content_id: "film".to_owned(),
        file: Some("f".to_owned()),
    };
    assert_eq!(warms(&mut visit), [warm()]);
    assert!(page::Page::handed_title(&visit.page, "film").is_some());
    assert!(page::Page::handed_title(&visit.page, "other").is_none());
    return_to(&mut visit);
    assert_eq!(warms(&mut visit), [warm()]);
    // Another file of it isn't an AV1 one.
    assert_eq!(warms(&mut super::film()), []);
}
