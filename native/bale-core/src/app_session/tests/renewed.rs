//! Where a renewed login is saved: for the account that asked, or nowhere.

use std::sync::atomic::{AtomicBool, Ordering};

use super::*;
use crate::account_calls::profiles;
use crate::api::Stop;

/// Alex is open and sam is saved too. Every login ended, and the server renews one once the gate is open.
struct Late {
    app: App,
    server: TestServer,
    gate: Gate,
    alex: SavedAccount,
    sam: SavedAccount,
}

fn late() -> Late {
    let gate = Gate::default();
    let held = gate.clone();
    let server = TestServer::start(move |request| {
        if is_renewal(request) {
            held.wait();
            return renewed(&refresh_token_of(request));
        }
        json(r#"{"items":[]}"#)
    });
    let app = app();
    app.uses(&server);
    let (sam, alex) = (app.add("sam"), app.add("alex"));
    Late {
        app,
        server,
        gate,
        alex,
        sam,
    }
}

impl Late {
    /// The server renews alex's login, and `meanwhile` happens before its answer arrives.
    fn renews(&self, meanwhile: impl FnOnce(&App)) -> Arc<ApiSession> {
        let ends = |account: &mut SavedAccount| {
            account.access_token_expires_at = moment::text(1_000_000_000_000);
        };
        let list = &self.app.session.list;
        list.update_account(&self.alex.id, ends).unwrap();
        let client = self.app.open(&self.alex);
        std::thread::scope(|threads| {
            let asking = threads.spawn(|| client.with_login(&Stop::default(), profiles::list));
            wait_until("the renewal", || self.server.count(is_renewal) == 1);
            meanwhile(&self.app);
            self.gate.open();
            let _ = asking.join().unwrap();
        });
        client
    }
}

fn new_login_of(name: &str) -> [Option<String>; 3] {
    [some("new"), some(&format!("{name} refresh 2")), None]
}

#[test]
fn the_open_accounts_login_is_saved_before_the_request_goes_on() {
    let late = late();
    let client = late.renews(|_| {});
    assert_eq!(late.app.stored(&late.alex), new_login_of("alex"));
    let ends = late
        .app
        .account(&late.alex.id)
        .unwrap()
        .access_token_expires_at;
    let ends = moment::milliseconds(&ends.unwrap());
    // The list keeps the same moment as the client, to the millisecond.
    assert_eq!(ends, sign_in(&client).known().expires_at);
    let paths = asked(&late.server);
    assert_eq!(paths[0].0, "auth/refresh");
    assert_eq!(paths[1], ("profiles".into(), some("new")));
}

#[test]
fn a_login_is_in_the_vault_when_the_first_request_is_sent_with_it() {
    let app = app();
    let vault = app.vault.clone();
    let key = Arc::<OnceLock<String>>::default();
    let of_alex = key.clone();
    let server = TestServer::start(move |request| {
        if is_renewal(request) {
            return renewed(&refresh_token_of(request));
        }
        let stored = vault.read(names::REFRESH_TOKEN, of_alex.get().unwrap());
        assert_eq!(stored, some("alex refresh 2"));
        json(r#"{"items":[]}"#)
    });
    app.uses(&server);
    let alex = app.add("alex");
    key.set(alex.credential_key.clone()).unwrap();
    let ends = |account: &mut SavedAccount| {
        account.access_token_expires_at = None;
    };
    app.session.list.update_account(&alex.id, ends).unwrap();
    let client = app.client();
    let answer = client.with_login(&Stop::default(), profiles::list);
    assert!(answer.is_ok());
}

#[test]
fn a_renewal_that_returns_after_another_account_opened_is_saved_for_its_own() {
    let late = late();
    late.renews(|app| {
        app.open(&late.sam);
    });
    assert_eq!(late.app.stored(&late.alex), new_login_of("alex"));
    // Never for the open one.
    let sam = [some("sam access"), some("sam refresh"), None];
    assert_eq!(late.app.stored(&late.sam), sam);
    let open = late.app.session.sign_in().unwrap().kept().unwrap();
    assert_eq!(open.refresh_token, "sam refresh");
    // The account opens again without signing in.
    let again = late.app.open(&late.alex);
    assert_eq!(held(&again), Some((some("new"), "alex refresh 2".into())));
}

#[test]
fn a_sign_out_that_overtakes_the_renewal_leaves_nothing_behind() {
    let late = late();
    late.renews(|app| {
        let _ = app.session.sign_out(false).unwrap();
    });
    assert_eq!(late.app.stored(&late.alex), [None, None, None]);
    assert_eq!(late.app.account(&late.alex.id), None);
}

#[test]
fn a_sign_out_from_another_account_overtakes_it_as_well() {
    let late = late();
    late.renews(|app| {
        app.open(&late.sam);
        let _ = app.session.sign_out_account(&late.alex.id, false).unwrap();
    });
    assert_eq!(late.app.stored(&late.alex), [None, None, None]);
}

#[test]
fn a_renewal_never_replaces_a_login_that_is_newer_or_over() {
    let newer = late();
    newer.renews(|app| {
        app.open(&newer.sam);
        let key = &newer.alex.credential_key;
        app.vault.put(names::REFRESH_TOKEN, key, "newer refresh");
    });
    let stored = newer.app.stored(&newer.alex);
    assert_eq!(stored[1], some("newer refresh"));

    let over = late();
    over.renews(|app| {
        app.open(&over.sam);
        app.session.list.mark_needs_sign_in(&over.alex.id).unwrap();
    });
    assert_eq!(over.app.stored(&over.alex)[1], some("alex refresh"));
    assert!(over.app.account(&over.alex.id).unwrap().needs_sign_in);
}

#[test]
fn the_same_account_opened_again_goes_on_with_the_new_login() {
    let late = late();
    late.renews(|app| {
        app.open(&late.sam);
        app.open(&late.alex);
    });
    let open = late.app.session.sign_in().unwrap().kept().unwrap();
    assert_eq!(open.refresh_token, "alex refresh 2");
    assert_eq!(late.app.stored(&late.alex), new_login_of("alex"));
}

/// Shows the sign-in page, which takes a moment, and notes whether the request had failed by then.
struct SignInPage {
    session: Weak<AppSession>,
    has_failed: Arc<AtomicBool>,
    noted: Arc<Mutex<Vec<Noted>>>,
}

/// Whether the request had failed by then, and what came of the login.
type Noted = (bool, Result<bool, SessionError>);

impl Listener for SignInPage {
    fn heard(&self, _news: News) {}

    fn login_over(&self, sign_in: &Arc<SignIn>) {
        std::thread::sleep(Duration::from_millis(50));
        let has_failed = self.has_failed.load(Ordering::Acquire);
        let expired = self.session.upgrade().unwrap().expire(sign_in);
        lock(&self.noted).push((has_failed, expired));
    }
}

#[test]
fn a_login_that_is_over_is_shown_before_the_request_fails_and_the_account_stays_saved() {
    let app = app();
    let server = TestServer::start(|_| Reply::status(401));
    app.uses(&server);
    let alex = app.add("alex");
    let (has_failed, noted) = <(Arc<AtomicBool>, Arc<Mutex<Vec<_>>>)>::default();
    app.session.listen(Box::new(SignInPage {
        session: Arc::downgrade(&app.session),
        has_failed: has_failed.clone(),
        noted: noted.clone(),
    }));
    let client = app.client();
    std::thread::scope(|threads| {
        for _ in 0..2 {
            threads.spawn(|| {
                assert!(client.with_login(&Stop::default(), profiles::list).is_err());
                has_failed.store(true, Ordering::Release);
            });
        }
    });
    // Once, however many requests waited.
    assert_eq!(*lock(&noted), [(false, Ok(true))]);
    let saved = app.account(&alex.id).unwrap();
    assert!(saved.needs_sign_in);
    assert_eq!(app.stored(&alex), [None, None, None]);
    // Whoever signs in again does so with the client that is still there.
    assert!(Arc::ptr_eq(&app.session.client().unwrap(), &client));
}
