//! The filter and its menu.

use ui::calendar::At;

use super::*;

fn titles(menu: &crate::host::Menu) -> Vec<(&str, bool)> {
    let rows = menu.rows.iter();
    rows.map(|row| (row.title.as_str(), row.selected)).collect()
}

#[test]
fn the_menu_has_the_three_views_under_the_button() {
    let mut visit = Visit::made(Some("trending"), "en", Library::default());
    visit.enter_on("2026-12-26");
    assert_eq!(visit.months(), ["2026-12 trending"]);
    visit.press_button(At::Filter);
    let menu = visit.menu().unwrap();
    let rows = [("Following", false), ("Trending", true), ("All", false)];
    assert_eq!((titles(&menu), menu.focus), (rows.to_vec(), 1));
    assert_eq!((menu.title, menu.drill_in), (None, false));
    assert_eq!(menu.anchor, Some([600.0, 71.0, 80.0, 28.0]));
}

#[test]
fn back_closes_the_menu_and_changes_nothing() {
    for told in [Told::MenuBack, Told::MenuFailed] {
        let mut visit = Visit::open(&[]);
        visit.press_button(At::Filter);
        visit.told(told);
        assert!(visit.menu().is_none());
        assert_eq!(
            (visit.screen.at, visit.last_said()),
            (At::Filter, "Following")
        );
        assert_eq!(visit.months().len(), 1);
    }
}

#[test]
fn another_filter_reads_the_near_months_again() {
    let mut visit = Visit::new(&[("2026-12-29", movie("a"))]);
    visit.enter_on("2026-12-29");
    assert_eq!(visit.months(), ["2026-12 following", "2027-01 following"]);
    visit.turn(-7);
    visit.dwelt();
    visit.press_button(At::Filter);
    visit.is_slow = true;
    visit.asked.clear();
    visit.said.clear();
    visit.drawn(calendar_content::Event::Chosen(At::Filter, [0.0; 4]));
    visit.choose("All");
    // The button has its new name before a screen reader says it.
    assert_eq!(visit.said, [(None, "All".to_owned())]);
    assert_eq!((visit.screen.at, visit.state()), (At::Filter, "loading"));
    let setting = Request::SaveSetting {
        setting: Setting::CalendarFilter,
        value: "all",
    };
    assert_eq!(visit.asked[1..], [setting, Request::CloseMenu]);
    // January too, though the strip doesn't reach it any more.
    visit.answer();
    visit.answer();
    let months = visit.months();
    assert_eq!(months[2..], ["2026-12 all", "2027-01 all"]);
}

#[test]
fn the_months_of_the_filter_before_are_stopped() {
    let mut visit = Visit::new(&[("2026-12-26", movie("a"))]);
    visit.is_slow = true;
    visit.enter_on("2026-12-26");
    visit.press_button(At::Filter);
    visit.choose("Trending");
    assert_eq!(visit.awaited(), ["2026-12", "2026-12"]);
    // The old one was stopped before it asked the server, and says nothing on the page.
    visit.answer();
    assert_eq!((visit.state(), visit.months().len()), ("loading", 0));
    visit.answer();
    assert_eq!(
        (visit.screen.cards(), visit.months()),
        (vec!["a"], vec!["2026-12 trending".to_owned()])
    );
}

#[test]
fn the_same_filter_reads_everything_again() {
    let mut visit = Visit::open(&[]);
    visit.press_button(At::Filter);
    visit.choose("Following");
    assert_eq!(visit.months(), ["2026-12 following", "2026-12 following"]);
}

#[test]
fn a_new_filter_on_an_empty_day_shows_it_as_loading() {
    let mut visit = Visit::open(&[]);
    visit.press_button(At::Filter);
    visit.is_slow = true;
    visit.choose("All");
    assert_eq!(visit.state(), "loading");
}

#[test]
fn a_menu_that_is_gone_chooses_nothing() {
    let mut visit = Visit::open(&[]);
    visit.told(Told::MenuChosen { row: 1 });
    assert_eq!(
        (&*visit.screen.header.filter, visit.months().len()),
        ("Following", 1)
    );
    visit.press_button(At::Filter);
    visit.leave();
    visit.enter_on("2026-12-26");
    visit.told(Told::MenuBack);
    assert_eq!(visit.screen.at, At::Strip);
}
