//! What the app opens on, and with which login.

use super::*;
use crate::app_session::start::{Opens, Remembered};

fn silent() -> TestServer {
    TestServer::start(|_| Reply::status(503))
}

impl App {
    fn opens_last_profile(&self) {
        let name = names::OPEN_PROFILE_AUTOMATICALLY.of("");
        self.settings.put(&name, Value::YesNo(true));
    }

    fn remember(&self, account: &SavedAccount, profile: &str) {
        let list = &self.session.list;
        list.update_account(&account.id, |account| {
            account.profile_id = some(profile);
            account.profile_name = some("One");
        })
        .unwrap();
        let key = &account.credential_key;
        self.vault.put(names::PROFILE_PROOF, key, "proof");
    }
}

#[test]
fn without_a_server_its_address_is_asked_for() {
    assert_eq!(app().session.open_page(), Ok(Opens::Address));
}

#[test]
fn without_a_login_somebody_signs_in() {
    let (app, server) = (app(), silent());
    app.uses(&server);
    assert_eq!(app.session.open_page(), Ok(Opens::Login));
    let alex = app.add("alex");
    app.vault.forget(names::REFRESH_TOKEN, &alex.credential_key);
    assert_eq!(app.session.open_page(), Ok(Opens::Login));
}

#[test]
fn one_account_opens_and_its_picker_waits_unless_the_viewer_chose_otherwise() {
    let (app, server) = (app(), silent());
    let address = app.uses(&server);
    let alex = app.add("alex");
    app.remember(&alex, "p1");
    let opens = Opens::Account {
        server: address.clone(),
        profile: None,
    };
    assert_eq!(app.session.open_page(), Ok(opens));
    // The proof stays in the vault until its profile opens.
    let kept = sign_in(&app.client()).kept().unwrap();
    assert_eq!(kept.proof, None);

    app.opens_last_profile();
    let opens = Opens::Account {
        server: address,
        profile: Some(Remembered {
            name: some("One"),
            picture: None,
        }),
    };
    assert_eq!(app.session.open_page(), Ok(opens));
    let client = app.client();
    assert_eq!(sign_in(&client).known().profile, some("p1"));
    assert_eq!(sign_in(&client).kept().unwrap().proof, some("proof"));
}

#[test]
fn a_viewer_who_is_asked_every_time_chooses_the_account_at_the_start_only() {
    let (app, server) = (app(), silent());
    app.uses(&server);
    app.add("sam");
    app.add("alex");
    assert_eq!(app.session.open_page(), Ok(Opens::ChangeAccount));
    let next = app.session.open_page();
    assert!(matches!(next, Ok(Opens::Account { .. })));
}

#[test]
fn with_the_last_profile_the_start_asks_for_no_account() {
    let (app, server) = (app(), silent());
    app.uses(&server);
    app.add("sam");
    app.add("alex");
    app.opens_last_profile();
    let opens = app.session.open_page();
    assert!(matches!(opens, Ok(Opens::Account { .. })));
}

#[test]
fn a_login_is_kept_and_not_sent_before_the_viewer_agreed_to_http() {
    let app = app();
    let list = &app.session.list;
    list.add_and_activate("http://192.0.2.1", None, None)
        .unwrap();
    let alex = app.add("alex");
    assert_eq!(app.session.open_page(), Ok(Opens::Login));
    assert_eq!(app.stored(&alex)[1], some("alex refresh"));
    assert_eq!(app.session.open_saved("http://192.0.2.1"), Ok(None));
    list.approve_http("http://192.0.2.1").unwrap();
    let opens = app.session.open_saved("http://192.0.2.1").unwrap();
    assert!(matches!(opens, Some(Opens::Account { .. })));
}

#[test]
fn an_account_that_has_to_sign_in_again_is_not_opened() {
    let (app, server) = (app(), silent());
    app.uses(&server);
    let sam = app.add("sam");
    app.opens_last_profile();
    app.session.list.mark_needs_sign_in(&sam.id).unwrap();
    assert_eq!(app.session.open_page(), Ok(Opens::Login));
    // Another one has a session: the viewer chooses.
    app.add("alex");
    let id = Some(sam.id.clone());
    let list = &app.session.list;
    list.activate_account(&sam.server_id, id).unwrap();
    assert_eq!(app.session.open_page(), Ok(Opens::ChangeAccount));
}

#[test]
fn a_prepared_login_is_only_for_its_own_server() {
    let (app, server) = (app(), silent());
    let address = app.uses(&server);
    app.add("alex");
    app.session.open_saved(&address).unwrap();
    let other = ApiSession::of_viewer("https://other.example.com".into(), Vec::new());
    app.session
        .connect("https://other.example.com", sign_in(&other))
        .unwrap();
    assert!(held(&other).is_none());
}

#[test]
fn a_prepared_login_is_only_for_its_own_account() {
    let (app, server) = (app(), silent());
    let address = app.uses(&server);
    let sam = app.add("sam");
    let alex = app.add("alex");
    for next in [None, Some(sam.id.clone())] {
        let id = Some(alex.id.clone());
        let list = &app.session.list;
        list.activate_account(&alex.server_id, id).unwrap();
        app.session.open_saved(&address).unwrap();
        (app.session)
            .switch_account(&alex.server_id, next, &Shown::default())
            .unwrap();
        let client = ApiSession::of_viewer(address.clone(), Vec::new());
        app.session.connect(&address, sign_in(&client)).unwrap();
        assert!(held(&client).is_none());
    }
}
