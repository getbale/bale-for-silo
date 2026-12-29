//! What opens over the page, and its pictures.

use super::*;

fn library_title(id: &str) -> Request {
    Request::Title {
        content_id: id.to_owned(),
        kind: None,
        library: None,
    }
}

#[test]
fn a_title_of_the_library_opens_from_the_first_button() {
    let mut library = stands(json!({ "state": "available" }));
    let title = library.title.as_mut().unwrap();
    title["availability"] = json!("available");
    title["library_content_id"] = json!("m7");
    let mut visit = visit(library);
    assert_eq!(visit.on(), "Open in Library");
    asked(&mut visit);
    visit.select();
    assert_eq!(asked(&mut visit), [library_title("m7")]);
    assert_eq!(changes(&visit), [""; 0]);
}

#[test]
fn a_card_opens_its_title_and_focus_comes_back_to_it() {
    let another = Request::RequestTitle {
        media_type: "series".to_owned(),
        tmdb_id: 10,
    };
    for (name, opens) in [
        ("Lantern, In your library", library_title("m8")),
        ("Mill", another),
    ] {
        let mut visit = visit(library());
        visit.go_to(Action::Down, "Lantern, In your library");
        visit.go_to(Action::Right, name);
        asked(&mut visit);
        visit.select();
        assert_eq!(asked(&mut visit), [opens]);
        visit.come_back();
        assert_eq!(visit.on(), name);
    }
}

#[test]
fn a_card_of_an_older_drawing_opens_nothing() {
    let mut visit = visit(library());
    asked(&mut visit);
    let about = About::Card {
        row: None,
        item: Some("tmdb:movie:99".to_owned()),
        column: 0,
        slot: 0,
    };
    let (first, second, name) = (0, 0, String::new());
    visit.drawn(detail_content::Event::Card(Subject {
        first,
        second,
        about,
        name,
        in_row: None,
    }));
    assert_eq!(asked(&mut visit), []);
}

#[test]
fn the_synopsis_opens_the_reader() {
    let mut visit = visit(library());
    visit.go_to(Action::Up, "A harbor.");
    asked(&mut visit);
    visit.select();
    let asked = asked(&mut visit);
    let [
        Request::Reader {
            title,
            facts,
            tagline: None,
            text,
        },
    ] = &asked[..]
    else {
        panic!("{asked:?}");
    };
    assert_eq!((title.as_str(), text.as_str()), ("Harbor", "A harbor."));
    assert_eq!(facts.as_deref(), Some("2024 · 1h 58m · Drama · TMDB 7.0"));
}

#[test]
fn a_title_without_a_text_has_no_reader() {
    let mut library = library();
    library.title.as_mut().unwrap()["overview"] = json!(" ");
    let mut visit = visit(library);
    asked(&mut visit);
    visit.drawn(detail_content::Event::Synopsis);
    assert_eq!(asked(&mut visit), []);
}

#[test]
fn the_pictures_come_from_the_title() {
    let mut visit = visit(library());
    let wanted = |visit: &mut Visit| {
        let mut keys = vec!["image.tmdb.org/t/p/w500/l.jpg".to_owned()];
        keys.push("another".to_owned());
        let event = detail_content::Event::WantPictures(keys);
        let steps = visit.page.step(Event::Drawn { event, place: 0 });
        let [Step::Pictures(pictures)] = &steps[..] else {
            panic!("the pictures");
        };
        let urls = pictures.iter().map(|(key, address)| {
            let url = address.as_ref().map(|address| address.url().to_owned());
            (key.clone(), url)
        });
        urls.collect::<Vec<_>>()
    };
    let known = wanted(&mut visit);
    let url = "https://image.tmdb.org/t/p/w500/l.jpg";
    assert_eq!(known[0].1.as_deref(), Some(url));
    // One the title doesn't have is answered at once, so the drawn page stops waiting for it.
    assert_eq!(known[1], ("another".to_owned(), None));
    visit.is_slow = true;
    visit.come_back();
    assert_eq!(wanted(&mut visit)[0].1, None);
}
