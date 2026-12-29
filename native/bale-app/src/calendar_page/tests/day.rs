//! Selecting a day, and the moment it waits before it is read.

use bale_core::http_request::Failure;
use ui::calendar::At;
use ui::calendar_content::Event as Drawn;

use super::*;
use crate::failure_text::refused;

fn a_week() -> Vec<(&'static str, Value)> {
    vec![
        ("2026-12-26", movie("a")),
        ("2026-12-26", movie("b")),
        ("2026-12-27", movie("c")),
        ("2026-12-28", movie("d")),
    ]
}

#[test]
fn the_page_opens_on_today_and_reads_its_month() {
    let mut visit = Visit::new(&a_week());
    visit.is_slow = true;
    visit.enter_as(at_home("2026-12-26"));
    assert_eq!(
        (visit.state(), visit.awaited()),
        ("loading", vec!["2026-12".to_owned()])
    );
    let title = "Calendar".to_owned();
    assert_eq!(visit.asked, [Request::Page { title }], "it takes no focus");
    assert_eq!(visit.screen.selected(), "Saturday, December 26");
    assert!(visit.screen.header.days[3].today && visit.screen.marked().is_empty());
    visit.answer();
    assert_eq!(visit.screen.cards(), ["a", "b"]);
    assert_eq!(visit.screen.marked(), ["26", "27", "28"]);
    assert!(visit.screen.slides.is_empty());
    let mut requests = visit.requests().into_iter();
    assert!(requests.any(|target| target.contains("timezone=Europe%2FBerlin")));
}

#[test]
fn a_day_shows_only_once_it_stays_selected() {
    let mut visit = Visit::open(&a_week());
    let before = visit.screen.day.clone();
    visit.turn(1);
    // The strip moves at once; the cards before stay. Drawn as another day's they would be made anew, and flash.
    assert_eq!(visit.screen.day, before);
    assert_eq!(visit.screen.selected(), "Sunday, December 27");
    assert_eq!(
        (visit.screen.cards(), &*visit.screen.slides),
        (vec!["a", "b"], &[1][..])
    );
    assert_eq!(visit.last_said(), "Sunday, December 27");
    visit.dwelt();
    assert_eq!(visit.screen.cards(), ["c"]);
    assert_ne!(visit.screen.day.key, before.key);
    assert_eq!(visit.months().len(), 1);
}

#[test]
fn only_the_last_of_fast_steps_is_shown() {
    let mut visit = Visit::open(&a_week());
    visit.turn(1);
    let first = visit.waits.clone();
    visit.turn(1);
    assert_eq!(visit.waits.len(), first.len(), "one timer, started again");
    // The first wait's end came late.
    let (timer, ticket) = first[first.len() - 1];
    visit.step(crate::page::Event::TimeUp { timer, ticket });
    assert_eq!(visit.screen.cards(), ["a", "b"]);
    visit.dwelt();
    assert_eq!(
        (visit.screen.cards(), &*visit.screen.slides),
        (vec!["d"], &[1, 1][..])
    );
}

#[test]
fn a_week_is_a_step_too() {
    let mut visit = Visit::open(&[("2027-01-02", movie("n"))]);
    visit.turn(7);
    assert_eq!(visit.screen.selected(), "Saturday, January 2");
    assert_eq!((visit.months().len(), &*visit.screen.slides), (1, &[7][..]));
    visit.dwelt();
    assert_eq!(visit.screen.cards(), ["n"]);
    visit.turn(-7);
    assert_eq!(visit.screen.selected(), "Saturday, December 26");
    assert_eq!(visit.screen.slides, [7, -7]);
}

#[test]
fn down_while_a_day_waits_reads_it_now_and_enters_it() {
    let mut visit = Visit::open(&a_week());
    visit.turn(1);
    visit.drawn(Drawn::Enter);
    assert_eq!(
        (visit.screen.cards(), visit.screen.at),
        (vec!["c"], At::Grid)
    );
    assert_eq!(visit.last_said(), "c, Movie");

    // The same with a month that isn't here yet.
    let mut visit = Visit::open(&[("2027-01-02", movie("n"))]);
    visit.turn(7);
    visit.is_slow = true;
    visit.drawn(Drawn::Enter);
    assert_eq!((visit.state(), visit.screen.at), ("loading", At::Strip));
    visit.answer();
    assert_eq!(
        (visit.screen.cards(), visit.screen.at),
        (vec!["n"], At::Grid)
    );
}

#[test]
fn a_viewer_who_went_on_meanwhile_is_not_pulled_into_the_day() {
    let mut visit = Visit::open(&[("2027-01-02", movie("n"))]);
    visit.turn(7);
    visit.is_slow = true;
    visit.drawn(Drawn::Enter);
    visit.go_to(At::Month, 0);
    visit.answer();
    assert_eq!(
        (visit.screen.cards(), visit.screen.at),
        (vec!["n"], At::Month)
    );
}

#[test]
fn down_enters_a_day_with_releases_and_stays_on_an_empty_one() {
    let mut visit = Visit::open(&a_week());
    visit.drawn(Drawn::Enter);
    assert_eq!((visit.screen.at, visit.screen.card), (At::Grid, 0));
    let mut visit = Visit::open(&[]);
    visit.drawn(Drawn::Enter);
    assert_eq!((visit.state(), visit.screen.at), ("empty", At::Strip));
}

#[test]
fn the_calendars_first_and_last_day_are_the_end() {
    for (today, away) in [("1900-01-01", -1), ("2100-12-31", 1)] {
        let mut visit = Visit::new(&[]);
        visit.enter_on(today);
        let name = visit.screen.selected().to_owned();
        for days in [away, 7 * away] {
            visit.turn(days);
            assert!(!visit.is_dwelling(), "{today}");
            assert_eq!(
                (visit.screen.selected(), &*visit.screen.slides),
                (&*name, &[][..])
            );
        }
        // The days beyond aren't there, and neither are their months.
        let opacities = visit.screen.header.days.iter().map(|day| day.opacity);
        let hidden: Vec<_> = opacities.map(|opacity| opacity == 0.0).collect();
        let expected = match away {
            -1 => [true, true, true, false, false, false, false],
            _ => [false, false, false, false, true, true, true],
        };
        assert_eq!(
            (hidden, visit.months().len()),
            (expected.to_vec(), 1),
            "{today}"
        );
        visit.turn(-away);
        assert_ne!(visit.screen.selected(), name);
    }
}

#[test]
fn an_empty_day_names_its_date_apart() {
    let mut visit = Visit::open(&[]);
    let parts = |visit: &Visit| match &visit.screen.day.body {
        Body::Empty(before, date, after) => [before, date, after].map(String::clone),
        body => panic!("{body:?}"),
    };
    let expected = ["Nothing scheduled for ", "Saturday, December 26", "."];
    assert_eq!(parts(&visit), expected);
    // It names the selected day at once, also while that one still waits.
    visit.turn(1);
    assert_eq!(parts(&visit)[1], "Sunday, December 27");
}

#[test]
fn a_month_that_fails_says_why_and_retry_reads_it_again() {
    let mut visit = Visit::open(&a_week());
    visit.leave();
    visit.is_slow = true;
    visit.enter_on("2026-12-26");
    visit.fail(refused(503, None, Some("Down for a moment")));
    assert_eq!(
        (visit.error(), visit.screen.at),
        ("Down for a moment", At::Strip)
    );
    visit.drawn(Drawn::Enter);
    assert_eq!((visit.screen.at, visit.last_said()), (At::Grid, "Retry"));
    visit.drawn(Drawn::Retry);
    assert_eq!((visit.state(), visit.screen.at), ("loading", At::Strip));
    visit.fail(ApiError::NoAnswer(Failure::Timeout));
    assert_eq!(
        visit.error(),
        "The server took too long to respond. Try again."
    );
    visit.drawn(Drawn::Retry);
    visit.answer();
    assert_eq!(visit.screen.cards(), ["a", "b"]);
}

#[test]
fn a_month_that_failed_is_read_once_more_when_the_server_is_back() {
    let mut visit = Visit::new(&a_week());
    visit.is_slow = true;
    visit.enter_on("2026-12-26");
    visit.fail(refused(403, None, Some("Not for you")));
    visit.told(Told::ServerBack);
    assert_eq!((visit.error(), visit.waiting.len()), ("Not for you", 0));
    visit.drawn(Drawn::Enter);
    visit.drawn(Drawn::Retry);
    visit.fail(ApiError::NoAnswer(Failure::Timeout));
    visit.drawn(Drawn::Enter);
    assert_eq!(visit.last_said(), "Retry");
    visit.told(Told::ServerBack);
    // The button is gone, and focus with it to the strip.
    assert_eq!((visit.state(), visit.screen.at), ("loading", At::Strip));
    visit.answer();
    assert_eq!(visit.screen.cards(), ["a", "b"]);
    let months = visit.months();
    visit.told(Told::ServerBack);
    assert_eq!((visit.awaited().len(), visit.months()), (0, months));
}

#[test]
fn an_answer_for_a_day_that_was_left_does_not_show_it() {
    let mut visit = Visit::open(&[("2026-12-26", movie("a")), ("2027-01-02", movie("n"))]);
    visit.is_slow = true;
    visit.turn(7);
    visit.dwelt();
    assert_eq!(
        (visit.state(), visit.awaited()),
        ("loading", vec!["2027-01".to_owned()])
    );
    visit.turn(-7);
    // January is here now, and the strip is on December again.
    visit.answer();
    assert_eq!(
        (visit.state(), visit.screen.selected()),
        ("loading", "Saturday, December 26")
    );
    visit.dwelt();
    assert_eq!((visit.screen.cards(), visit.months().len()), (vec!["a"], 2));
}

#[test]
fn without_a_login_it_says_so_and_asks_nothing() {
    let mut visit = Visit::new(&a_week());
    let gone = Attach {
        current: false,
        ..at_home("2026-12-26")
    };
    visit.enter_as(gone);
    assert_eq!(
        (visit.error(), visit.requests().len()),
        ("Sign in to load calendar.", 0)
    );
    visit.told(Told::Entered);
    visit.drawn(Drawn::Retry);
    assert_eq!((visit.state(), visit.screen.at), ("error", At::Strip));
    // The picker shows its days all the same, without marks.
    visit.press_button(At::Month);
    assert_eq!(
        (visit.picker().cells.len(), visit.requests().len()),
        (42, 0)
    );
}

#[test]
fn a_viewer_who_leaves_while_it_loads_gets_it_on_the_next_visit() {
    let mut visit = Visit::new(&a_week());
    visit.is_slow = true;
    visit.enter_on("2026-12-26");
    visit.leave();
    visit.enter_on("2026-12-26");
    assert_eq!(visit.awaited().len(), 1);
    visit.answer();
    assert_eq!(visit.screen.cards(), ["a", "b"]);
}

#[test]
fn midnight_between_visits_moves_today_but_not_the_selected_day() {
    let mut visit = Visit::open(&a_week());
    visit.leave();
    visit.enter_on("2026-12-27");
    assert_eq!(visit.screen.selected(), "Saturday, December 26");
    let today = visit.screen.header.days.iter().position(|day| day.today);
    assert_eq!((today, visit.screen.cards()), (Some(4), vec!["a", "b"]));
    visit.press_button(At::Month);
    let today = visit.picker().cells.iter().find(|cell| cell.today);
    assert_eq!(today.unwrap().label, "27");
}
