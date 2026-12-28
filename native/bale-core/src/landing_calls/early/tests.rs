use std::sync::Mutex;
use std::sync::mpsc::{Sender, channel};
use std::thread;
use std::time::Duration;

use serde_json::json;

use super::super::tests::ok;
use super::super::{HomeArguments, LandingAnswer, home_for_a_page};
use super::*;
use crate::api::Stop;
use crate::artwork_settings::{ArtworkSettings, read_contract_early};
use crate::sign_in::Saved;
use crate::test_http::{Reply, Request, TestServer};

const HOME: [&str; 4] = [
    "/api/v2/home/capabilities",
    "/api/v2/home/sections",
    "/api/v2/settings/contract/capabilities",
    "/api/v2/settings/values/effective",
];

fn usual(request: &Request) -> Reply {
    match request.path() {
        "/api/v2/home/capabilities" => ok(json!({ "section_item_limit_max": 50 })),
        "/api/v2/home/sections" => ok(json!({ "sections": [{ "id": "a", "items": [{}] }] })),
        "/api/v2/settings/contract/capabilities" => ok(json!({
            "api_version": 1, "manifest_revision": 17, "supports_batched_effective": true
        })),
        "/api/v2/settings/values/effective" => ok(json!({ "items": [] })),
        _ => Reply::status(404),
    }
}

/// Somebody is signed in on this server, and "sam" acts, with the proof of a PIN.
fn session(server: &TestServer) -> Arc<ApiSession> {
    let session = ApiSession::of_viewer(server.base.clone(), Vec::new());
    session.sign_in().unwrap().restore(Saved {
        refresh_token: "refresh".into(),
        access_token: Some("access".into()),
        expires_at: Some(i64::MAX),
        profile: Some("sam".into()),
        proof: Some("proof".into()),
        kept_as: None,
    });
    Arc::new(session)
}

fn asks_early(session: &Arc<ApiSession>) -> Result<(), ApiError> {
    read_home_early(session.clone(), Widths::TV).unwrap()()
}

/// Home itself reads.
fn read(session: &ApiSession) -> Result<LandingAnswer, ApiError> {
    let arguments = HomeArguments {
        widths: Widths::TV,
        known: ArtworkSettings::default(),
        shown: None,
    };
    let stop = Stop::default();
    session.with_login(&stop, |api| {
        home_for_a_page(api, &session.memory, &arguments)
    })
}

/// What was asked for, in the order of the alphabet: two requests go out at the same time.
fn paths(server: &TestServer) -> Vec<String> {
    let requests = server.requests();
    let mut paths: Vec<_> = requests.iter().map(|it| it.path().to_owned()).collect();
    paths.sort();
    paths
}

fn sent<'a>(request: &'a Request, name: &str) -> Option<&'a str> {
    let mut headers = request.headers.iter();
    let header = headers.find(|(header, _)| header.eq_ignore_ascii_case(name));
    header.map(|(_, value)| value.as_str())
}

#[test]
fn home_takes_the_answer_and_asks_nothing_itself() {
    let server = TestServer::start(usual);
    let session = session(&server);
    asks_early(&session).unwrap();
    assert_eq!(paths(&server), HOME);
    let home = read(&session).unwrap();
    assert_eq!(home.page.unwrap().rows.len(), 1);
    assert!(home.facts.artwork.unwrap().title_art.is_some());
    assert!(
        session
            .memory
            .home_previews
            .of(session.memory.settings.viewer())
            .is_some()
    );
    assert_eq!(server.requests().len(), 4);
    // The next read is a new one, with what is fixed for the server.
    read(&session).unwrap();
    let later = &paths(&server)[..];
    assert_eq!(later.len(), 6);
    for of_home in ["/api/v2/home/sections", "/api/v2/settings/values/effective"] {
        assert_eq!(later.iter().filter(|path| *path == of_home).count(), 2);
    }
}

#[test]
fn it_is_the_page_that_a_read_without_it_makes() {
    let server = TestServer::start(usual);
    let early = session(&server);
    asks_early(&early).unwrap();
    let (early, late) = (read(&early).unwrap(), read(&session(&server)).unwrap());
    assert_eq!(early.facts.digest, late.facts.digest);
}

#[test]
fn it_is_asked_for_as_the_profile_with_the_proof_of_its_pin() {
    let server = TestServer::start(usual);
    asks_early(&session(&server)).unwrap();
    for request in server.requests() {
        assert_eq!(sent(&request, "X-Profile-Id"), Some("sam"));
        assert_eq!(sent(&request, "X-Profile-Token"), Some("proof"));
    }
}

/// A server that holds back Home's sections until the sender says so.
fn holding() -> (TestServer, Sender<()>) {
    let (go, wait) = channel();
    let wait = Mutex::new(wait);
    let server = TestServer::start(move |request| {
        if request.path() == "/api/v2/home/sections" {
            _ = wait.lock().unwrap().recv_timeout(Duration::from_secs(5));
        }
        usual(request)
    });
    (server, go)
}

#[test]
fn home_waits_for_an_answer_that_is_on_its_way() {
    let (server, go) = holding();
    let session = session(&server);
    let early = read_home_early(session.clone(), Widths::TV).unwrap();
    let home = {
        let session = session.clone();
        thread::spawn(move || read(&session))
    };
    let early = thread::spawn(early);
    thread::sleep(Duration::from_millis(100));
    assert!(!home.is_finished());
    go.send(()).unwrap();
    assert!(home.join().unwrap().unwrap().page.is_some());
    early.join().unwrap().unwrap();
    assert_eq!(paths(&server), HOME);
}

/// A server that refuses Home's sections the first time, once the sender says so.
fn refusing_once() -> (TestServer, Sender<()>) {
    let (go, wait) = channel();
    let first = Mutex::new(Some(wait));
    let server = TestServer::start(move |request| {
        let is_sections = request.path() == "/api/v2/home/sections";
        match is_sections.then(|| first.lock().unwrap().take()).flatten() {
            Some(wait) => {
                _ = wait.recv_timeout(Duration::from_secs(5));
                Reply::status(500)
            }
            None => usual(request),
        }
    });
    (server, go)
}

#[test]
fn home_shows_a_failure_that_it_waited_for_and_a_retry_asks_again() {
    let (server, go) = refusing_once();
    let session = session(&server);
    let early = thread::spawn(read_home_early(session.clone(), Widths::TV).unwrap());
    let home = {
        let session = session.clone();
        thread::spawn(move || read(&session))
    };
    thread::sleep(Duration::from_millis(100));
    go.send(()).unwrap();
    let failure = home.join().unwrap().unwrap_err();
    assert!(matches!(failure, ApiError::Refused(refusal) if refusal.status == 500));
    early.join().unwrap().unwrap_err();
    assert_eq!(server.requests().len(), 4);
    assert!(read(&session).unwrap().page.is_some());
}

#[test]
fn home_asks_again_after_a_failure_from_before_it_came() {
    let (server, go) = refusing_once();
    go.send(()).unwrap();
    let session = session(&server);
    asks_early(&session).unwrap_err();
    assert!(read(&session).unwrap().page.is_some());
}

#[test]
fn an_answer_for_somebody_else_is_dropped() {
    type Change = fn(&ApiSession);
    let changes: [Change; 4] = [
        |session| {
            session
                .sign_in()
                .unwrap()
                .use_profile(Some("robin".into()), None)
        },
        // Chosen, left and chosen again.
        |session| {
            let sign_in = session.sign_in().unwrap();
            sign_in.close_profile();
            sign_in.use_profile(Some("sam".into()), None);
        },
        |session| session.sign_in().unwrap().use_profile(None, None),
        |session| session.memory.early_home.forget(),
    ];
    for change in changes {
        let server = TestServer::start(usual);
        let session = session(&server);
        asks_early(&session).unwrap();
        change(&session);
        read(&session).unwrap();
        let sections = |request: &Request| request.path() == "/api/v2/home/sections";
        let asked = server.requests().into_iter().filter(sections).count();
        assert_eq!(asked, 2);
    }
}

#[test]
fn nothing_goes_out_for_a_profile_that_was_left_before() {
    let server = TestServer::start(usual);
    let session = session(&server);
    let early = read_home_early(session.clone(), Widths::TV).unwrap();
    session
        .sign_in()
        .unwrap()
        .use_profile(Some("robin".into()), None);
    assert!(matches!(early(), Err(ApiError::Stopped)));
    assert_eq!(server.requests().len(), 0);
}

#[test]
fn without_a_profile_nobody_asks() {
    let server = TestServer::start(usual);
    let session = session(&server);
    session.sign_in().unwrap().use_profile(None, None);
    assert!(read_home_early(session, Widths::TV).is_none());
    assert!(read_home_early(Arc::new(ApiSession::of_nobody()), Widths::TV).is_none());
}

// ---- What the server supports, while nobody is chosen

#[test]
fn the_contract_is_asked_for_once_without_a_profile() {
    let server = TestServer::start(usual);
    let session = session(&server);
    session.sign_in().unwrap().use_profile(None, None);
    read_contract_early(session.clone()).unwrap()().unwrap();
    assert_eq!(paths(&server), [HOME[2]]);
    assert_eq!(sent(&server.requests()[0], "X-Profile-Id"), None);
    assert!(
        read_contract_early(session.clone()).is_none(),
        "it is known"
    );
    // Whoever is chosen, then and later.
    for profile in ["sam", "robin"] {
        let sign_in = session.sign_in().unwrap();
        sign_in.use_profile(Some(profile.into()), None);
        asks_early(&session).unwrap();
        read(&session).unwrap();
    }
    let contracts = paths(&server);
    let contracts = contracts.iter().filter(|path| *path == HOME[2]);
    assert_eq!(contracts.count(), 1);
}

#[test]
fn home_waits_for_a_contract_that_is_on_its_way() {
    let (go, wait) = channel();
    let wait = Mutex::new(wait);
    let server = TestServer::start(move |request| {
        if request.path() == HOME[2] {
            _ = wait.lock().unwrap().recv_timeout(Duration::from_secs(5));
        }
        usual(request)
    });
    let session = session(&server);
    let contract = thread::spawn(read_contract_early(session.clone()).unwrap());
    let home = read_home_early(session.clone(), Widths::TV).unwrap();
    let home = thread::spawn(home);
    thread::sleep(Duration::from_millis(100));
    assert!(!home.is_finished());
    go.send(()).unwrap();
    contract.join().unwrap().unwrap();
    home.join().unwrap().unwrap();
    assert_eq!(paths(&server), HOME);
}

/// How often the contract was asked for by one start on a server that answers it like this, the first question early.
fn contracts_of_a_start(contract: fn() -> Reply) -> usize {
    let server = TestServer::start(move |request| {
        if request.path() == HOME[2] {
            contract()
        } else {
            usual(request)
        }
    });
    let session = session(&server);
    _ = read_contract_early(session.clone()).unwrap()();
    asks_early(&session).unwrap();
    let is_contract = |path: &&String| *path == HOME[2];
    paths(&server).iter().filter(is_contract).count()
}

#[test]
fn an_older_server_is_asked_no_more_often_than_before() {
    let older = || {
        ok(json!({
            "api_version": 1, "manifest_revision": 16, "supports_batched_effective": true
        }))
    };
    assert_eq!(contracts_of_a_start(older), 1);
    assert_eq!(contracts_of_a_start(|| Reply::status(404)), 1);
}

#[test]
fn a_contract_that_failed_before_anybody_needed_it_is_asked_for_again() {
    assert_eq!(contracts_of_a_start(|| Reply::status(500)), 2);
}

// ---- How many cards a row may have, which an earlier login heard

/// How many cards Home's rows were asked for with, in turn. None: without a limit.
fn cards_asked_for(server: &TestServer) -> Vec<Option<i32>> {
    let requests = server.requests();
    let sections = requests.iter().filter(|it| it.path() == HOME[1]);
    let cards = |request: &Request| {
        let mut query = request.target.split(['?', '&']);
        let limit = query.find_map(|part| part.strip_prefix("item_limit="))?;
        Some(limit.parse().unwrap())
    };
    sections.map(cards).collect()
}

#[test]
fn the_rows_do_not_wait_for_the_limit() {
    let (go, wait) = channel();
    let (go, wait) = (Mutex::new(go), Mutex::new(wait));
    let server = TestServer::start(move |request| {
        if request.path() == HOME[1] {
            _ = go.lock().unwrap().send(());
        } else if request.path() == HOME[0] {
            // Not before the rows were asked for.
            let rows = wait.lock().unwrap().recv_timeout(Duration::from_secs(5));
            rows.expect("the rows wait for the limit");
        }
        usual(request)
    });
    let session = session(&server);
    session.memory.item_limit.expect(Some(50));
    asks_early(&session).unwrap();
    assert_eq!(paths(&server), HOME);
    assert_eq!(cards_asked_for(&server), [Some(20)]);
    assert_eq!(session.memory.item_limit.said(), Some(50));
}

#[test]
fn a_server_with_another_limit_now_is_asked_for_the_rows_once_more() {
    for (kept, says, asked) in [
        (
            50,
            json!({ "section_item_limit_max": 10 }),
            [Some(20), Some(10)],
        ),
        // It is an older version again, which refuses the parameter.
        (50, json!({}), [Some(20), None]),
        (0, json!({ "section_item_limit_max": 50 }), [None, Some(20)]),
    ] {
        let has_limit = says.get("section_item_limit_max").is_some();
        let server = TestServer::start(move |request| match request.path() {
            "/api/v2/home/capabilities" => ok(says.clone()),
            "/api/v2/home/sections" if !has_limit && request.target.contains("item_limit") => {
                Reply::status(400)
            }
            _ => usual(request),
        });
        let session = session(&server);
        session.memory.item_limit.expect(Some(kept));
        asks_early(&session).unwrap();
        assert_eq!(cards_asked_for(&server), asked);
        assert!(read(&session).unwrap().page.is_some());
    }
}

#[test]
fn the_badges_are_asked_for_as_the_profile() {
    let server = TestServer::start(usual);
    let session = session(&server);
    read_badges_early(session.clone()).unwrap()().unwrap();
    assert!(session.memory.look.known().1.badges.is_some());
    let requests = server.requests();
    assert_eq!(requests.len(), 2);
    for request in &requests {
        assert_eq!(sent(request, "X-Profile-Id"), Some("sam"));
        assert_eq!(sent(request, "X-Profile-Token"), Some("proof"));
    }
    // Another profile came before they went out.
    let late = read_badges_early(session.clone()).unwrap();
    session
        .sign_in()
        .unwrap()
        .use_profile(Some("kim".into()), None);
    late().unwrap_err();
    assert_eq!(server.requests().len(), 2);
}

#[test]
fn the_connections_that_a_choice_needs_are_open_before_it() {
    let all_at_once = std::sync::Barrier::new(AT_ONCE);
    let server = TestServer::start(move |request| {
        if request.path() == "/api/v2/system/info" {
            all_at_once.wait();
        }
        usual(request)
    });
    let session = session(&server);
    open_connections(&session);
    let opened = server.requests();
    assert_eq!(opened.len(), AT_ONCE);
    for request in &opened {
        assert_eq!(sent(request, "Authorization"), None);
    }
    asks_early(&session).unwrap();
    read_badges_early(session.clone()).unwrap()().unwrap();
    let requests = server.requests();
    assert!(requests.len() > AT_ONCE);
    let is_new = |request: &&Request| request.connection >= AT_ONCE;
    assert_eq!(requests.iter().filter(is_new).count(), 0);
}
