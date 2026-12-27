//! What Select opens.

use super::*;
use crate::grid_page::source::Source;

/// Select on a card.
fn activate(visit: &mut Visit, row: usize, column: usize) -> Vec<Request> {
    visit.asked.clear();
    let id = visit.screen.rows[row].cards[column].id.clone();
    visit.drawn(landing_content::Event::Activate { row, column, id });
    visit.new_requests()
}

#[test]
fn a_title_opens_its_page_in_its_library() {
    for (feed, library_id) in every_feed().into_iter().zip([None, Some("7"), None]) {
        let mut visit = visit(feed, library());
        let page = Request::Title {
            content_id: "b".into(),
            kind: Some("movie".into()),
            library: library_id.map(str::to_owned),
        };
        assert_eq!(activate(&mut visit, 1, 1), [page]);
    }
}

#[test]
fn explore_all_opens_the_rows_page() {
    let mut library = library();
    let rows = library.rows.as_mut().unwrap();
    // The scope takes nothing away here.
    rows.truncate(2);
    let mut visit = visit(recommended(Some("movie")), library);
    let last = visit.rows().last().unwrap().1.len() - 1;
    let row = visit.rows().len() - 1;
    let source = Source::Section {
        section_id: "new".into(),
        title: "Row new".into(),
        library_id: Some("7".into()),
        media_scope: Some("movie".into()),
        opens_in: Some("7".into()),
    };
    assert_eq!(activate(&mut visit, row, last), [Request::Grid { source }]);
}

#[test]
fn a_collection_opens_its_titles_in_the_pages_library() {
    let mut library = library();
    let mut collections = row("collection_posters", Vec::new());
    collections["collections"] = json!([
        { "id": "c", "title": "A Collection", "source": "library", "library_id": "9" },
    ]);
    library.rows = Some(vec![collections]);
    let mut visit = visit(recommended(Some("movie")), library);
    let source = Source::Collection {
        id: "c".into(),
        title: "A Collection".into(),
        user_collection: false,
        library_id: Some("7".into()),
        media_scope: Some("movie".into()),
        library_type: None,
    };
    assert_eq!(activate(&mut visit, 0, 0), [Request::Grid { source }]);
    // It has no menu, and its id names no title.
    assert_eq!(visit.page.card_menu(), None);
    visit.show_hero();
    assert!(visit.screen.heroes.is_empty() && visit.read_ahead.is_empty());
}

#[test]
fn a_press_on_a_card_that_was_replaced_opens_nothing() {
    let mut visit = visit(recommended(None), library());
    visit.asked.clear();
    for (row, column) in [(1, 0), (1, 3), (1, 9), (9, 0)] {
        let id = "gone".to_owned();
        visit.drawn(landing_content::Event::Activate { row, column, id });
    }
    assert_eq!(visit.new_requests(), []);
}
