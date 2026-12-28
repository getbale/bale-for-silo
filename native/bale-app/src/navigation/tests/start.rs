//! Where the app starts, and an expired login.

use super::*;

fn started(lead: Option<Lead>, automatic: Option<&str>) -> App {
    let mut app = App {
        session: Session {
            lead,
            automatic: automatic.map(str::to_owned),
            ..Session::default()
        },
        ..App::default()
    };
    app.tell(Event::Start);
    app
}

#[test]
fn each_state_of_the_saved_accounts_has_its_page() {
    let sign_in = |opens| Target::sign_in(opens, false);
    let pages = [
        (Some(Lead::Address), sign_in(Opens::Address)),
        (Some(Lead::Login), sign_in(Opens::Login)),
        (
            Some(Lead::ChangeAccount),
            Target::ChangeAccount { is_sample: false },
        ),
        // The list can't be read, and must not be replaced.
        (None, sign_in(Opens::UnreadableList)),
    ];
    for (lead, page) in pages {
        let app = started(lead, None);
        assert_eq!(app.on_screen(), &page);
        assert_eq!(app.depth(), 1);
        assert_eq!(app.shown(), (false, true), "the first page doesn't fade in");
        assert_eq!(app.called(), ["open_page"]);
    }
}

#[test]
fn somebody_who_is_signed_in_goes_on_to_the_profile_that_opens_by_itself() {
    let app = started(Some(Lead::Account), Some("sam"));
    assert_eq!(app.on_screen(), &Target::Shell);
    // Its login came with the proof of the PIN: it isn't chosen once more.
    // Home is asked for before the shell is there.
    assert_eq!(
        app.called(),
        ["open_page", "automatic_profile", "read_home"]
    );
    assert!(app.steps.contains(&Step::Call(Call::ShellComes)));
}

#[test]
fn without_such_a_profile_the_app_asks_who_is_watching() {
    let app = started(Some(Lead::Account), None);
    assert_eq!(app.on_screen(), &who_is_watching());
    assert_eq!(
        app.called(),
        [
            "open_page",
            "automatic_profile",
            "use_profile",
            "prepare_home"
        ]
    );
    assert!(app.has_called(&Call::UseProfile { id: None }));
}

#[test]
fn a_profile_that_is_not_open_yet_is_opened() {
    let mut app = App::at_address();
    app.session.automatic = Some("robin".to_owned());
    app.session.sign_in(None);
    app.ask(Request::SignedIn { ticket: 4 });
    let id = Some("robin".to_owned());
    assert!(app.has_called(&Call::UseProfile { id }));
    assert_eq!(app.on_screen(), &Target::Shell);
}

#[test]
fn a_second_start_changes_nothing() {
    let mut app = App::at_home();
    app.tell(Event::Start);
    assert!(app.steps.is_empty() && app.called().is_empty());
}

#[test]
fn an_expired_login_leads_to_sign_in_from_every_page() {
    type Way = fn(&mut App);
    let ways: [Way; 5] = [
        |_| {},
        |app| app.open_title("film"),
        |app| {
            app.open_title("film");
            app.tell(Event::DebugPlayer);
        },
        |app| app.over(Over::Settings),
        |app| app.over(Over::Profiles { adds: false }),
    ];
    for way in ways {
        let mut app = App::at_home();
        way(&mut app);
        app.steps.clear();
        app.tell(Event::LoginOver);
        assert_eq!(app.on_screen(), &Target::sign_in(Opens::Expired, false));
        assert_eq!(app.depth(), 1, "no page of the dead login is behind it");
        assert_eq!(app.shown(), (false, false));
    }
}

#[test]
fn an_expired_login_is_never_dropped_while_a_page_fades() {
    let mut app = App::at_home();
    app.ask(Request::Person {
        person_id: "7".to_owned(),
    });
    assert!(app.way.is_fading());
    app.tell(Event::LoginOver);
    assert_eq!(app.on_screen(), &Target::sign_in(Opens::Expired, false));
    assert!(app.way.is_fading());
}

#[test]
fn what_the_dead_login_had_ends_with_it() {
    let mut app = App::at_home();
    app.open_title("film");
    app.tell(Event::LoginOver);
    assert_eq!(app.ended, [1, 2, 3]);
    // Also what a switch of the profile would have led back to.
    let mut app = App::at_home();
    app.over(Over::Profiles { adds: false });
    assert!(app.ended.is_empty());
    app.tell(Event::LoginOver);
    assert_eq!(app.ended, [1, 2, 3]);
    assert!(app.called().contains(&"forget_closed_profile".to_owned()));
}
