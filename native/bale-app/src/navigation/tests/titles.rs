//! Titles: a series by its episode, and the chain of similar ones.

use super::*;

fn similar(app: &mut App, id: &str) {
    app.ask(Request::SimilarTitle {
        content_id: id.to_owned(),
        kind: Some("movie".to_owned()),
    });
    app.rest();
}

fn opened(app: &App) -> &Title {
    match app.on_screen() {
        Target::Title(title) => title,
        page => panic!("no title: {page:?}"),
    }
}

#[test]
fn a_title_opens_in_the_library_of_its_card() {
    let mut app = App::at_home();
    app.ask(Request::Title {
        content_id: "film".to_owned(),
        kind: Some("movie".to_owned()),
        library: Some("films".to_owned()),
    });
    let title = Title {
        id: "film".to_owned(),
        kind: Some("movie".to_owned()),
        library: Some("films".to_owned()),
        ..Title::default()
    };
    assert_eq!(opened(&app), &title);
    assert_eq!(app.shown(), (false, false));
}

#[test]
fn an_episode_opens_its_series_on_its_season() {
    let mut app = App::at_home();
    app.ask(Request::Episode {
        series_id: "series".to_owned(),
        season: 2,
        episode_id: Some("episode".to_owned()),
        library: None,
    });
    let title = Title {
        id: "series".to_owned(),
        kind: Some("series".to_owned()),
        season: Some(2),
        episode: Some("episode".to_owned()),
        ..Title::default()
    };
    assert_eq!(opened(&app), &title);
}

#[test]
fn a_chain_of_similar_titles_adds_one_page() {
    let mut app = App::at_home();
    app.open_title("one");
    similar(&mut app, "two");
    assert_eq!(app.depth(), 3);
    assert!(opened(&app).is_similar && opened(&app).library.is_none());
    similar(&mut app, "three");
    similar(&mut app, "four");
    assert_eq!(app.depth(), 3);
    assert_eq!(app.ended, [4, 5], "nothing leads back to those in between");
    assert!(app.back());
    assert_eq!(app.on_screen(), &title("one"));
}

#[test]
fn the_title_that_a_chain_started_with_is_the_page_below() {
    let mut app = App::at_home();
    app.open_title("episode");
    // Its page shows the series.
    app.ask(Request::Shows {
        content_id: "series".to_owned(),
    });
    similar(&mut app, "two");
    app.ask(Request::SimilarTitle {
        content_id: "series".to_owned(),
        kind: None,
    });
    assert_eq!(app.on_screen(), &title("episode"));
    assert_eq!(app.shown(), (true, false));
    assert_eq!(app.depth(), 2);
}

#[test]
fn a_similar_title_opens_on_top_of_a_page_that_isnt_one() {
    let mut app = App::at_home();
    app.open_title("one");
    similar(&mut app, "two");
    app.ask(Request::Person {
        person_id: "7".to_owned(),
    });
    app.rest();
    app.open_title("three");
    similar(&mut app, "two");
    assert_eq!(app.depth(), 6);
}

#[test]
fn a_page_that_is_left_opens_nothing() {
    let mut app = App::at_home();
    app.open_title("film");
    let page = app.page();
    assert!(app.back());
    app.rest();
    let request = Request::Person {
        person_id: "7".to_owned(),
    };
    app.asks(page, request);
    assert!(app.steps.is_empty());
}

#[test]
fn a_page_of_another_viewer_opens_nothing_and_shows_nothing() {
    let mut app = App::at_home();
    app.open_title("film");
    app.session.act_as(Some("robin".to_owned()));
    let viewer = app.session.viewer();
    assert!(!app.way.visit(app.page(), viewer.as_ref()).is_current);
    app.ask(Request::Person {
        person_id: "7".to_owned(),
    });
    assert!(app.steps.is_empty());
    // It is left like any other.
    app.ask(Request::GoBack);
    assert_eq!(app.on_screen(), &Target::Shell);
}
