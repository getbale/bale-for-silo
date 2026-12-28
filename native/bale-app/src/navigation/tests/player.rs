//! The player, and what it leaves for the page of its title.

use bale_core::title_choice::Launch;

use super::*;
use crate::host::Play;

pub(super) fn auto() -> Launch {
    Launch {
        file_id: None,
        edition_id: None,
        audio_index: None,
        subtitle_index: Some(1),
        starts_over: false,
    }
}

fn play() -> Request {
    Request::OpenPlayer(Play {
        content_id: "film".to_owned(),
        library: None,
        tracks: auto(),
        start: None,
        is_exact: false,
        episode_number_end: None,
    })
}

fn series(id: &str) -> Option<PlayedSeries> {
    Some(PlayedSeries {
        series_id: id.to_owned(),
        episode_id: "episode".to_owned(),
        season: Some(1),
        finished: None,
    })
}

fn tracks(audio: bool, subtitle: bool) -> PlayerTrackChoiceReturn {
    PlayerTrackChoiceReturn {
        owner_id: "series".to_owned(),
        audio,
        subtitle,
    }
}

/// In the player, over a title's page.
fn playing() -> App {
    let mut app = App::at_home();
    app.open_title("film");
    app.ask(play());
    app.rest();
    app
}

#[test]
fn it_opens_over_the_page_and_goes_back_to_it() {
    let mut app = App::at_home();
    app.open_title("film");
    app.ask(play());
    assert_eq!(app.called(), ["make_player"]);
    assert_eq!(app.way.screen(), Some(Screen::Player));
    assert_eq!(app.shown(), (false, false));
    app.rest();
    app.tell(Event::PlayerLeft);
    assert_eq!(app.on_screen(), &title("film"));
    assert_eq!(app.shown(), (true, false));
    // It says so once: a second way back finds it gone.
    app.rest();
    app.tell(Event::PlayerLeft);
    assert!(app.steps.is_empty());
}

#[test]
fn a_title_that_cant_be_played_is_said_on_the_page() {
    let mut app = App::at_home();
    app.open_title("film");
    app.session.failing.push("make_player");
    app.ask(play());
    let page = app.page();
    assert_eq!(app.told(), [(page, &Told::PlayFailed)]);
}

#[test]
fn the_next_episode_takes_its_place() {
    let mut app = playing();
    app.tell(Event::NextEpisode);
    assert_eq!(app.shown(), (false, false));
    assert!(app.way.is_fading());
    assert_eq!(app.depth(), 3);
    app.tell(Event::PlayerLeft);
    assert_eq!(app.on_screen(), &title("film"));
    // Not once the player is gone.
    app.rest();
    app.tell(Event::NextEpisode);
    assert!(app.steps.is_empty());
}

#[test]
fn a_card_plays_without_its_page() {
    let mut app = App::at_home();
    let Some(Screen::Shell {
        under: Some(home), ..
    }) = app.way.screen()
    else {
        panic!("Home is under the bar");
    };
    app.ask(Request::Play {
        content_id: "film".to_owned(),
        library: None,
    });
    assert_eq!(app.called(), ["load_play"]);
    app.tell(Event::PlayReady { page: home });
    assert_eq!(app.way.screen(), Some(Screen::Player));
    app.rest();
    app.tell(Event::PlayerLeft);
    assert_eq!(app.on_screen(), &Target::Shell);
}

#[test]
fn a_card_never_plays_over_what_the_viewer_opened_meanwhile() {
    let ways: [fn(&mut App); 3] = [
        |app| app.open_title("other"),
        |app| app.show_root(Root::Search),
        |app| app.session.act_as(Some("robin".to_owned())),
    ];
    for way in ways {
        let mut app = App::at_home();
        let Some(Screen::Shell { under, .. }) = app.way.screen() else {
            panic!("no shell");
        };
        way(&mut app);
        app.steps.clear();
        app.tell(Event::PlayReady {
            page: under.unwrap(),
        });
        assert!(app.steps.is_empty());
    }
}

#[test]
fn the_page_of_a_series_goes_on_with_what_was_played() {
    let mut app = playing();
    let page = 3;
    app.tell(Event::Played {
        series: series("series"),
    });
    app.tell(Event::TracksSaved {
        tracks: tracks(true, false),
    });
    app.tell(Event::TracksSaved {
        tracks: tracks(true, true),
    });
    app.tell(Event::PlayerLeft);
    let visit = app.way.visit(page, None);
    assert_eq!(visit.played, series("series"));
    assert_eq!(visit.saved_tracks, Some(tracks(true, true)));
    // Once.
    app.tell(Event::Opened { page });
    let visit = app.way.visit(page, None);
    assert_eq!((visit.played, visit.saved_tracks), (None, None));
}

#[test]
fn whichever_title_comes_next_takes_what_the_player_left() {
    // A card played it, and Home has no use for it.
    let mut app = App::at_home();
    app.tell(Event::DebugPlayer);
    app.tell(Event::Played {
        series: series("series"),
    });
    app.tell(Event::PlayerLeft);
    app.rest();
    app.open_title("other");
    let page = app.page();
    assert_eq!(app.way.visit(page, None).played, series("series"));
    app.tell(Event::Opened { page });
    assert!(app.back());
    app.rest();
    app.open_title("series");
    assert_eq!(app.way.visit(app.page(), None).played, None);
}

#[test]
fn a_page_that_couldnt_be_drawn_keeps_the_choices_of_tracks_alone() {
    let mut app = playing();
    app.tell(Event::Played {
        series: series("series"),
    });
    app.tell(Event::TracksSaved {
        tracks: tracks(true, false),
    });
    app.tell(Event::PlayerLeft);
    app.rest();
    // It never says that it opened. The viewer goes on to a person, and comes back.
    app.ask(Request::Person {
        person_id: "7".to_owned(),
    });
    app.rest();
    assert!(app.back());
    let visit = app.way.visit(3, None);
    assert_eq!(visit.played, None);
    assert_eq!(visit.saved_tracks, Some(tracks(true, false)));
}
