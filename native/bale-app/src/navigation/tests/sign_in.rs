//! Sign-in: a server, and a login.

use super::*;
use crate::host::NewServer;

fn use_server(is_new: bool) -> Request {
    Request::UseServer {
        address: "https://home".to_owned(),
        new: is_new.then(NewServer::default),
        allows_http: false,
    }
}

#[test]
fn a_new_server_is_saved_and_asks_to_sign_in() {
    let mut app = App::at_accounts();
    app.ask(Request::AddServer);
    app.rest();
    app.ask(use_server(true));
    assert_eq!(app.called(), ["save_server", "open_saved", "server_ready"]);
    let ready = Call::ServerReady {
        page: app.page(),
        address: "https://home".to_owned(),
        can_go_back: false,
        is_sample: false,
    };
    assert!(app.has_called(&ready), "the old server's pages are gone");
    assert_eq!(app.depth(), 1);
    assert_eq!(app.ended, [1, 2, 3, 4]);
}

#[test]
fn a_server_with_a_saved_login_goes_on_with_it() {
    let mut app = App::at_accounts();
    app.ask(Request::AddServer);
    app.rest();
    app.session.has_saved_login = true;
    app.session.automatic = None;
    app.ask(use_server(false));
    assert_eq!(app.on_screen(), &who_is_watching());
    assert_eq!(app.depth(), 1);
}

#[test]
fn a_login_that_is_over_is_not_taken_again() {
    let mut app = App::at_home();
    app.tell(Event::LoginOver);
    app.rest();
    app.session.has_saved_login = true;
    app.ask(use_server(false));
    assert_eq!(app.called(), ["server_ready"]);
    // Another server is another matter.
    app.rest();
    app.ask(use_server(true));
    assert_eq!(app.on_screen(), &Target::Shell);
}

#[test]
fn consent_is_kept_before_the_server_is_saved() {
    let mut app = App::at_address();
    app.ask(Request::UseServer {
        address: "http://home".to_owned(),
        new: Some(NewServer::default()),
        allows_http: true,
    });
    let calls = ["approve_http", "save_server", "open_saved", "server_ready"];
    assert_eq!(app.called(), calls);
}

#[test]
fn a_server_that_cant_be_used_is_refused_on_the_page() {
    for failing in ["approve_http", "save_server", "open_saved", "server_ready"] {
        let mut app = App::at_address();
        app.session.failing.push(failing);
        app.ask(Request::UseServer {
            address: "http://home".to_owned(),
            new: Some(NewServer::default()),
            allows_http: true,
        });
        let page = app.page();
        assert_eq!(app.told(), [(page, &Told::ServerRefused)], "{failing}");
        assert_eq!(app.called().last().unwrap(), failing);
    }
}

#[test]
fn a_kept_login_opens_bale() {
    let mut app = App::at_address();
    app.session.sign_in(None);
    app.session.automatic = None;
    let page = app.page();
    app.ask(Request::SignedIn { ticket: 7 });
    assert!(app.has_called(&Call::KeepLogin { ticket: 7 }));
    assert_eq!(app.told(), [(page, &Told::SignInKept { is_kept: true })]);
    assert_eq!(app.on_screen(), &who_is_watching());

    let mut app = App::at_address();
    app.session.failing.push("keep_login");
    app.ask(Request::SignedIn { ticket: 7 });
    let page = app.page();
    assert_eq!(app.told(), [(page, &Told::SignInKept { is_kept: false })]);
    assert_eq!(app.called(), ["keep_login"]);
}
