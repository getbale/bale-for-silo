//! What the cards of every row open, and what their menu gets.

use bale_core::title_calls::TitleArguments;

use super::*;
use crate::card_menu::flags as menu;
use crate::grid_page::source::Source;

const CAPABILITIES: &str = "catalog/search/capabilities";

/// The movie in a collection of the server's, whose titles its row shows, or in two of them.
fn collected(items: usize) -> Visit {
    let mut silo = Silo::with(CAPABILITIES, json!({ "item_collections": true }));
    let libraries = json!({ "items": [{ "id": "3", "type": "movies" }] });
    let collection = |id: usize| {
        json!({ "id": format!("c{id}"), "source": "library", "title": format!("Set {id}"),
            "item_count": 3, "library_id": "3" })
    };
    let preview = json!([{ "content_id": "second", "type": "movie", "title": "Second" }]);
    let collections: Vec<_> = (1..=items).map(collection).collect();
    let row = json!({ "items": collections, "preview_items": preview });
    for (path, answer) in [
        ("user/libraries", libraries),
        ("catalog/items/film/collections", row),
    ] {
        silo.answers.insert(path.to_owned(), answer);
    }
    visit(silo, "film", "movie")
}

fn source(id: &str, title: &str) -> Request {
    Request::Grid {
        source: Source::Collection {
            id: id.to_owned(),
            title: title.to_owned(),
            user_collection: false,
            library_id: Some("3".to_owned()),
            media_scope: None,
            library_type: Some("movies".to_owned()),
        },
    }
}

/// Selects the card with this name, some rows below the buttons.
fn open(visit: &mut Visit, name: &str) -> Vec<Request> {
    let rows = &visit.screen.content.sections;
    let mut cards = rows.iter().enumerate().flat_map(|(row, section)| {
        let cards = section.cards.iter().enumerate();
        cards.map(move |(column, card)| (row, column, card))
    });
    let (row, column, card) = cards
        .find(|(_, _, card)| card.name == name)
        .unwrap_or_else(|| panic!("no card {name}"));
    let about = About::Card {
        row: rows[row].kind.clone(),
        item: Some(card.id.clone()),
        column,
        slot: 0,
    };
    let subject = Subject {
        first: row as i32,
        second: column as i32,
        about,
        name: name.to_owned(),
        in_row: rows[row].in_row(column),
    };
    visit.drawn(detail_content::Event::Focus(subject.clone()));
    asked(visit);
    visit.drawn(detail_content::Event::Card(subject));
    asked(visit)
}

#[test]
fn a_person_opens_theirs_by_id_or_by_name() {
    let mut visit = film();
    let person = |id: &str| Request::Person {
        person_id: id.to_owned(),
    };
    assert_eq!(open(&mut visit, "Ann Lee"), [person("7")]);

    let people = json!({ "items": [{ "id": "8", "name": "Old Credit" }] });
    visit
        .library()
        .answers
        .insert("catalog/people".to_owned(), people);
    visit.is_slow = true;
    assert_eq!(open(&mut visit, "Old Credit"), []);
    assert_eq!(waits(&visit), ["a person by name"]);
    // Nothing else opens meanwhile.
    assert_eq!(open(&mut visit, "Ann Lee"), []);
    answer(&mut visit, "a person by name");
    assert_eq!(asked(&mut visit), [person("8")]);
}

#[test]
fn a_name_nobody_has_says_that_it_could_not_open_and_focus_stays() {
    let couldnt_open = || Request::Toast {
        text: "This couldn't open".to_owned(),
        kind: crate::host::ToastKind::Info,
    };
    let mut visit = film();
    visit
        .library()
        .answers
        .insert("catalog/people".to_owned(), json!({ "items": [] }));
    assert_eq!(open(&mut visit, "Old Credit"), [couldnt_open()]);
    visit.library().refuse("catalog/people");
    visit.go_to(Action::Down, "Ann Lee");
    visit.go_to(Action::Right, "Old Credit");
    asked(&mut visit);
    visit.select();
    assert_eq!(asked(&mut visit), [couldnt_open()]);
    assert_eq!(visit.on(), "Old Credit");
    let person_id = "7".to_owned();
    let opened = open(&mut visit, "Ann Lee");
    assert_eq!(opened, [Request::Person { person_id }]);
}

/// PM-Movie-4: only the similar ones make a chain, which the host knows.
#[test]
fn another_title_opens_on_top_unless_it_is_a_similar_one() {
    let mut visit = collected(1);
    let kind = || Some("movie".to_owned());
    let similar = Request::SimilarTitle {
        content_id: "other".to_owned(),
        kind: kind(),
    };
    assert_eq!(open(&mut visit, "Other"), [similar]);
    let collected = Request::Title {
        content_id: "second".to_owned(),
        kind: kind(),
        library: None,
    };
    assert_eq!(open(&mut visit, "Second"), [collected]);
}

#[test]
fn the_title_of_the_page_itself_opens_nothing() {
    let path = "catalog/items/film/collections";
    let mut visit = collected(1);
    let mut row = visit.library().answers[path].clone();
    row["preview_items"] = json!([{ "content_id": "film", "type": "movie", "title": "Harbor" }]);
    visit.library().answers.insert(path.to_owned(), row);
    return_to(&mut visit);
    assert_eq!(open(&mut visit, "Harbor"), []);
}

#[test]
fn a_collection_opens_its_grid() {
    let mut one = collected(1);
    let rows = one.screen.content.sections.iter();
    let row = rows
        .into_iter()
        .find(|row| row.kind.as_deref() == Some("collections"))
        .unwrap();
    let explore = row.cards.iter().find(|card| card.explore).unwrap();
    let name = explore.name.clone();
    assert_eq!(open(&mut one, &name), [source("c1", "Set 1")]);
    let mut two = collected(2);
    assert_eq!(open(&mut two, "Set 2"), [source("c2", "Set 2")]);
}

/// PM-Grid-4, for the rows of other titles. The page itself reads the title of an episode with focus.
#[test]
fn the_title_of_a_card_that_focus_rests_on_is_read_ahead() {
    let mut visit = collected(2);
    let expected = TitleArguments::for_page("other".to_owned(), None);
    open(&mut visit, "Other");
    assert_eq!(visit.rested(), Some(expected));
    for name in ["Ann Lee", "Set 1"] {
        open(&mut visit, name);
        assert_eq!(visit.rested(), None, "{name}");
    }
    let mut visit = on_episodes();
    visit.go_to(Action::Right, "2  Part 1-2");
    assert_eq!(visit.rested(), None);
}

#[test]
fn a_card_that_focus_has_left_is_not_read_ahead() {
    let mut visit = collected(1);
    open(&mut visit, "Other");
    let (timer, ticket) = *visit.waits.last().unwrap();
    open(&mut visit, "Second");
    visit.step(Event::TimeUp { timer, ticket });
    assert_eq!(visit.read_ahead, []);
}

#[test]
fn the_menu_of_a_card_gets_the_title_or_the_episode() {
    let mut visit = on_episodes();
    visit.library().watch("1-2");
    visit.leave();
    drop(visit.memory.titles.begin_flag());
    visit.enter_as(attach());
    for (name, id, played) in [("1  Part 1-1", "1-1", false), ("2  Part 1-2", "1-2", true)] {
        if visit.on() != name {
            visit.go_to(Action::Right, name);
        }
        let subject = visit.page.menu_subject().unwrap();
        assert_eq!(subject, menu::Subject::episode(id, played));
    }
    let mut visit = film();
    open(&mut visit, "Other");
    let subject = visit.page.menu_subject().unwrap();
    assert_eq!(subject.kind, menu::Kind::Title);
    assert_eq!(subject.flags.content_id, "other");
    // A person and a button have none.
    open(&mut visit, "Ann Lee");
    assert_eq!(visit.offered(), None);
}

#[test]
fn pictures_go_by_their_keys() {
    let mut silo = Silo::default();
    let mut film = silo.film();
    film["backdrop_url"] = json!("/wide.jpg?exp=9");
    silo.answers.insert("catalog/items/film".to_owned(), film);
    let mut visit = visit(silo, "film", "movie");
    let key = visit.screen.content.hero.backdrop.clone().unwrap();
    assert!(!key.contains("exp"));
    let event = detail_content::Event::WantPictures(vec![key, "unknown".to_owned()]);
    let steps = page::Page::step(&mut visit.page, Event::Drawn { event, place: 0 });
    let [Step::Pictures(pictures)] = &steps[..] else {
        panic!("{}", steps.len());
    };
    let address = pictures[0].1.as_ref().unwrap();
    assert_eq!(
        address.url(),
        format!("{}/wide.jpg?exp=9", visit.server.base)
    );
    assert_eq!(pictures[1], ("unknown".to_owned(), None));
}
