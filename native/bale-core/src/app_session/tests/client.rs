//! The open client: whose it is, and what of it is saved when.

use super::*;
use crate::account_calls::session::{Account, Tokens};
use crate::api::{ApiError, Stop};
use crate::app_session::handover::{self, Login};
use crate::http_request::Failure;

fn silent() -> TestServer {
    TestServer::start(|_| Reply::status(503))
}

#[test]
fn no_client_is_made_for_http_before_the_viewer_agreed() {
    let app = app();
    let refused = app.session.connect("http://192.0.2.1");
    assert!(matches!(refused, Err(SessionError::List(_))));
    assert!(app.session.sign_in().is_none());
}

#[test]
fn a_saved_login_is_opened_without_asking_the_server() {
    let (app, server) = (app(), silent());
    app.uses(&server);
    let alex = app.add("alex");
    let client = app.client();
    assert_eq!(
        held(&client),
        Some((some("alex access"), "alex refresh".into()))
    );
    let known = sign_in(&client).known();
    assert_eq!(known.expires_at, Some(4_000_000_000_000));
    assert_eq!(known.profile, None);
    assert_eq!(asked(&server), []);
    let kept = sign_in(&client).kept().unwrap();
    assert_eq!(kept.kept_as, Some(alex.credential_key));
}

#[test]
fn a_profile_that_is_opened_is_saved_with_its_proof() {
    let (app, server) = (app(), silent());
    app.uses(&server);
    let alex = app.add("alex");
    let client = app.client();
    (app.session)
        .open_profile("p1", some("proof"), shown("One"))
        .unwrap();
    let saved = app.account(&alex.id).unwrap();
    assert_eq!(saved.profile_id, some("p1"));
    assert_eq!(saved.profile_name, some("One"));
    assert_eq!(
        saved.profile_avatar,
        some("https://example.com/picture.png")
    );
    assert_eq!(saved.username, some("alex"));
    let all = [some("alex access"), some("alex refresh"), some("proof")];
    assert_eq!(app.stored(&alex), all);

    // Who's watching has no profile: the last pick stays, but its proof doesn't.
    sign_in(&client).use_profile(None, None);
    app.session.persist().unwrap();
    assert_eq!(app.account(&alex.id).unwrap().profile_name, some("One"));
    assert_eq!(app.stored(&alex)[2], None);
}

#[test]
fn who_switches_the_profile_leaves_no_pick_and_no_proof() {
    let (app, server) = (app(), silent());
    app.uses(&server);
    let alex = app.add("alex");
    app.client();
    (app.session)
        .open_profile("p1", some("proof"), shown("One"))
        .unwrap();
    app.session.clear_profile().unwrap();
    let saved = app.account(&alex.id).unwrap();
    let pick = (saved.profile_id, saved.profile_name, saved.profile_avatar);
    assert_eq!(pick, (None, None, None));
    assert_eq!(app.stored(&alex)[2], None);
    assert_eq!(app.stored(&alex)[1], some("alex refresh"));
}

#[test]
fn only_the_deleted_profile_is_forgotten() {
    let (app, server) = (app(), silent());
    app.uses(&server);
    let alex = app.add("alex");
    app.client();
    (app.session)
        .open_profile("p1", None, shown("One"))
        .unwrap();
    app.session.forget_profile(Some("p2")).unwrap();
    assert_eq!(app.account(&alex.id).unwrap().profile_id, some("p1"));
    app.session.forget_profile(Some("p1")).unwrap();
    assert_eq!(app.account(&alex.id).unwrap().profile_id, None);
}

#[test]
fn another_account_opens_after_the_one_before_was_saved() {
    let (app, server) = (app(), silent());
    app.uses(&server);
    let sam = app.add("sam");
    let alex = app.add("alex");
    let client = app.client();
    sign_in(&client).use_profile(some("p1"), some("proof"));
    let id = Some(sam.id.clone());
    app.session.switch_account(&sam.server_id, id).unwrap();
    assert_eq!(app.account(&alex.id).unwrap().profile_id, some("p1"));
    assert_eq!(app.stored(&alex)[2], some("proof"));
    assert!(app.session.sign_in().is_none());
    // From here on the old client's login is nobody's: nothing of it is saved for the one that is open now.
    sign_in(&client).use_profile(some("p2"), None);
    app.session.persist().unwrap();
    assert_eq!(app.account(&alex.id).unwrap().profile_id, some("p1"));
    let next = app.client();
    assert_eq!(
        held(&next),
        Some((some("sam access"), "sam refresh".into()))
    );
    assert_eq!(app.account(&sam.id).unwrap().profile_id, None);
}

#[test]
fn a_client_that_is_let_go_forgets_its_accounts_profiles() {
    let (app, server) = (app(), silent());
    app.uses(&server);
    app.add("alex");
    let client = app.client();
    let household = &client.memory.household;
    household.become_sample();
    assert!(!household.members().all.is_empty() && household.is_managed());
    app.session.disconnect();
    assert!(household.members().all.is_empty() && !household.is_managed());
}

#[test]
fn a_new_server_is_opened_by_nobody_yet() {
    let (app, server) = (app(), silent());
    app.uses(&server);
    app.add("alex");
    app.client();
    let other = "https://other.example.com";
    let is_open = app
        .session
        .activate_server(other, some("Other"), some("srv"));
    assert_eq!(is_open, Ok(false));
    assert!(app.session.sign_in().is_none());
    let state = app.session.list.state();
    assert_eq!(
        active(&state).map(|server| server.url.as_str()),
        Some(other)
    );
    let known = to_base_url(&server.base);
    let is_open = app.session.activate_server(&known, None, None);
    assert_eq!(is_open, Ok(true));
}

fn new_login(address: &str) -> Login {
    Login {
        address: address.into(),
        tokens: Tokens {
            access_token: some("fresh"),
            refresh_token: some("fresh refresh"),
            expires_in: Some(3600),
            user: Some(Account {
                id: some("u-sam"),
                username: some("sam"),
                role: None,
            }),
        },
        profile: some("p9"),
        proof: some("proof"),
    }
}

#[test]
fn whoever_signs_in_is_saved_with_a_login_of_their_own() {
    let (app, server) = (app(), silent());
    let address = app.uses(&server);
    let client = app.client();
    let ticket = handover::give(new_login(&address));
    app.session.keep_sign_in(ticket).unwrap();
    let state = app.session.list.state();
    let sam = open_account(&state).unwrap().clone();
    assert_eq!(sam.username, some("sam"));
    assert_eq!(sam.server_user_id, some("u-sam"));
    assert_eq!(sam.profile_id, some("p9"));
    assert_eq!(
        app.stored(&sam),
        [some("fresh"), some("fresh refresh"), some("proof")]
    );
    assert_eq!(
        sign_in(&client).kept().unwrap().kept_as,
        Some(sam.credential_key.clone())
    );
    // The player's journal knows the login by this.
    let login = names::PLAYBACK_LOGIN.of(&sam.server_scope());
    assert!(app.session.stores.settings.text(&login).unwrap().is_some());
    // The ticket was good once.
    assert_eq!(app.session.keep_sign_in(ticket), Err(SessionError::NotOpen));
}

#[test]
fn a_login_for_another_server_than_the_open_one_is_kept_by_nobody() {
    let (app, server) = (app(), silent());
    let address = app.uses(&server);
    let client = app.client();
    let other = handover::give(new_login("https://other.example.com"));
    assert_eq!(app.session.keep_sign_in(other), Err(SessionError::NotOpen));
    // Its client is still there, but the app works with another server by now.
    let list = &app.session.list;
    list.add_and_activate("https://other.example.com", None, None)
        .unwrap();
    let late = handover::give(new_login(&address));
    assert_eq!(app.session.keep_sign_in(late), Err(SessionError::NotOpen));
    assert!(app.session.list.state().accounts.is_empty());
    assert!(!sign_in(&client).known().is_signed_in);
}

#[test]
fn an_older_ticket_is_worth_nothing() {
    let old = handover::give(new_login("https://example.com"));
    let new = handover::give(new_login("https://example.com"));
    assert!(handover::take(old).is_none());
    assert!(handover::take(new).is_some());
}

#[test]
fn the_accounts_name_is_learnt_once_and_never_lost() {
    let (app, server) = (app(), silent());
    app.uses(&server);
    let alex = app.add("alex");
    app.session.learn_username(Some("Alexandra")).unwrap();
    assert_eq!(app.account(&alex.id).unwrap().username, some("Alexandra"));
    let state = app.session.list.state();
    for nothing_new in [None, Some(" "), Some("Alexandra")] {
        app.session.learn_username(nothing_new).unwrap();
    }
    assert!(Arc::ptr_eq(&app.session.list.state(), &state));
}

/// Counts the accounts at every change of the list.
struct Accounts(Arc<Mutex<Vec<usize>>>, Weak<AppSession>);

impl Listener for Accounts {
    fn heard(&self, news: News) {
        if news == News::List {
            let state = self.1.upgrade().unwrap().list.state();
            lock(&self.0).push(state.accounts.len());
        }
    }

    fn login_over(&self, _sign_in: &Arc<SignIn>) {}
}

#[test]
fn every_change_of_the_list_is_told_once_it_can_be_read() {
    let (app, server) = (app(), silent());
    app.uses(&server);
    let seen = Arc::<Mutex<Vec<usize>>>::default();
    let accounts = Accounts(seen.clone(), Arc::downgrade(&app.session));
    app.session.listen(Box::new(accounts));
    let sam = (app.session.list)
        .adopt_sign_in(some("u-sam"), some("sam"))
        .unwrap();
    let _ = app.session.sign_out_account(&sam.id, false).unwrap();
    assert_eq!(*lock(&seen), [1, 0]);
}

#[test]
fn a_number_of_profiles_counts_only_from_the_open_client() {
    let (app, server) = (app(), silent());
    app.uses(&server);
    let sam = app.add("sam");
    let alex = app.add("alex");
    let old = app.client();
    app.session.record_profile_count(sign_in(&old), 3).unwrap();
    assert_eq!(app.account(&alex.id).unwrap().profile_count, Some(3));
    app.open(&sam);
    app.session.record_profile_count(sign_in(&old), 7).unwrap();
    assert_eq!(app.account(&alex.id).unwrap().profile_count, Some(3));
    assert_eq!(app.account(&sam.id).unwrap().profile_count, None);
}

const INFO: &str = r#"{"server_version":"abc123+dirty","api_major":2,"contract_digest":"d",
    "links":{"openapi":"o","capabilities":"c"}}"#;

#[test]
fn a_pages_call_without_an_answer_has_the_server_looked_at_at_once() {
    let app = app();
    let server = TestServer::start(|_| json(INFO));
    app.uses(&server);
    app.add("alex");
    let client = app.client();
    // The version, and that it is there.
    app.session.set_on_screen(true);
    wait_until("the first look", || server.requests().len() == 2);
    let call = |error: fn() -> ApiError| {
        let answer = client.with_login(&Stop::default(), |_| Err::<(), _>(error()));
        assert!(answer.is_err());
    };
    call(|| ApiError::Unreadable);
    call(|| ApiError::Stopped);
    call(|| ApiError::NoAnswer(Failure::Lost));
    wait_until("the second look", || server.requests().len() == 3);
    std::thread::sleep(std::time::Duration::from_millis(50));
    assert_eq!(server.requests().len(), 3);
}

#[test]
fn the_server_is_looked_at_only_while_the_app_is_on_screen() {
    let app = app();
    let server = TestServer::start(|_| json(INFO));
    app.uses(&server);
    app.add("alex");
    let hears = Hears::default();
    app.session.listen(Box::new(hears.clone()));
    app.client();
    let version = || app.session.known().server_version;
    wait_until("the version", || version().is_some());
    assert_eq!(version(), some("abc123+dirty"));
    let told_version = || lock(&hears.news).contains(&News::ServerVersion);
    wait_until("the news of the version", told_version);
    assert_eq!(server.requests().len(), 1);
    app.session.set_on_screen(true);
    wait_until("the question", || server.requests().len() == 2);
    wait_until("the news", || {
        lock(&hears.news).contains(&News::Reachability { is_back: true })
    });
    assert!(!app.session.known().is_unreachable);
    for request in server.requests() {
        assert_eq!(request.path(), "/api/v2/system/info");
        assert_eq!(bearer(&request), None);
        let headers = request.headers.iter();
        let mut caching = headers.filter(|(name, _)| name.eq_ignore_ascii_case("Cache-Control"));
        assert_eq!(caching.next().unwrap().1, "no-store, no-cache");
    }
}

#[test]
fn a_server_that_is_gone_is_shown_until_another_one_is_opened() {
    let (app, server) = (app(), silent());
    app.uses(&server);
    let alex = app.add("alex");
    app.client();
    app.session.set_on_screen(true);
    wait_until("no answer", || app.session.known().is_unreachable);
    app.session.switch_account(&alex.server_id, None).unwrap();
    assert!(!app.session.known().is_unreachable);
    app.session.set_on_screen(false);
}
