//! Accounts, Change account, and signing out.

use super::*;

fn account(id: &str) -> Request {
    Request::OpenAccount {
        account: id.to_owned(),
    }
}

/// On Change account, over Who's watching.
fn at_change_account() -> App {
    let mut app = App::default();
    app.session.automatic = None;
    app.tell(Event::Start);
    app.rest();
    app.ask(Request::ChangeAccount);
    app.rest();
    app
}

#[test]
fn another_account_opens_with_its_own_choice_of_profiles() {
    let mut app = App::at_accounts();
    app.ask(account("two"));
    let switch = Call::SwitchAccount {
        server: None,
        account: Some("two".to_owned()),
        is_sample: false,
    };
    assert!(app.has_called(&switch));
    // Also when this Xbox opens the last profile by itself.
    assert_eq!(app.on_screen(), &who_is_watching());
    assert_eq!(app.depth(), 1);
    assert_eq!(app.ended, [1, 2, 3, 4]);
}

#[test]
fn the_choice_waits_also_when_the_account_has_to_sign_in_first() {
    let mut app = App::at_accounts();
    app.session.lead = Some(Lead::Login);
    app.ask(account("two"));
    assert_eq!(app.on_screen(), &Target::sign_in(Opens::Login, true));
    app.rest();
    // Its server was opened without encryption meanwhile, and the saved login counts again.
    app.session.has_saved_login = true;
    app.ask(Request::UseServer {
        address: "http://home".to_owned(),
        new: None,
        allows_http: true,
    });
    assert_eq!(app.on_screen(), &who_is_watching());
    assert!(!app.called().contains(&"automatic_profile".to_owned()));
}

#[test]
fn the_open_account_leads_to_its_choice_of_profiles() {
    let mut app = App::at_accounts();
    app.ask(account("one"));
    assert_eq!(app.called(), ["is_open_account", "close_profile"]);
    let sam = Some("sam".to_owned());
    assert_eq!(app.on_screen(), &Target::who_is_watching(false, sam));

    // The choice that opened Change account is still there.
    let mut app = at_change_account();
    app.ask(account("one"));
    assert_eq!(app.called(), ["is_open_account"]);
    assert_eq!(app.on_screen(), &who_is_watching());
    assert_eq!(app.shown(), (true, false));
}

#[test]
fn an_account_that_cant_be_opened_is_said_on_the_page() {
    let mut app = App::at_accounts();
    app.session.failing.push("switch_account");
    app.ask(account("two"));
    let failed = Call::AccountsChanged {
        page: app.page(),
        is_done: false,
        is_sample: false,
    };
    assert!(app.has_called(&failed));
    assert_eq!(app.on_screen(), &Target::Accounts { is_sample: false });
}

#[test]
fn somebody_new_signs_in_over_the_page_with_nothing_else_behind_it() {
    let mut app = App::at_accounts();
    app.ask(Request::AddAccount {
        server: "home".to_owned(),
    });
    let switch = Call::SwitchAccount {
        server: Some("home".to_owned()),
        account: None,
        is_sample: false,
    };
    assert!(app.has_called(&switch));
    assert_eq!(app.on_screen(), &Target::sign_in(Opens::Account, false));
    assert_eq!(app.depth(), 2);
    assert_eq!(app.ended, [1, 2, 3]);
    app.rest();
    app.ask(Request::GoBack);
    assert_eq!(app.on_screen(), &Target::Accounts { is_sample: false });
    // Nobody is signed in now: Back leads to what opens next.
    app.rest();
    app.session.lead = Some(Lead::Login);
    app.ask(Request::GoBack);
    assert_eq!(app.on_screen(), &Target::sign_in(Opens::Login, false));
}

#[test]
fn an_account_whose_login_is_over_signs_in_again() {
    let mut app = App::at_accounts();
    app.ask(Request::SignInAgain {
        account: "one".to_owned(),
    });
    assert_eq!(app.called(), ["switch_account"]);
    assert_eq!(app.on_screen(), &Target::sign_in(Opens::Account, false));

    // On Change account the open one stays open.
    let mut app = at_change_account();
    app.ask(Request::SignInAgain {
        account: "one".to_owned(),
    });
    assert_eq!(app.called(), ["is_open_account"]);
    assert_eq!(app.on_screen(), &Target::sign_in(Opens::Account, false));
    assert_eq!(app.depth(), 2, "Who's watching is not behind it any more");
}

#[test]
fn signing_out_of_an_account() {
    let request = || Request::SignOutAccount {
        account: "two".to_owned(),
        removes_server: true,
    };
    // One that isn't open: the page stays, and hears of it.
    let mut app = App::at_accounts();
    app.ask(request());
    assert_eq!(app.called(), ["sign_out_account"]);
    app.rest();
    app.tell(Event::AccountSignedOut {
        is_done: true,
        was_open: false,
    });
    assert_eq!(app.called(), ["accounts_changed"]);

    // The open one: what opens next.
    let mut app = App::at_accounts();
    app.ask(request());
    app.session.viewer = None;
    app.session.lead = Some(Lead::Login);
    app.tell(Event::AccountSignedOut {
        is_done: true,
        was_open: true,
    });
    assert_eq!(app.on_screen(), &Target::sign_in(Opens::Login, false));

    // The viewer has left the page.
    let mut app = App::at_accounts();
    app.ask(request());
    app.ask(Request::GoBack);
    app.rest();
    app.tell(Event::AccountSignedOut {
        is_done: true,
        was_open: true,
    });
    assert!(app.steps.is_empty() && app.called().is_empty());
}

#[test]
fn removing_a_server() {
    let request = || Request::RemoveServer {
        server: "home".to_owned(),
    };
    let mut app = App::at_accounts();
    app.ask(request());
    assert_eq!(app.called(), ["remove_server", "accounts_changed"]);

    let mut app = App::at_accounts();
    app.session.failing.push("remove_server");
    app.ask(request());
    let failed = Call::AccountsChanged {
        page: app.page(),
        is_done: false,
        is_sample: false,
    };
    assert!(app.has_called(&failed));

    let mut app = App::at_accounts();
    app.session.was_open = true;
    app.session.lead = Some(Lead::Address);
    app.ask(request());
    assert_eq!(app.on_screen(), &Target::sign_in(Opens::Address, false));
    assert_eq!(app.depth(), 1);
}

#[test]
fn a_new_server_is_added_over_the_page() {
    let mut app = App::at_accounts();
    app.ask(Request::AddServer);
    assert!(app.called().is_empty(), "what is open stays open");
    assert_eq!(app.on_screen(), &Target::sign_in(Opens::Address, false));
    assert_eq!(app.depth(), 4);
}

#[test]
fn change_account_can_be_the_first_page_of_all() {
    let mut app = App {
        session: Session {
            lead: Some(Lead::ChangeAccount),
            ..Session::default()
        },
        ..App::default()
    };
    app.tell(Event::Start);
    app.rest();
    let page = app.page();
    assert!(!app.way.visit(page, None).can_go_back);
    app.ask(Request::LeaveApp);
    assert_eq!(app.called(), ["ask_to_leave"]);
    app.tell(Event::LeaveDeclined);
    let entry = RootEntry::Restore;
    assert_eq!(app.steps.last(), Some(&Step::Enter { page, entry }));

    let mut app = at_change_account();
    app.ask(Request::LeaveApp);
    assert_eq!(app.on_screen(), &who_is_watching());
}

// ---- Sign out of the open account

#[test]
fn signing_out_from_settings() {
    let mut app = App::at_home();
    app.over(Over::Settings);
    let page = app.page();
    app.ask(Request::SignOut);
    assert_eq!(app.called(), ["ask_to_sign_out"]);
    app.rest();
    app.tell(Event::SignOutAnswered {
        removes_server: Some(true),
    });
    let sign_out = Call::SignOut {
        removes_server: true,
    };
    let steps = [
        Step::Tell {
            page,
            told: Told::SigningOut,
        },
        Step::Call(sign_out),
    ];
    assert_eq!(app.steps, steps, "the page stops first");
    app.rest();
    // Meanwhile it opens nothing about accounts.
    app.ask(Request::Accounts);
    app.ask(Request::SignOut);
    assert!(app.steps.is_empty());

    app.session.viewer = None;
    app.session.lead = Some(Lead::Login);
    app.tell(Event::SignedOut);
    assert_eq!(app.on_screen(), &Target::sign_in(Opens::Login, false));
    assert_eq!(app.depth(), 1);
}

#[test]
fn signing_out_from_the_shell_and_from_whos_watching() {
    let mut app = App::at_home();
    let shell = app.shell();
    app.shell_asks(Request::SignOut);
    app.rest();
    app.tell(Event::SignOutAnswered {
        removes_server: None,
    });
    assert_eq!(app.told(), [(shell, &Told::Stays)]);
    app.tell(Event::SignOutAnswered {
        removes_server: Some(false),
    });
    app.session.viewer = None;
    app.session.lead = Some(Lead::Login);
    app.tell(Event::SignedOut);
    assert_eq!(app.on_screen(), &Target::sign_in(Opens::Login, false));

    let mut app = at_change_account();
    app.ask(Request::GoBack);
    app.rest();
    app.ask(Request::SignOut);
    assert_eq!(app.called(), ["ask_to_sign_out"]);
    let page = app.page();
    app.tell(Event::SignOutAnswered {
        removes_server: None,
    });
    let entry = RootEntry::Restore;
    assert_eq!(app.steps.last(), Some(&Step::Enter { page, entry }));
}

#[test]
fn whoever_leaves_the_page_meanwhile_stays_where_they_went() {
    let mut app = App::at_home();
    app.over(Over::Settings);
    app.ask(Request::SignOut);
    app.tell(Event::SignOutAnswered {
        removes_server: Some(false),
    });
    app.ask(Request::GoBack);
    app.session.viewer = None;
    app.rest();
    app.tell(Event::SignedOut);
    assert!(app.steps.is_empty());

    // Somebody has signed in by then.
    let mut app = App::at_home();
    app.shell_asks(Request::SignOut);
    app.tell(Event::SignOutAnswered {
        removes_server: Some(false),
    });
    app.session.sign_in(Some("sam"));
    app.rest();
    app.tell(Event::SignedOut);
    assert!(app.steps.is_empty());
}

#[test]
fn a_question_goes_with_its_page() {
    let mut app = App::at_home();
    app.open_title("film");
    app.ask(Request::GoBack);
    assert_eq!(app.steps.first(), Some(&Step::Call(Call::CloseQuestion)));
}
