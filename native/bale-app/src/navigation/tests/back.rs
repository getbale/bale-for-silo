//! Back, from what lies over a page to the question whether to leave Bale.

use super::*;

#[test]
fn what_lies_over_the_page_comes_first_then_the_page_then_the_one_before() {
    let mut app = App::at_home();
    app.open_title("film");
    let page = app.page();
    app.session.takers = vec![Taker::Page(page), Taker::Layer];
    for _ in 0..2 {
        assert!(app.back());
        assert!(app.steps.is_empty());
        app.session.takers.pop();
    }
    assert!(app.back());
    assert_eq!(app.on_screen(), &Target::Shell);
    assert_eq!(app.shown(), (true, false));
}

#[test]
fn in_the_shell_a_menu_comes_before_the_page_and_the_bar_after_it() {
    let mut app = App::at_home();
    let shell = app.shell();
    app.session.takers = vec![Taker::Bar(shell), Taker::Page(2), Taker::Menu(shell)];
    for _ in 0..3 {
        assert!(app.back());
        assert!(app.called().is_empty() && app.steps.is_empty());
        app.session.takers.pop();
    }
    // At the root Bale asks before it closes.
    assert!(app.back());
    assert_eq!(app.called(), ["ask_to_leave"]);
    app.tell(Event::LeaveDeclined);
    assert_eq!(app.told(), [(shell, &Told::Stays)]);
}

#[test]
fn bale_closes_when_nothing_can_ask() {
    let mut app = App::at_home();
    app.session.failing.push("ask_to_leave");
    assert!(!app.back());
}

#[test]
fn never_while_a_page_fades_except_in_the_player() {
    let mut app = App::at_home();
    app.ask(Request::Person {
        person_id: "7".to_owned(),
    });
    assert!(app.way.drops_key(false) && app.way.drops_key(true));
    app.steps.clear();
    assert!(app.back());
    assert!(app.steps.is_empty());
    app.rest();
    assert!(!app.way.drops_key(false));

    app.tell(Event::DebugPlayer);
    assert!(app.way.drops_key(false) && !app.way.drops_key(true));
    app.session.takers.push(Taker::Player);
    app.steps.clear();
    assert!(app.back(), "the player stops, and says when it is left");
    assert!(app.steps.is_empty());
}

#[test]
fn a_page_under_the_bar_that_fades_holds_the_keys_too() {
    let mut app = App::at_home();
    app.show_root(Root::Search);
    assert!(app.way.drops_key(true));
    app.tell(Event::Faded {
        is_under_bar: false,
    });
    assert!(app.way.is_fading(), "it isn't over with the other fade");
    // The next screen takes it away.
    app.open_title("film");
    assert!(!app.way.is_fading());
}

#[test]
fn never_into_sign_in() {
    // Sign-in is behind a page only when that was opened from it.
    let mut app = App::at_address();
    app.way.open(
        &mut app.session,
        Target::ChangeAccount { is_sample: false },
        None,
    );
    app.rest();
    assert!(!app.back());
    assert_eq!(app.on_screen(), &Target::ChangeAccount { is_sample: false });
}

#[test]
fn a_page_that_couldnt_be_drawn_is_left_like_any_other() {
    let mut app = App::at_home();
    app.open_title("film");
    app.session.undrawn = vec![app.page()];
    assert!(app.back());
    assert_eq!(app.on_screen(), &Target::Shell);

    let mut app = App::at_accounts();
    app.session.undrawn = vec![app.page()];
    app.session.viewer = None;
    app.session.lead = Some(Lead::Login);
    assert!(app.back());
    assert_eq!(app.on_screen(), &Target::sign_in(Opens::Login, false));

    let mut app = App::at_address();
    app.session.undrawn = vec![app.page()];
    assert!(app.back());
    assert_eq!(app.called(), ["ask_to_leave"]);
}

#[test]
fn an_empty_shell_goes_back_too() {
    let mut app = App::default();
    app.tell(Event::Start);
    app.rest();
    assert!(app.back());
    assert_eq!(app.called(), ["ask_to_leave"]);
    assert!(!Navigation::default().back(&mut app.session).0);
}
