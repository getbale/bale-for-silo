//! Where focus is, before and after the page was away.

use ui::access::InRow;

use super::*;
use crate::host::place_in_rows;

/// The columns the rows come back on, with their slots.
fn columns(visit: &Visit) -> Vec<(usize, usize)> {
    let rows = visit.screen.rows.iter();
    rows.map(|row| (row.column, row.slot)).collect()
}

#[test]
fn a_return_is_on_the_same_card_and_every_row_where_it_was() {
    for feed in every_feed() {
        let mut visit = visit(feed, library());
        visit.focus_card(2, 1, 1);
        visit.focus_card(1, 2, 2);
        visit.come_back();
        assert_eq!(visit.on(), Focus::Card(1, 2));
        assert_eq!(visit.card(), "Title c");
        assert_eq!(columns(&visit), [(0, 0), (2, 2), (1, 1)]);
    }
}

#[test]
fn a_card_that_moved_keeps_focus_and_one_that_went_gives_it_to_a_neighbour() {
    let mut visit = visit(recommended(None), library());
    visit.focus_card(1, 1, 1);
    visit.leave();
    visit.library().rows = Some(vec![
        row("new", vec![film("x"), film("y"), film("b")]),
        row("top", vec![film("d")]),
    ]);
    visit.enter();
    assert_eq!((visit.on(), visit.card()), (Focus::Card(0, 2), "Title b"));
    // Its place is Explore all's now, and that of a shorter row's end after that.
    for left in [vec!["x", "y"], vec!["x"]] {
        let films = left.iter().map(|id| film(id)).collect();
        visit.library().rows = Some(vec![row("new", films)]);
        visit.told(Told::WarningRetry);
        assert_eq!(visit.on(), Focus::Card(0, left.len()));
        assert_eq!(visit.card(), "Explore all");
    }
}

#[test]
fn explore_all_is_a_place_to_come_back_to() {
    let mut visit = visit(recommended(None), library());
    assert_eq!(visit.rows()[1].1.len(), 4);
    visit.focus_card(1, 3, 3);
    visit.come_back();
    assert_eq!(visit.on(), Focus::Card(1, 3));
    assert_eq!(visit.card(), "Explore all");
}

#[test]
fn an_empty_page_forgets_the_card_and_keeps_the_rows_places() {
    let mut visit = visit(recommended(None), library());
    visit.focus_card(1, 2, 2);
    visit.library().rows = Some(Vec::new());
    visit.told(Told::WarningRetry);
    assert!(matches!(visit.screen.state, State::Empty { .. }));
    visit.library().rows = library().rows;
    visit.told(Told::WarningRetry);
    // From the first row again.
    assert_eq!(visit.on(), Focus::Card(0, 0));
    assert_eq!(columns(&visit)[1], (2, 2));
}

#[test]
fn a_screen_reader_hears_the_card_or_the_button_with_focus() {
    let mut visit = visit(recommended(None), library());
    visit.said.clear();
    visit.focus_card(1, 0, 0);
    visit.focus_card(1, 3, 3);
    let row = visit.screen.rows[1].title.clone();
    let (index, count) = (3, 4);
    let last = InRow { row, index, count };
    assert_eq!(visit.in_row, Some(last));
    visit.library().rows = None;
    visit.leave();
    visit.page.content = None;
    visit.enter();
    let said = [
        (Some(place_in_rows(1, 0)), "Title a".to_owned()),
        (Some(place_in_rows(1, 3)), "Explore all".to_owned()),
        (None, "Retry".to_owned()),
    ];
    // The stand-in for the drawn page can say the button twice.
    visit.said.dedup();
    assert_eq!(visit.said, said);
}
