//! The debug server's own ways: it opens a title, a film, Home, and pages with made-up content.

use super::*;
use crate::sign_in_page::Sample;

fn preview(app: &mut App, preview: Preview) {
    app.tell(Event::DebugPreview { preview });
    app.rest();
}

#[test]
fn a_title_and_a_film_take_the_players_place() {
    let mut app = App::at_home();
    let film = || Event::DebugTitle {
        id: "film".to_owned(),
    };
    app.tell(film());
    assert_eq!(app.depth(), 2);
    app.tell(Event::DebugPlayer);
    app.tell(Event::DebugPlayer);
    assert_eq!(app.depth(), 3);
    app.tell(film());
    assert_eq!(app.depth(), 3);
    assert_eq!(app.on_screen(), &title("film"));
}

#[test]
fn home_opens_anew() {
    let mut app = App::at_home();
    app.open_title("film");
    app.tell(Event::DebugHome);
    assert_eq!(app.on_screen(), &Target::Shell);
    assert_eq!(app.depth(), 1);
    assert_eq!(app.ended, [1, 2, 3]);
}

#[test]
fn made_up_profiles_stay_under_their_forms() {
    let mut app = App::at_home();
    preview(&mut app, Preview::ProfilePicture);
    assert_eq!(app.depth(), 4);
    assert!(app.on_screen().is_sample());
    app.ask(Request::GoBack);
    app.rest();
    app.ask(Request::GoBack);
    app.rest();
    assert!(matches!(app.on_screen(), Target::Profiles { .. }));
    // What is made up is never opened or saved.
    app.ask(Request::OpenProfile {
        profile: sam(),
        proof: None,
    });
    assert!(app.called().is_empty());
    app.ask(Request::EditProfile { profile: None });
    assert!(app.on_screen().is_sample());
    app.rest();
    app.ask(Request::GoBack);
    app.rest();
    app.ask(Request::LeaveProfiles);
    assert_eq!(app.on_screen(), &Target::Shell);
    assert!(app.called().is_empty(), "the session never heard of it");
}

#[test]
fn a_preview_takes_the_place_of_another_one() {
    let mut app = App::at_home();
    preview(&mut app, Preview::EditProfile);
    let opens_pad = true;
    preview(&mut app, Preview::Profiles { opens_pad });
    assert_eq!(app.depth(), 2);
    app.tell(Event::DebugClosePreviews);
    assert_eq!(app.on_screen(), &Target::Shell);
    app.rest();
    app.tell(Event::DebugClosePreviews);
    assert!(app.steps.is_empty());
}

#[test]
fn made_up_profiles_with_nothing_behind_them_stay() {
    let mut app = App::default();
    app.session.sign_in(Some("sam"));
    preview(&mut app, Preview::Profiles { opens_pad: false });
    let page = app.page();
    app.ask(Request::LeaveProfiles);
    assert_eq!(app.told(), [(page, &Told::Stays)]);
}

#[test]
fn made_up_accounts_change_only_themselves() {
    let mut app = App::at_home();
    preview(&mut app, Preview::Accounts);
    app.ask(Request::OpenAccount {
        account: "two".to_owned(),
    });
    let switch = Call::SwitchAccount {
        server: None,
        account: Some("two".to_owned()),
        is_sample: true,
    };
    assert!(app.has_called(&switch));
    assert_eq!(app.called(), ["switch_account", "accounts_changed"]);
    app.rest();
    app.ask(Request::AddAccount {
        server: "home".to_owned(),
    });
    let sign_in = |sample| Target::SignIn {
        opens: Opens::Address,
        chooses: false,
        sample: Some(sample),
    };
    assert_eq!(app.on_screen(), &sign_in(Sample::Code));
    app.rest();
    app.ask(Request::GoBack);
    app.rest();
    app.ask(Request::AddServer);
    assert_eq!(app.on_screen(), &sign_in(Sample::Address));
    app.rest();
    app.ask(Request::UseServer {
        address: "https://home".to_owned(),
        new: Some(crate::host::NewServer::default()),
        allows_http: false,
    });
    assert_eq!(app.called(), ["save_server", "server_ready"]);
    app.rest();
    app.ask(Request::SignedIn { ticket: 1 });
    assert!(app.called().is_empty());
    app.ask(Request::GoBack);
    app.rest();
    app.ask(Request::GoBack);
    assert_eq!(app.on_screen(), &Target::Shell);

    // Change account opens every saved one the same way.
    let mut app = App::at_home();
    preview(&mut app, Preview::ChangeAccount);
    app.ask(Request::SignInAgain {
        account: "two".to_owned(),
    });
    let calls = ["is_open_account", "switch_account", "accounts_changed"];
    assert_eq!(app.called(), calls);
}

#[test]
fn change_account_can_be_told_that_it_went_wrong() {
    let mut app = App::at_home();
    app.tell(Event::DebugFailAccountChange);
    assert!(app.called().is_empty(), "nobody asked for another account");
    preview(&mut app, Preview::ChangeAccount);
    app.tell(Event::DebugFailAccountChange);
    let told = Call::AccountsChanged {
        page: app.page(),
        is_done: false,
        is_sample: true,
    };
    assert!(app.has_called(&told));
}

#[test]
fn the_shell_shows_made_up_requests() {
    let mut app = App::at_home();
    let shell = app.shell();
    app.tell(Event::DebugPreview {
        preview: Preview::Requests,
    });
    assert_eq!(app.told(), [(shell, &Told::ShowRequestsSample)]);
}

#[test]
fn the_shell_shows_a_made_up_search() {
    let mut app = App::at_home();
    let shell = app.shell();
    let sample = crate::search_page::Sample::People;
    app.tell(Event::DebugPreview {
        preview: Preview::Search(sample),
    });
    assert_eq!(app.told(), [(shell, &Told::ShowSearchSample(sample))]);
}
