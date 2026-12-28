use std::sync::OnceLock;

use super::*;

fn viewer() -> Arc<SignIn> {
    let sign_in = login(is_never_asked);
    sign_in.use_profile(Some("viewer".into()), Some("proof".into()));
    sign_in
}

/// Asks a server that takes only the bearer "new" whether the closed profile may be opened again. The one the login has is
/// refused: while it is renewed, `meanwhile` happens.
fn asked_while_renewed(
    meanwhile: fn(&SignIn),
    answer: fn() -> Answered,
) -> (Arc<SignIn>, Viewer, Vec<Request>) {
    let server = TestServer::start(|request| match asks_as(request).0.as_deref() {
        Some("Bearer new") => Reply::Full {
            status: 200,
            headers: vec![("Content-Type".into(), "application/json".into())],
            body: br#"{"items":[]}"#.to_vec(),
        },
        _ => Reply::status(401),
    });
    let itself = Arc::<OnceLock<std::sync::Weak<SignIn>>>::default();
    let renewed = itself.clone();
    let session = signed_in(&server.base, move |_| {
        meanwhile(&renewed.get().unwrap().upgrade().unwrap());
        answer()
    });
    let sign_in = session.sign_in().unwrap().clone();
    itself.set(Arc::downgrade(&sign_in)).unwrap();
    sign_in.use_profile(Some("viewer".into()), Some("proof".into()));
    let (since, _) = sign_in.close_profile().unwrap();
    let may = session.may_reopen(since, &Stop::default());
    assert_eq!(may.unwrap_or_default(), sign_in.reopen(since));
    (sign_in, since, server.requests())
}

/// Bearer, profile and proof.
fn asks_as(request: &Request) -> (Option<String>, Option<String>, Option<String>) {
    let header = |name: &str| {
        let mut headers = request.headers.iter();
        let found = headers.find(|(header, _)| header.eq_ignore_ascii_case(name));
        found.map(|(_, value)| value.clone())
    };
    (
        header("Authorization"),
        header("X-Profile-Id"),
        header("X-Profile-Token"),
    )
}

#[test]
fn the_question_about_a_closed_profile_is_asked_again_with_a_renewed_login() {
    let (sign_in, since, requests) = asked_while_renewed(|_| (), || tokens("new"));
    let asked = |bearer: &str| {
        let some = |text: &str| Some(text.to_owned());
        (some(bearer), some("viewer"), some("proof"))
    };
    let requests: Vec<_> = requests.iter().map(asks_as).collect();
    assert_eq!(requests, [asked("Bearer old"), asked("Bearer new")]);
    assert_eq!(sign_in.known().profile.as_deref(), Some("viewer"));
    assert!(!sign_in.reopen(since));
}

#[test]
fn whoever_acts_after_a_renewal_keeps_the_closed_profile_shut() {
    let changes: [fn(&SignIn); 4] = [
        |login| login.use_profile(Some("child".into()), None),
        |login| login.use_profile(None, None),
        |login| login.restore(saved()),
        SignIn::forget,
    ];
    let answers: [fn() -> Answered; 3] = [|| tokens("new"), || refused(401), || refused(500)];
    for change in changes {
        for answer in answers {
            let (sign_in, since, requests) = asked_while_renewed(change, answer);
            // The question isn't asked again for somebody else.
            assert_eq!(requests.len(), 1);
            assert!(!sign_in.reopen(since));
            assert_ne!(sign_in.known().profile.as_deref(), Some("viewer"));
        }
    }
    // Nor does anybody act when the login couldn't be renewed.
    for answer in [answers[1], answers[2]] {
        let (sign_in, ..) = asked_while_renewed(|_| (), answer);
        assert_eq!(sign_in.known().profile, None);
    }
}

/// What the server said to the one question about the closed profile.
fn verify(sign_in: &SignIn, since: Viewer) -> bool {
    sign_in.try_closed(since) && sign_in.has_verified(since)
}

#[test]
fn a_closed_profile_opens_again_with_its_proof() {
    let sign_in = viewer();
    let (since, profile) = sign_in.close_profile().unwrap();
    assert_eq!(profile, "viewer");
    assert_eq!(sign_in.known().profile, None);
    // The question to the server is asked as that profile, though it doesn't act.
    let closed = ActingAs::Closed(since);
    let headers = sign_in.headers(&closed, &Stop::default(), None).unwrap();
    let profile = |headers: &Headers| {
        headers[2..]
            .iter()
            .map(|it| it.1.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(profile(&headers), ["viewer", "proof"]);

    // Not before the server has said that it may.
    assert!(!sign_in.reopen(since));
    assert!(verify(&sign_in, since));
    assert!(sign_in.reopen(since));
    assert_eq!(profile(&sent(&sign_in, None).unwrap()), ["viewer", "proof"]);
    // Once.
    assert!(!sign_in.reopen(since));
}

#[test]
fn the_server_is_asked_about_a_closed_profile_once() {
    let sign_in = viewer();
    let (since, _) = sign_in.close_profile().unwrap();
    assert!(sign_in.try_closed(since));
    assert!(!sign_in.try_closed(since));
}

#[test]
fn whoever_was_chosen_or_signed_in_since_keeps_a_closed_profile_shut() {
    let changes: [fn(&SignIn); 5] = [
        |login| login.use_profile(Some("other".into()), None),
        |login| login.use_profile(None, None),
        |login| login.restore(saved()),
        |login| {
            login.restore(Saved {
                profile: None,
                ..saved()
            })
        },
        SignIn::forget,
    ];
    for change in changes {
        for is_verified in [false, true] {
            let sign_in = viewer();
            let (since, _) = sign_in.close_profile().unwrap();
            if is_verified {
                assert!(verify(&sign_in, since));
            }
            change(&sign_in);
            let profile = sign_in.known().profile;
            assert!(!verify(&sign_in, since));
            assert!(!sign_in.reopen(since));
            assert_eq!(sign_in.known().profile, profile);
        }
    }
}

#[test]
fn there_is_no_way_back_to_nobody() {
    let sign_in = viewer();
    sign_in.use_profile(None, None);
    assert!(sign_in.close_profile().is_none());
    sign_in.use_profile(Some(String::new()), None);
    assert!(sign_in.close_profile().is_none());
    sign_in.forget();
    sign_in.use_profile(Some("viewer".into()), None);
    assert!(sign_in.close_profile().is_none());
}

/// The answer to "whose account is this" may come after somebody else has signed in.
#[test]
fn an_accounts_name_is_not_given_to_the_next_account() {
    let sign_in = login(is_never_asked);
    let account = |id: &str| {
        Some(Account {
            id: Some(id.into()),
            ..Account::default()
        })
    };
    let asked = sign_in.known().viewer;
    sign_in.use_profile(Some("other".into()), None);
    sign_in.learn_account(asked, account("first"));
    assert!(sign_in.known().account == account("first"));
    sign_in.restore(saved());
    assert!(sign_in.known().account.is_none());
    sign_in.learn_account(asked, account("first"));
    assert!(sign_in.known().account.is_none());
}
