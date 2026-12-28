//! Whole requests: with the login of the moment, and once more with a renewed one.

use super::*;
use crate::account_calls::profiles::{PinArguments, Profile, UpdateArguments};
use crate::household::Member;

/// Answers only the new token.
fn guarded(request: &Request) -> Reply {
    let is_new = header(request, "Authorization") == Some("Bearer new");
    Reply::Full {
        status: if is_new { 200 } else { 401 },
        headers: Vec::new(),
        body: b"[]".to_vec(),
    }
}

fn header<'a>(request: &'a Request, name: &str) -> Option<&'a str> {
    let mut headers = request.headers.iter();
    let header = headers.find(|(header, _)| header.eq_ignore_ascii_case(name))?;
    Some(&header.1)
}

fn read(session: &ApiSession) -> Result<Vec<u8>, ApiError> {
    session.with_login(&Stop::default(), |api| api.get_bytes("/x", &[]))
}

#[test]
fn a_refused_login_is_renewed_once() {
    let server = TestServer::start(guarded);
    let session = signed_in(&server.base, |_| tokens("new"));
    assert_eq!(read(&session).unwrap(), b"[]");
    assert_eq!(server.requests().len(), 2);
    assert_eq!(read(&session).unwrap(), b"[]");
    assert_eq!(server.requests().len(), 3);

    let session = signed_in(&server.base, |_| tokens("still wrong"));
    assert!(read(&session).unwrap_err().is_login_rejected());
    assert_eq!(server.requests().len(), 5);
    // That says nothing of the refresh token.
    assert!(session.sign_in().unwrap().known().is_signed_in);
}

fn redirect(status: u16, to: &str) -> Reply {
    Reply::Full {
        status,
        headers: vec![("Location".into(), to.to_owned())],
        body: Vec::new(),
    }
}

/// Its refusal says nothing of this server's login, which it never got.
#[test]
fn another_servers_refusal_renews_nothing() {
    let other = TestServer::start(|_| Reply::status(401));
    let target = format!("{}/login", other.base);
    let server = TestServer::start(move |_| redirect(307, &target));
    let session = signed_in(&server.base, is_never_asked);
    let error = read(&session).unwrap_err();
    assert!(!error.is_login_rejected());
    assert_eq!(server.requests().len(), 1);
    let requests = other.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(header(&requests[0], "Authorization"), None);
}

#[test]
fn a_login_refused_behind_a_redirect_sends_the_first_request_again() {
    let server = TestServer::start(|request| match request.path() {
        "/x" => redirect(303, "/done"),
        _ => guarded(request),
    });
    let session = signed_in(&server.base, |_| tokens("new"));
    let sent = session.with_login(&Stop::default(), |api| api.post_bytes("/x", &[], b"body"));
    assert_eq!(sent.unwrap(), b"[]");
    let requests = server.requests();
    let asked: Vec<_> = requests
        .iter()
        .map(|request| (&*request.method, request.path()))
        .collect();
    let once = [("POST", "/x"), ("GET", "/done")];
    assert_eq!(asked, [once, once].concat());
    assert_eq!(requests[2].body, b"body");
    assert_eq!(header(&requests[2], "Authorization"), Some("Bearer new"));
}

#[test]
fn a_request_that_is_sent_once_keeps_its_refusal() {
    let server = TestServer::start(guarded);
    let session = signed_in(&server.base, is_never_asked);
    let asking = Asking {
        server: &session.server,
        acting: &ActingAs::Current,
        stop: &Stop::default(),
        renewal: Renewal::Never,
    };
    let sign_in = session.sign_in().unwrap();
    let answered = sign_in.ask(asking, |api| api.get_bytes("/x", &[]));
    assert!(matches!(answered, Err(Unanswered::Failed(error)) if error.is_login_rejected()));
    assert_eq!(server.requests().len(), 1);
}

/// The renewed login changes the profile as the one that manages, with the same request.
#[test]
fn a_change_of_a_profile_is_sent_again_with_the_renewed_login() {
    let server = TestServer::start(|request| match guarded(request) {
        Reply::Full { status: 200, .. } => Reply::Full {
            status: 200,
            headers: vec![("Content-Type".into(), "application/json".into())],
            body: br#"{"id":"child","valid":true,"profile_token":"proof"}"#.to_vec(),
        },
        refused => refused,
    });
    let session = || signed_in(&server.base, |_| tokens("new"));
    let primary = Member {
        profile: Profile {
            id: Some("primary".into()),
            has_pin: Some(true),
            ..Profile::default()
        },
        picture: None,
    };
    let stop = Stop::default();
    let change = UpdateArguments {
        id: "child".into(),
        body: r#"{"name":"Kids"}"#.into(),
    };
    let first = session();
    let household = &first.memory.household;
    assert!(household.manage(&primary, Some("manager-proof".into())));
    let changed = first.with_login(&stop, |api| household.update(api, &change));
    assert_eq!(changed.unwrap().id(), Some("child"));
    let pin = PinArguments {
        id: "p".into(),
        pin: "1234".into(),
    };
    let second = session();
    let household = &second.memory.household;
    let proof = second.with_login(&stop, |api| household.check_pin(api, &pin));
    assert_eq!(proof.unwrap().as_deref(), Some("proof"));

    let requests = server.requests();
    assert_eq!(requests.len(), 4);
    for (pair, method) in requests.chunks(2).zip(["PATCH", "POST"]) {
        let [refused, taken] = pair else { panic!() };
        assert_eq!(taken.method, method);
        assert_eq!(
            (&taken.method, &taken.target, &taken.body),
            (&refused.method, &refused.target, &refused.body)
        );
        for name in ["Content-Type", "X-Profile-Id", "X-Profile-Token"] {
            assert_eq!(header(taken, name), header(refused, name), "{name}");
        }
        assert_eq!(header(taken, "Authorization"), Some("Bearer new"));
    }
    assert_eq!(header(&requests[1], "X-Profile-Id"), Some("primary"));
    assert_eq!(
        header(&requests[1], "X-Profile-Token"),
        Some("manager-proof")
    );
    assert_eq!(requests[3].body, br#"{"pin":"1234"}"#);
}

#[test]
fn without_a_login_to_renew_the_refusal_stands() {
    let server = TestServer::start(guarded);
    let nobody = signed_in(&server.base, is_never_asked);
    nobody.sign_in().unwrap().forget();
    assert!(read(&nobody).unwrap_err().is_login_rejected());
    // Signed out while the login was being renewed.
    let itself = Arc::<std::sync::OnceLock<Arc<SignIn>>>::default();
    let place = itself.clone();
    let session = signed_in(&server.base, move |_| {
        place.get().unwrap().forget();
        tokens("new")
    });
    assert!(itself.set(session.sign_in().unwrap().clone()).is_ok());
    assert!(read(&session).unwrap_err().is_login_rejected());
    assert_eq!(server.requests().len(), 2);
}

/// The renewal itself carries no login, and its own tokens are the ones that count.
#[test]
fn a_renewal_is_a_request_of_the_device() {
    let server = TestServer::start(|request| match request.path() {
        "/api/v2/auth/refresh" => Reply::Full {
            status: 200,
            headers: vec![("Content-Type".into(), "application/json".into())],
            body: br#"{"access_token":"new","refresh_token":"next","expires_in":60}"#.to_vec(),
        },
        _ => guarded(request),
    });
    let device = vec![("X-Silo-Device-Id".into(), "device".into())];
    let session = ApiSession::of_viewer(server.base.clone(), device);
    let sign_in = session.sign_in().unwrap();
    sign_in.set_time.store(NOW, Ordering::Relaxed);
    sign_in.restore(saved());
    assert_eq!(read(&session).unwrap(), b"[]");
    assert_eq!(held(sign_in), both("new", "next"));
    let requests = server.requests();
    let [_, renewal, _] = requests.as_slice() else {
        panic!()
    };
    assert_eq!(renewal.body, br#"{"refresh_token":"refresh"}"#);
    assert_eq!(header(renewal, "Authorization"), None);
    assert_eq!(header(renewal, "X-Silo-Device-Id"), Some("device"));
}

#[test]
fn a_session_of_nobody_makes_its_calls_without_a_login() {
    let session = ApiSession::of_nobody();
    let what_it_has = |api: Api| Ok((api.server.to_owned(), api.headers.len()));
    let made = session.with_login(&Stop::default(), what_it_has);
    assert_eq!(made.unwrap(), (String::new(), 0));
    // A refusal is the answer: there is nothing to renew.
    let refused = session.with_login(&Stop::default(), |_| Err::<(), _>(ApiError::Unreadable));
    assert!(matches!(refused, Err(ApiError::Unreadable)));
}

#[test]
fn what_is_remembered_is_looked_up_with_a_login_that_is_there_at_once() {
    let bearer = |api: Api| token(api.headers).map(str::to_owned);
    assert_eq!(ApiSession::of_nobody().at_hand(bearer), None);
    let session = signed_in("http://nowhere", is_never_asked);
    assert_eq!(session.at_hand(bearer).as_deref(), Some("old"));
    // It has to be renewed first.
    let sign_in = session.sign_in().unwrap();
    sign_in.set_time.store(NOW + HOUR, Ordering::Relaxed);
    assert_eq!(session.at_hand(bearer), None);
}

/// What is known of the profiles, and who manages them, is one account's.
#[test]
fn another_account_or_none_forgets_the_household() {
    let primary = Member {
        profile: Profile {
            id: Some("primary".into()),
            ..Profile::default()
        },
        picture: None,
    };
    let changes: [fn(&SignIn); 3] = [
        |sign_in| sign_in.restore(saved()),
        |sign_in| sign_in.sign_in(Fresh::default()),
        SignIn::forget,
    ];
    for change in changes {
        let session = signed_in("http://127.0.0.1:1", |_| tokens("new"));
        let household = &session.memory.household;
        assert!(household.manage(&primary, None) && household.is_managed());
        change(session.sign_in().unwrap());
        assert!(!household.is_managed());
    }
}
