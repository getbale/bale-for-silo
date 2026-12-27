//! The month picker over the page.

use ui::calendar::{At, PickerFocus, PickerLevel};
use ui::calendar_content::PickerInput::{Back, Choose, Page};
use ui::input::Action::{Down, Left, Right, Up};

use super::*;

/// The open picker on 26 December 2026, in its cell of that number.
fn open_picker(releases: &[(&'static str, Value)]) -> Visit {
    let mut visit = Visit::open(releases);
    visit.asked.clear();
    visit.press_button(At::Month);
    visit
}

fn focus(visit: &Visit) -> PickerFocus {
    visit.picker().focus
}

/// The title buttons, or the cells of its first row on the levels above the days.
fn row(visit: &Visit) -> Vec<&str> {
    let cells = visit.picker().cells.iter().take(3);
    cells.map(|cell| cell.label.as_str()).collect()
}

#[test]
fn it_opens_on_the_selected_day_over_the_shell() {
    let visit = open_picker(&[("2026-12-03", movie("a")), ("2027-01-03", movie("n"))]);
    let picker = visit.picker();
    assert_eq!(
        (picker.level, picker.focus),
        (PickerLevel::Days, PickerFocus::Cell(26))
    );
    assert_eq!(
        (&*picker.titles, &*picker.today),
        (&["December".to_owned(), "2026".to_owned()][..], "Today")
    );
    assert_eq!(picker.weekdays, ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"]);
    assert_eq!(visit.asked, [Request::OverShell { shown: true }]);
    assert_eq!(visit.last_said(), "26");
    let dim: Vec<_> = picker.cells.iter().map(|cell| cell.opacity < 1.0).collect();
    assert!(dim[0] && !dim[1] && !dim[31] && dim[32]);
    assert!(picker.cells[26].today && !picker.cells[25].today);
    // A day of another month has no mark, whatever is known of it.
    assert_eq!((visit.picker_marks(), visit.months().len()), (vec!["3"], 1));
}

#[test]
fn directions_move_inside_a_page_and_past_its_sides() {
    let mut visit = open_picker(&[]);
    visit.pick_all(&[Right]);
    assert_eq!(
        (focus(&visit), visit.last_said()),
        (PickerFocus::Cell(27), "27")
    );
    visit.pick_all(&[Right]);
    // The next month, in the same place.
    assert_eq!(
        (focus(&visit), &*visit.picker().titles[0]),
        (PickerFocus::Cell(27), "January")
    );
    assert_eq!(visit.last_said(), "24");
    visit.pick_all(&[Up, Left, Left, Left, Left, Left, Left, Left]);
    assert_eq!(
        (focus(&visit), &*visit.picker().titles[0]),
        (PickerFocus::Cell(14), "December")
    );
}

#[test]
fn up_and_down_reach_the_titles_and_today() {
    let mut visit = open_picker(&[]);
    visit.pick_all(&[Up, Up, Up]);
    assert_eq!(focus(&visit), PickerFocus::Cell(5));
    // The title over the right half of the row.
    visit.pick_all(&[Up]);
    assert_eq!(
        (focus(&visit), visit.last_said()),
        (PickerFocus::Title(1), "2026")
    );
    visit.pick_all(&[Up, Right]);
    assert_eq!(focus(&visit), PickerFocus::Title(1));
    visit.pick_all(&[Left, Left]);
    assert_eq!(
        (focus(&visit), visit.last_said()),
        (PickerFocus::Title(0), "December")
    );
    // Down goes to the column of the shown day.
    visit.pick_all(&[Down]);
    assert_eq!(focus(&visit), PickerFocus::Cell(5));
    visit.pick_all(&[Left, Left, Left, Up]);
    assert_eq!(focus(&visit), PickerFocus::Title(0), "over the left half");
    visit.pick_all(&[Down, Down, Down, Down, Down, Down, Down]);
    assert_eq!(
        (focus(&visit), visit.last_said()),
        (PickerFocus::Today, "Today")
    );
    visit.pick_all(&[Down, Left, Right]);
    assert_eq!(focus(&visit), PickerFocus::Today);
    visit.pick_all(&[Up]);
    assert_eq!(focus(&visit), PickerFocus::Cell(35));
}

#[test]
fn the_bumpers_turn_the_page_and_a_button_gives_focus_to_the_shown_day() {
    let mut visit = open_picker(&[]);
    visit.pick(Page(1));
    assert_eq!(
        (focus(&visit), &*visit.picker().titles[0]),
        (PickerFocus::Cell(26), "January")
    );
    visit.pick(Page(-1));
    visit.pick_all(&[Up, Up, Up, Up]);
    assert_eq!(focus(&visit), PickerFocus::Title(1));
    visit.pick(Page(1));
    // 26 January 2027 is a Tuesday in the fifth row.
    assert_eq!(
        (focus(&visit), visit.last_said()),
        (PickerFocus::Cell(29), "26")
    );
}

#[test]
fn the_levels_open_and_go_back_the_way_they_came() {
    let mut visit = open_picker(&[]);
    visit.pick_all(&[Up, Up, Up, Up, Left]);
    visit.pick(Choose);
    let picker = visit.picker();
    assert_eq!(
        (picker.level, picker.focus),
        (PickerLevel::Months, PickerFocus::Cell(11))
    );
    assert_eq!(
        (&*picker.titles, picker.weekdays.len()),
        (&["2026".to_owned()][..], 0)
    );
    assert_eq!(
        (row(&visit), visit.last_said()),
        (vec!["Jan", "Feb", "Mar"], "Dec")
    );
    assert!(picker.cells[11].origin && !picker.cells[10].origin);
    visit.pick_all(&[Up, Up, Up, Up]);
    assert_eq!(focus(&visit), PickerFocus::Title(0));
    visit.pick(Choose);
    let picker = visit.picker();
    assert_eq!(
        (picker.level, picker.focus),
        (PickerLevel::Years, PickerFocus::Cell(7))
    );
    assert_eq!((picker.titles.len(), &*picker.decade), (0, "2020 – 2029"));
    assert_eq!(
        (row(&visit), visit.last_said()),
        (vec!["2019", "2020", "2021"], "2026")
    );
    assert!(picker.cells[0].opacity < 1.0 && picker.cells[1].opacity == 1.0);
    // Without a title there is nothing above the first row.
    visit.pick_all(&[Up, Up, Up, Up]);
    assert_eq!(focus(&visit), PickerFocus::Cell(1));
    visit.pick(Page(1));
    assert_eq!(visit.picker().decade, "2030 – 2039");
    visit.pick(Back);
    assert_eq!(
        (visit.picker().level, focus(&visit)),
        (PickerLevel::Months, PickerFocus::Cell(11))
    );
    assert_eq!(visit.picker().titles, ["2026"]);
    visit.pick(Back);
    assert_eq!(
        (visit.picker().level, focus(&visit)),
        (PickerLevel::Days, PickerFocus::Cell(26))
    );
    visit.asked.clear();
    visit.pick(Back);
    assert!(visit.screen.picker.is_none());
    assert_eq!(visit.asked, [Request::OverShell { shown: false }]);
    assert_eq!(
        (visit.screen.at, visit.last_said()),
        (At::Month, "Dec 2026")
    );
    assert_eq!(
        (visit.screen.selected(), visit.months().len()),
        ("Saturday, December 26", 1)
    );
}

#[test]
fn a_month_or_a_year_shows_its_days_and_back_closes_from_there() {
    let mut visit = open_picker(&[]);
    visit.pick_all(&[Up, Up, Up, Up]);
    visit.pick(Choose);
    assert_eq!(visit.picker().level, PickerLevel::Years);
    visit.pick_all(&[Right]);
    visit.pick(Choose);
    let picker = visit.picker();
    assert_eq!(
        (picker.level, &*picker.titles),
        (
            PickerLevel::Days,
            &["December".to_owned(), "2027".to_owned()][..]
        )
    );
    // The first of the month.
    assert_eq!(visit.last_said(), "1");
    visit.pick(Back);
    assert!(visit.screen.picker.is_none());
}

#[test]
fn a_chosen_day_is_shown_at_once_with_the_month_the_picker_read() {
    let mut visit = open_picker(&[("2027-02-04", movie("f")), ("2026-12-26", movie("a"))]);
    visit.pick(Page(1));
    visit.pick(Page(1));
    assert_eq!((visit.picker_marks(), visit.months().len()), (vec!["4"], 3));
    visit.pick_all(&[Up, Up, Up, Left]);
    assert_eq!(
        (visit.last_said(), focus(&visit)),
        ("5", PickerFocus::Cell(4))
    );
    visit.pick_all(&[Left]);
    visit.pick(Choose);
    assert!(visit.screen.picker.is_none() && !visit.is_dwelling());
    assert_eq!(
        (visit.screen.selected(), visit.screen.cards()),
        ("Thursday, February 4", vec!["f"])
    );
    assert_eq!((visit.screen.at, visit.months().len()), (At::Strip, 3));
    let slide = day("2027-02-04") - day("2026-12-26");
    assert_eq!(visit.screen.slides, [slide]);
}

#[test]
fn today_leads_back_to_today() {
    let mut visit = Visit::open(&[("2026-12-26", movie("a"))]);
    visit.turn(7);
    visit.dwelt();
    visit.press_button(At::Month);
    visit.pick_all(&[Down, Down, Down, Down, Down, Down]);
    assert_eq!(focus(&visit), PickerFocus::Today);
    visit.pick(Choose);
    assert_eq!(
        (visit.screen.selected(), visit.screen.cards()),
        ("Saturday, December 26", vec!["a"])
    );
}

#[test]
fn the_same_day_only_closes_it_but_ends_its_wait() {
    let mut visit = open_picker(&[("2026-12-27", movie("a"))]);
    visit.pick(Choose);
    assert_eq!((visit.screen.at, visit.months().len()), (At::Strip, 1));
    visit.turn(1);
    visit.press_button(At::Month);
    visit.pick(Choose);
    assert_eq!(visit.screen.cards(), ["a"], "without the wait");
}

#[test]
fn a_month_is_read_once_while_the_picker_shows_it() {
    let mut visit = open_picker(&[("2027-01-04", movie("n"))]);
    visit.is_slow = true;
    visit.pick(Page(1));
    assert_eq!(
        (visit.awaited(), visit.picker_marks()),
        (vec!["2027-01".to_owned()], vec![])
    );
    // To a title and back: the same month still.
    visit.pick_all(&[Up, Up, Up, Up, Left]);
    visit.pick(Choose);
    visit.pick(Back);
    assert_eq!(visit.awaited().len(), 1);
    visit.answer();
    assert_eq!(visit.picker_marks(), ["4"]);
    // Another month lets it go, but the days keep their marks until that one is here.
    visit.pick(Page(1));
    visit.pick(Page(-1));
    assert_eq!(
        (visit.picker_marks(), visit.awaited()),
        (vec!["4"], vec!["2027-02".to_owned()])
    );
    visit.answer();
    assert_eq!(visit.picker_marks(), ["4"]);
    visit.pick(Page(1));
    assert_eq!((visit.awaited().len(), visit.months().len()), (0, 3));
}

#[test]
fn a_month_that_fails_has_no_marks_and_is_read_when_it_is_shown_again() {
    let mut visit = open_picker(&[]);
    visit.library().broken.insert("2027-01");
    visit.pick(Page(1));
    assert_eq!((visit.picker_marks().len(), visit.state()), (0, "empty"));
    visit.pick(Page(-1));
    visit.pick(Page(1));
    assert_eq!(visit.months().len(), 3);
}

#[test]
fn a_month_the_page_waits_for_marks_the_picker_too() {
    let mut visit = Visit::new(&[("2026-12-03", movie("a"))]);
    visit.is_slow = true;
    visit.enter_on("2026-12-26");
    visit.press_button(At::Month);
    assert_eq!(visit.awaited().len(), 1, "it is shared");
    visit.answer();
    assert_eq!((visit.picker_marks(), visit.state()), (vec!["3"], "empty"));
    // It is still the page's when the picker closes.
    visit.pick(Back);
    visit.turn(-1);
    visit.dwelt();
    assert_eq!((visit.state(), visit.months().len()), ("empty", 1));
}

#[test]
fn a_day_that_loads_under_the_picker_leaves_focus_to_it() {
    let mut visit = Visit::new(&[("2026-12-26", movie("a"))]);
    visit.is_slow = true;
    visit.enter_on("2026-12-26");
    visit.turn(1);
    visit.turn(-1);
    visit.drawn(calendar_content::Event::Enter);
    visit.press_button(At::Month);
    visit.answer();
    assert_eq!(
        (visit.screen.cards(), visit.screen.at),
        (vec!["a"], At::Month)
    );
    assert_eq!(visit.last_said(), "26");
}

#[test]
fn the_calendars_ends_stop_the_picker() {
    let mut visit = Visit::new(&[]);
    visit.enter_on("2100-12-31");
    visit.press_button(At::Month);
    // Friday; the days after it are the next century's.
    let PickerFocus::Cell(cell) = focus(&visit) else {
        panic!("no cell");
    };
    visit.pick_all(&[Right]);
    assert_eq!(focus(&visit), PickerFocus::Cell(cell));
    visit.pick(Page(1));
    assert_eq!(
        (focus(&visit), &*visit.picker().titles[1]),
        (PickerFocus::Cell(cell), "2100")
    );
    assert_eq!(visit.months().len(), 1);
    // From the button under them, focus finds a day that can be chosen.
    visit.pick_all(&[Down, Down]);
    assert_eq!(focus(&visit), PickerFocus::Cell(cell));
}

#[test]
fn a_language_that_begins_with_the_year_has_its_buttons_the_other_way_round() {
    for (language, titles) in [("ja", ["2026", "12月"]), ("de", ["Dezember", "2026"])] {
        let mut visit = Visit::made(None, language, Library::default());
        visit.enter_on("2026-12-26");
        visit.press_button(At::Month);
        assert_eq!(visit.picker().titles, titles, "{language}");
        visit.pick_all(&[Up, Up, Up, Up, Left]);
        assert_eq!(visit.last_said(), titles[0]);
        visit.pick(Choose);
        let level = match language {
            "ja" => PickerLevel::Years,
            _ => PickerLevel::Months,
        };
        assert_eq!(visit.picker().level, level);
    }
}

#[test]
fn a_picker_that_cannot_be_drawn_closes_again() {
    for by_host in [false, true] {
        let mut visit = open_picker(&[]);
        if by_host {
            visit.told(Told::OverShellFailed);
        } else {
            visit.drawn(calendar_content::Event::PickerFailed);
        }
        assert!(visit.screen.picker.is_none());
        assert_eq!(
            (visit.screen.at, visit.last_said()),
            (At::Month, "Dec 2026")
        );
    }
}

#[test]
fn it_is_gone_when_the_page_comes_back() {
    let mut visit = open_picker(&[]);
    visit.leave();
    visit.enter_on("2026-12-26");
    assert!(visit.screen.picker.is_none());
    visit.pick(Choose);
    assert_eq!(visit.screen.at, At::Strip);
}
