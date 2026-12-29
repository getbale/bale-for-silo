//! Who leaves, and in which order: what is written, let go, forgotten and sent.

use std::io;
use std::sync::atomic::{AtomicBool, Ordering};

use super::*;

/// What happened, in its order, and whether the app still had a client by then.
#[derive(Clone, Default)]
struct Diary {
    entries: Arc<Mutex<Vec<(&'static str, bool)>>>,
    session: Arc<OnceLock<Weak<AppSession>>>,
    /// The list can't be written any more.
    is_full: Arc<AtomicBool>,
}

impl Diary {
    fn note(&self, what: &'static str) {
        let session = self.session.get().and_then(Weak::upgrade);
        let has_client = session.is_some_and(|session| session.sign_in().is_some());
        lock(&self.entries).push((what, has_client));
    }

    /// What was noted since the last time.
    fn take(&self) -> Vec<(&'static str, bool)> {
        std::mem::take(&mut lock(&self.entries))
    }
}

struct Paper(InMemory, Diary);

impl Place for Paper {
    fn read(&self) -> io::Result<Option<String>> {
        self.0.read()
    }

    fn write(&self, text: &str) -> io::Result<()> {
        if self.1.is_full.load(Ordering::Relaxed) {
            return Err(io::ErrorKind::StorageFull.into());
        }
        self.0.write(text)?;
        self.1.note("the list is written");
        Ok(())
    }
}

struct Vault(MemorySecrets, Diary);

impl Secrets for Vault {
    fn has(&self, resource: &str, key: &str) -> bool {
        self.0.has(resource, key)
    }

    fn read(&self, resource: &str, key: &str) -> Option<String> {
        self.0.read(resource, key)
    }

    fn resources(&self) -> Result<Vec<String>, StoreError> {
        self.0.resources()
    }

    fn write(&self, resource: &str, key: &str, secret: &str) -> Result<(), StoreError> {
        self.0.write(resource, key, secret)
    }

    fn forget(&self, resource: &str, key: &str) {
        self.0.forget(resource, key);
        if resource == names::REFRESH_TOKEN {
            self.1.note("a login is forgotten");
        }
    }
}

struct Home {
    app: App,
    diary: Diary,
    server: TestServer,
    sam: SavedAccount,
    alex: SavedAccount,
    client: Arc<ApiSession>,
}

/// Sam and alex are saved, and alex is open.
fn home() -> Home {
    let (diary, vault) = (Diary::default(), MemorySecrets::default());
    let place = Paper(InMemory::default(), diary.clone());
    let secrets = Vault(vault.clone(), diary.clone());
    let app = app_with(Box::new(place), Box::new(secrets), vault);
    let _ = diary.session.set(Arc::downgrade(&app.session));
    let of_server = diary.clone();
    let server = TestServer::start(move |request| {
        if request.path().ends_with("/auth/logout") {
            of_server.note("the server hears of it");
            return Reply::status(204);
        }
        if is_renewal(request) {
            return renewed(&refresh_token_of(request));
        }
        Reply::status(503)
    });
    app.uses(&server);
    let sam = app.add("sam");
    let alex = app.add("alex");
    let client = app.client();
    diary.take();
    Home {
        app,
        diary,
        server,
        sam,
        alex,
        client,
    }
}

const NOTHING: [Option<String>; 3] = [None, None, None];

/// The end of a saved session. Nobody knows until when its access token lasts, so it is renewed first.
fn ended_session() -> [(String, Option<String>); 2] {
    [
        ("auth/refresh".into(), None),
        ("auth/logout".into(), some("new")),
    ]
}

#[test]
fn an_account_that_is_not_open_leaves_the_list_then_the_vault_then_the_server() {
    let home = home();
    let session = &home.app.session;
    let left = session.sign_out_account(&home.sam.id, false).unwrap();
    assert_eq!(
        (left.accounts, left.was_active, left.ends_client()),
        (1, false, false)
    );
    assert_eq!(asked(&home.server), []);
    assert_eq!(session.tell_servers(left), 0);
    let order = [
        ("the list is written", true),
        ("a login is forgotten", true),
        ("the server hears of it", true),
    ];
    assert_eq!(home.diary.take(), order);
    assert_eq!(asked(&home.server), ended_session());
    assert_eq!(home.app.stored(&home.sam), NOTHING);
    // Whoever is open notices nothing.
    assert!(sign_in(&home.client).known().is_signed_in);
    assert_eq!(home.app.stored(&home.alex)[1], some("alex refresh"));
}

#[test]
fn the_open_account_leaves_the_list_then_its_client_then_the_vault_then_the_server() {
    let home = home();
    let session = &home.app.session;
    let left = session.sign_out(false).unwrap();
    assert_eq!(
        (left.accounts, left.was_active, left.ends_client()),
        (1, false, true)
    );
    let order = [
        ("the list is written", true),
        ("a login is forgotten", false),
    ];
    assert_eq!(home.diary.take(), order);
    assert!(session.client().is_none());
    assert_eq!(asked(&home.server), []);
    assert_eq!(home.app.stored(&home.alex), NOTHING);
    assert_eq!(home.app.stored(&home.sam)[1], some("sam refresh"));
    // Its own client ends its session on the server, and then knows nobody any more.
    assert_eq!(session.tell_servers(left), 0);
    assert_eq!(home.diary.take(), [("the server hears of it", false)]);
    let logout = ("auth/logout".to_owned(), some("alex access"));
    assert_eq!(asked(&home.server), [logout]);
    assert!(!sign_in(&home.client).known().is_signed_in);
}

#[test]
fn a_session_that_the_server_does_not_end_is_over_here_all_the_same() {
    let (app, server) = (app(), TestServer::start(|_| Reply::Drop));
    app.uses(&server);
    app.add("alex");
    let client = app.client();
    let left = app.session.sign_out(false).unwrap();
    // Only the others are counted: the open one is not somebody whom the log has to tell of.
    assert_eq!(app.session.tell_servers(left), 0);
    assert!(!sign_in(&client).known().is_signed_in);
}

#[test]
fn whoever_is_not_signed_in_ends_nothing_of_their_own_on_the_server() {
    let home = home();
    let session = &home.app.session;
    session.switch_account(&home.sam.server_id, None).unwrap();
    let client = home.app.client();
    let left = session.sign_out(false).unwrap();
    assert!(left.ends_client());
    session.tell_servers(left);
    assert_eq!(asked(&home.server), []);
    assert!(!sign_in(&client).known().is_signed_in);
}

/// Every session that ended on the server, in any order: which of them comes first is nobody's to know.
fn ended_on_the_server(home: &Home) -> Vec<(String, Option<String>)> {
    let mut ended = asked(&home.server);
    ended.sort();
    ended
}

/// The end of so many saved sessions, and of the open one of alex's.
fn ended_sessions(saved: usize, is_open: bool) -> Vec<(String, Option<String>)> {
    let mut ended: Vec<_> = (0..saved).flat_map(|_| ended_session()).collect();
    ended.extend(is_open.then(|| ("auth/logout".into(), some("alex access"))));
    ended.sort();
    ended
}

/// ui-pages B.2 item 8: a server that goes takes all its accounts along, the open one's sign-out or not.
#[test]
fn a_server_that_goes_with_the_open_account_ends_every_session_there() {
    let home = home();
    let session = &home.app.session;
    let left = session.sign_out(true).unwrap();
    assert_eq!((left.accounts, left.ends_client()), (2, true));
    assert_eq!(session.tell_servers(left), 0);
    assert_eq!(ended_on_the_server(&home), ended_sessions(1, true));
    assert_eq!(home.app.stored(&home.sam), NOTHING);
}

#[test]
fn a_server_that_goes_while_nobody_is_signed_in_ends_every_session_there() {
    let home = home();
    let session = &home.app.session;
    session.switch_account(&home.sam.server_id, None).unwrap();
    home.app.client();
    let left = session.sign_out(true).unwrap();
    assert!(left.ends_client() && left.was_active);
    assert_eq!(session.tell_servers(left), 0);
    assert_eq!(ended_on_the_server(&home), ended_sessions(2, false));
}

#[test]
fn a_server_that_goes_with_a_saved_account_ends_every_session_there() {
    let home = home();
    let kim = home.app.add("kim");
    home.app.open(&home.alex);
    let session = &home.app.session;
    let left = session.sign_out_account(&home.sam.id, true).unwrap();
    assert_eq!((left.accounts, left.ends_client()), (3, true));
    assert_eq!(session.tell_servers(left), 0);
    assert_eq!(ended_on_the_server(&home), ended_sessions(2, true));
    assert_eq!(home.app.stored(&kim), NOTHING);
}

/// Whoever waits for the one who signs out doesn't wait for the others.
#[test]
fn the_others_of_a_server_that_goes_can_be_told_later() {
    let home = home();
    let session = &home.app.session;
    let mut left = session.sign_out(true).unwrap();
    let others = left.split_off_others().unwrap();
    assert!(left.split_off_others().is_none());
    session.tell_servers(left);
    assert_eq!(ended_on_the_server(&home), ended_sessions(0, true));
    assert_eq!(session.tell_servers(others), 0);
    assert_eq!(ended_on_the_server(&home), ended_sessions(1, true));
}

#[test]
fn a_server_goes_with_all_its_accounts_and_the_open_client_ends_its_own_session() {
    let home = home();
    let session = &home.app.session;
    let left = session.remove_server(&home.alex.server_id).unwrap();
    assert_eq!(
        (left.accounts, left.was_active, left.ends_client()),
        (2, true, true)
    );
    assert_eq!(asked(&home.server), []);
    assert_eq!(session.tell_servers(left), 0);
    let order = [
        ("the list is written", true),
        ("a login is forgotten", false),
        ("a login is forgotten", false),
        ("the server hears of it", false),
        ("the server hears of it", false),
    ];
    assert_eq!(home.diary.take(), order);
    // Both at once, so that nobody waits for the other.
    let mut ended = asked(&home.server);
    ended.sort();
    let mut expected = ended_session().to_vec();
    expected.push(("auth/logout".into(), some("alex access")));
    expected.sort();
    assert_eq!(ended, expected);
    let state = session.list.state();
    assert!(state.entries.is_empty() && state.accounts.is_empty());
    assert_eq!(home.app.stored(&home.sam), NOTHING);
    assert_eq!(home.app.stored(&home.alex), NOTHING);
}

#[test]
fn a_list_that_cannot_be_written_leaves_every_session_usable() {
    let home = home();
    let session = &home.app.session;
    home.diary.is_full.store(true, Ordering::Relaxed);
    let not_written = SessionError::List(ListError::NotWritten);
    let refused = [
        session.remove_server(&home.alex.server_id).err(),
        session.sign_out_account(&home.sam.id, true).err(),
        session.sign_out(true).err(),
        session.switch_account(&home.sam.server_id, None).err(),
        (session.activate_server("https://other.example.com", None, None)).err(),
    ];
    assert_eq!(refused, [Some(not_written); 5]);
    assert_eq!(home.diary.take(), []);
    assert_eq!(asked(&home.server), []);
    assert!(session.sign_in().is_some());
    assert_eq!(session.list.state().accounts.len(), 2);
    assert_eq!(home.app.stored(&home.sam)[1], some("sam refresh"));
    assert_eq!(home.app.stored(&home.alex)[1], some("alex refresh"));
}

#[test]
fn nothing_is_saved_for_an_account_that_is_gone() {
    let home = home();
    let _ = home.app.session.sign_out(false).unwrap();
    home.diary.take();
    sign_in(&home.client).use_profile(some("p1"), some("proof"));
    let session = &home.app.session;
    session.persist().unwrap();
    session
        .record_profile_count(sign_in(&home.client), 4)
        .unwrap();
    session.learn_username(Some("Alexandra")).unwrap();
    session.clear_profile().unwrap();
    assert_eq!(session.expire(sign_in(&home.client)), Ok(false));
    assert_eq!(home.diary.take(), []);
    assert_eq!(home.app.stored(&home.alex), NOTHING);
}

#[test]
fn an_account_takes_its_server_with_it_when_the_viewer_wants_that() {
    let home = home();
    let session = &home.app.session;
    let _ = session.sign_out(false).unwrap();
    assert_eq!(session.list.state().entries.len(), 1);
    let left = session.sign_out_account(&home.sam.id, true).unwrap();
    assert!(left.was_active);
    assert!(session.list.state().entries.is_empty());
}

#[test]
fn a_server_without_an_account_can_be_left_too() {
    let (app, server) = (app(), TestServer::start(|_| Reply::status(503)));
    app.uses(&server);
    let left = app.session.sign_out(false).unwrap();
    assert_eq!((left.accounts, left.ends_client()), (0, false));
    assert_eq!(app.session.list.state().entries.len(), 1);
    let _ = app.session.sign_out(true).unwrap();
    assert!(app.session.list.state().entries.is_empty());
}

#[test]
fn a_login_that_is_worth_nothing_or_may_not_be_sent_is_not_revoked() {
    let home = home();
    let session = &home.app.session;
    let server = &home.sam.server_id;
    let robin = home.app.add("robin");
    session.list.mark_needs_sign_in(&robin.id).unwrap();
    let left = session.sign_out_account(&robin.id, false).unwrap();
    session.tell_servers(left);
    assert_eq!(asked(&home.server), []);
    // The viewer agreed to one address without encryption, not to every one.
    session
        .list
        .add_and_activate("http://192.0.2.1", None, None)
        .unwrap();
    let kim = home.app.add("kim");
    assert_ne!(&kim.server_id, server);
    let left = session.sign_out_account(&kim.id, true).unwrap();
    assert_eq!(session.tell_servers(left), 0);
}

#[test]
fn who_can_not_be_told_is_counted() {
    let app = app();
    let server = TestServer::start(|_| Reply::Drop);
    app.uses(&server);
    let sam = app.add("sam");
    let left = app.session.sign_out_account(&sam.id, false).unwrap();
    assert_eq!(app.session.tell_servers(left), 1);
    assert_eq!(app.stored(&sam), NOTHING);
}

#[test]
fn an_unknown_account_or_server_is_refused() {
    let home = home();
    let session = &home.app.session;
    let is_refused = |left| matches!(left, Err(SessionError::List(ListError::Refused(_))));
    assert!(is_refused(session.sign_out_account("nobody", false)));
    assert!(is_refused(session.remove_server("nowhere")));
}

/// A server that ended every session.
fn ended() -> (App, TestServer, SavedAccount, Arc<ApiSession>) {
    let app = app();
    let server = TestServer::start(|_| Reply::status(401));
    app.uses(&server);
    let alex = app.add("alex");
    let client = app.client();
    (app, server, alex, client)
}

#[test]
fn a_session_that_the_server_ended_asks_once_to_sign_in_again() {
    let (app, _server, alex, client) = ended();
    // As long as somebody is signed in, nothing is over.
    assert_eq!(app.session.expire(sign_in(&client)), Ok(false));
    assert_eq!(app.stored(&alex)[1], some("alex refresh"));
    sign_in(&client).forget();
    assert_eq!(app.session.expire(sign_in(&client)), Ok(true));
    assert_eq!(app.session.expire(sign_in(&client)), Ok(false));
    let saved = app.account(&alex.id).unwrap();
    assert!(saved.needs_sign_in);
    assert_eq!(saved.username, some("alex"));
    assert_eq!(app.stored(&alex), NOTHING);
    assert_eq!(open_account(&app.session.list.state()).unwrap().id, alex.id);
}

#[test]
fn nobody_acts_once_the_login_is_over_and_nothing_leads_back() {
    let (app, _server, _, client) = ended();
    let session = &app.session;
    session.open_profile("p1", None, shown("Alex")).unwrap();
    session.close_profile().unwrap();
    session.open_profile("p2", None, shown("Kim")).unwrap();
    sign_in(&client).forget();
    assert_eq!(session.expire(sign_in(&client)), Ok(true));
    assert_eq!(session.shown(), Shown::default());
    assert!(session.check_closed_profile().is_none());
}

#[test]
fn a_session_of_an_older_client_ends_nothing() {
    let (app, _server, alex, old) = ended();
    let sam = app.add("sam");
    app.open(&sam);
    sign_in(&old).forget();
    assert_eq!(app.session.expire(sign_in(&old)), Ok(false));
    for account in [&alex, &sam] {
        assert!(!app.account(&account.id).unwrap().needs_sign_in);
        assert!(app.stored(account)[1].is_some());
    }
}
