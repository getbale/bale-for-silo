//! Another profile, and the way back to the one before.

use super::*;

/// A switch from a title's page over Settings.
fn switched() -> App {
    let mut app = App::at_home();
    app.over(Over::Settings);
    app.ask(Request::SwitchProfile);
    app.rest();
    app
}

fn opened(profile: &str) -> Option<String> {
    Some(profile.to_owned())
}

#[test]
fn a_switch_closes_the_profile_and_asks_who_is_watching() {
    let mut app = App::at_home();
    app.shell_asks(Request::OpenOver {
        page: Over::Profiles { adds: true },
    });
    assert_eq!(app.called(), ["close_profile"]);
    assert_eq!(
        app.on_screen(),
        &Target::who_is_watching(true, opened("sam"))
    );
    assert_eq!(app.depth(), 1, "Who's watching has nothing behind it");
    assert!(app.ended.is_empty(), "the switch can be called off");
}

#[test]
fn back_asks_the_server_once_and_reopens_the_profile_where_it_was() {
    let mut app = switched();
    app.ask(Request::LeaveProfiles);
    assert_eq!(app.called(), ["check_closed_profile"]);
    // Impatience changes nothing.
    app.ask(Request::LeaveProfiles);
    assert_eq!(app.called(), ["check_closed_profile"]);
    assert_eq!(
        app.on_screen(),
        &Target::who_is_watching(false, opened("sam"))
    );

    app.tell(Event::ClosedProfileChecked { is_valid: true });
    assert_eq!(app.called(), ["reopen_profile", "check_closed_profile"]);
    assert_eq!(app.on_screen(), &Target::Settings);
    assert_eq!(app.shown(), (true, true));
    assert_eq!(app.depth(), 2);
    assert_eq!(app.ended, [4], "only Who's watching is over");
    let viewer = app.session.viewer();
    assert!(app.way.visit(3, viewer.as_ref()).is_current);
}

#[test]
fn a_profile_that_cant_be_opened_again_leaves_the_choice() {
    let cases: [fn(&mut App) -> bool; 2] = [
        |_| false,
        |app| {
            app.session.failing.push("reopen_profile");
            true
        },
    ];
    for prepare in cases {
        let mut app = switched();
        let is_valid = prepare(&mut app);
        app.ask(Request::LeaveProfiles);
        app.rest();
        app.tell(Event::ClosedProfileChecked { is_valid });
        assert!(matches!(app.on_screen(), Target::Profiles { .. }));
        assert_eq!(app.told(), [(4, &Told::Stays)]);
        assert_eq!(app.ended, [1, 2, 3]);
        // The next Back leaves Bale.
        app.rest();
        app.ask(Request::LeaveProfiles);
        assert_eq!(app.called(), ["ask_to_leave"]);
        assert_eq!(app.told(), [(4, &Told::Stays)]);
    }
}

#[test]
fn an_answer_that_comes_too_late_opens_nothing() {
    // The viewer chose another one meanwhile.
    let mut app = switched();
    app.ask(Request::LeaveProfiles);
    app.ask(Request::OpenProfile {
        profile: sam(),
        proof: None,
    });
    assert!(app.called().contains(&"forget_closed_profile".to_owned()));
    app.rest();
    app.tell(Event::ClosedProfileChecked { is_valid: true });
    assert_eq!(app.on_screen(), &Target::Shell);
    assert!(app.steps.is_empty() && app.called().is_empty());

    // The login is another one.
    let mut app = switched();
    app.ask(Request::LeaveProfiles);
    app.session.sign_in(None);
    app.rest();
    app.tell(Event::ClosedProfileChecked { is_valid: true });
    assert!(app.called().is_empty());
}

#[test]
fn the_way_back_outlives_a_profiles_form_and_change_account_only() {
    for request in [
        Request::EditProfile { profile: None },
        Request::ChangeAccount,
    ] {
        let mut app = switched();
        app.ask(request);
        app.rest();
        app.ask(Request::GoBack);
        app.rest();
        app.ask(Request::LeaveProfiles);
        assert_eq!(app.called(), ["check_closed_profile"]);
    }
    let mut app = switched();
    app.tell(Event::DebugTitle {
        id: "film".to_owned(),
    });
    assert_eq!(app.called(), ["forget_closed_profile"]);
    assert_eq!(app.ended, [1, 2, 3]);
}

#[test]
fn a_switch_is_over_when_bale_leaves_the_foreground() {
    let mut app = switched();
    app.tell(Event::LeftForeground);
    assert_eq!(app.called(), ["forget_closed_profile"]);
    assert_eq!(app.ended, [1, 2, 3]);
    app.rest();
    app.ask(Request::LeaveProfiles);
    assert_eq!(app.called(), ["ask_to_leave"]);
    // Without one there is nothing to forget.
    app.rest();
    app.tell(Event::LeftForeground);
    assert!(app.called().is_empty());
}

#[test]
fn a_switch_is_over_with_the_login_of_its_profile() {
    // Another account, which has to sign in first.
    let mut app = switched();
    app.ask(Request::ChangeAccount);
    app.rest();
    app.session.lead = Some(Lead::Login);
    app.ask(Request::OpenAccount {
        account: "two".to_owned(),
    });
    assert!(matches!(app.on_screen(), Target::SignIn { .. }));
    assert!(app.called().contains(&"forget_closed_profile".to_owned()));
    assert!([1, 2, 3].iter().all(|page| app.ended.contains(page)));

    // The same while the server is being asked about that profile, whatever ended the login.
    let mut app = switched();
    app.ask(Request::LeaveProfiles);
    app.rest();
    app.session.viewer = None;
    app.tell(Event::SignedOut);
    assert!([1, 2, 3].iter().all(|page| app.ended.contains(page)));
    assert!(app.way.closed.is_none() && app.way.reopening.is_some());
}

#[test]
fn back_reaches_the_choice_that_couldnt_be_drawn() {
    let mut app = switched();
    app.session.undrawn = vec![4];
    assert!(app.back());
    assert_eq!(app.called(), ["check_closed_profile"]);
    app.tell(Event::ClosedProfileChecked { is_valid: false });
    app.rest();
    assert!(app.back());
    assert_eq!(app.called(), ["ask_to_leave"]);
}

#[test]
fn a_chosen_profile_opens_its_shell() {
    let mut app = switched();
    app.ask(Request::OpenProfile {
        profile: sam(),
        proof: None,
    });
    assert_eq!(
        app.called(),
        ["open_profile", "forget_closed_profile", "read_home"]
    );
    assert_eq!(app.on_screen(), &Target::Shell);
    assert_eq!(app.depth(), 1);
    assert_eq!(app.ended, [1, 2, 3, 4]);

    // It can't be saved: the choice stays.
    let mut app = switched();
    app.session.failing.push("open_profile");
    app.ask(Request::OpenProfile {
        profile: sam(),
        proof: None,
    });
    assert!(matches!(app.on_screen(), Target::Profiles { .. }));
    assert_eq!(app.called(), ["open_profile"], "nothing is read for it");
}

#[test]
fn the_open_profile_was_deleted() {
    let mut app = App::at_home();
    app.shell_asks(Request::ProfileGone {
        id: "robin".to_owned(),
    });
    assert!(app.called().is_empty(), "it isn't the open one any more");
    app.shell_asks(Request::ProfileGone {
        id: "sam".to_owned(),
    });
    assert_eq!(app.called(), ["leave_profile"]);
    assert_eq!(app.on_screen(), &who_is_watching());
    assert_eq!(app.ended, [1, 2], "nothing leads back to it");
    app.rest();
    app.ask(Request::LeaveProfiles);
    assert_eq!(app.called(), ["ask_to_leave"]);
}

#[test]
fn a_form_and_its_pictures_go_back_page_by_page() {
    let mut app = switched();
    app.ask(Request::EditProfile {
        profile: opened("sam"),
    });
    app.rest();
    app.ask(Request::ChoosePicture);
    app.rest();
    let picture = Target::ProfilePicture {
        profile: None,
        is_sample: false,
    };
    assert_eq!(app.on_screen(), &picture);
    assert_eq!(app.depth(), 3);
    app.ask(Request::GoBack);
    assert!(matches!(app.on_screen(), Target::ProfileEditor { .. }));
}

#[test]
fn a_page_of_the_profiles_with_nothing_behind_it_leads_to_the_choice() {
    let mut app = App::at_home();
    app.session.lead = Some(Lead::Login);
    app.tell(Event::LoginOver);
    app.session.sign_in(None);
    app.rest();
    let editor = Target::ProfileEditor {
        profile: None,
        is_sample: false,
    };
    app.way.open_alone(&mut app.session, editor);
    app.rest();
    app.ask(Request::GoBack);
    assert_eq!(app.on_screen(), &who_is_watching());
    assert_eq!(app.depth(), 1);
}
