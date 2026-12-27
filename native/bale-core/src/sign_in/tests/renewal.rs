use std::sync::OnceLock;
use std::sync::atomic::AtomicUsize;
use std::sync::mpsc::{channel, sync_channel};
use std::time::Duration;

use super::*;

const MINUTE: i64 = 60_000;

fn at(sign_in: &SignIn, time: i64) {
    sign_in.set_time.store(time, Ordering::Relaxed);
}

#[test]
fn a_login_is_renewed_two_minutes_before_it_ends() {
    let sign_in = login(|_| tokens("new"));
    at(&sign_in, NOW + HOUR - 2 * MINUTE - 1);
    assert_eq!(bearer(sent(&sign_in, None)).as_deref(), Some("old"));
    at(&sign_in, NOW + HOUR - 2 * MINUTE);
    assert_eq!(bearer(sent(&sign_in, None)).as_deref(), Some("new"));
    assert_eq!(held(&sign_in), both("new", "next"));
    let end = NOW + 2 * HOUR - 2 * MINUTE;
    assert_eq!(sign_in.known().expires_at, Some(end));
}

/// A start doesn't wait for a renewal, but the first request does.
#[test]
fn a_restored_login_without_an_end_or_a_token_is_renewed_before_its_first_use() {
    let asked = Arc::new(AtomicUsize::new(0));
    let count = asked.clone();
    let sign_in = login(move |_| {
        count.fetch_add(1, Ordering::Relaxed);
        tokens("new")
    });
    for access_token in [Some("old".to_owned()), None] {
        sign_in.restore(Saved {
            access_token,
            expires_at: None,
            ..saved()
        });
        let before = asked.load(Ordering::Relaxed);
        assert!(sign_in.known().is_signed_in);
        assert!(sign_in.headers_at_hand(&ActingAs::Current).is_none());
        assert_eq!(asked.load(Ordering::Relaxed), before);
        assert_eq!(bearer(sent(&sign_in, None)).as_deref(), Some("new"));
        assert_eq!(asked.load(Ordering::Relaxed), before + 1);
        assert!(sign_in.headers_at_hand(&ActingAs::Current).is_some());
    }
}

#[test]
fn a_restored_proof_needs_its_profile() {
    let sign_in = login(is_never_asked);
    sign_in.restore(Saved {
        profile: None,
        proof: Some("proof".into()),
        ..saved()
    });
    assert_eq!(sent(&sign_in, None).unwrap().len(), 2);
}

/// The server doesn't have to say how long a login lasts, or give another refresh token.
#[test]
fn what_a_renewal_does_not_say_stays() {
    for expires_in in [None, Some(0), Some(-5)] {
        let sign_in = login(move |_| {
            Ok(Some(Tokens {
                access_token: Some("new".into()),
                expires_in,
                ..Tokens::default()
            }))
        });
        assert_eq!(bearer(sent(&sign_in, Some("old"))).as_deref(), Some("new"));
        assert_eq!(held(&sign_in), both("new", "refresh"));
        assert_eq!(sign_in.known().expires_at, None);
        // Without an end it isn't renewed ahead of it.
        at(&sign_in, NOW + 1000 * HOUR);
        assert_eq!(bearer(sent(&sign_in, None)).as_deref(), Some("new"));
    }
}

#[test]
fn an_end_beyond_all_time_is_the_last_moment() {
    let sign_in = login(is_never_asked);
    sign_in.sign_in(Fresh {
        tokens: Tokens {
            access_token: Some("token".into()),
            expires_in: Some(i64::MAX),
            ..Tokens::default()
        },
        ..Fresh::default()
    });
    assert_eq!(sign_in.known().expires_at, Some(LAST_MOMENT));
}

#[test]
fn a_refused_token_that_another_request_renewed_already_is_not_renewed_again() {
    let sign_in = login(|_| tokens("new"));
    assert_eq!(bearer(sent(&sign_in, Some("old"))).as_deref(), Some("new"));
    let late = login(is_never_asked);
    assert_eq!(bearer(sent(&late, Some("older"))).as_deref(), Some("old"));
}

#[test]
fn a_login_without_a_refresh_token_is_never_renewed() {
    let sign_in = login(is_never_asked);
    sign_in.sign_in(Fresh {
        tokens: Tokens {
            access_token: Some("token".into()),
            expires_in: Some(1),
            ..Tokens::default()
        },
        ..Fresh::default()
    });
    assert_eq!(
        bearer(sent(&sign_in, Some("token"))).as_deref(),
        Some("token")
    );
}

/// The server may take a refresh token once only.
#[test]
fn many_requests_share_one_renewal() {
    let asked = Arc::new(AtomicUsize::new(0));
    let count = asked.clone();
    let sign_in = login(move |refresh_token| {
        assert_eq!(refresh_token, "refresh");
        count.fetch_add(1, Ordering::Relaxed);
        std::thread::sleep(Duration::from_millis(100));
        tokens("new")
    });
    std::thread::scope(|scope| {
        let ask = || bearer(sent(&sign_in, Some("old")));
        let requests: Vec<_> = (0..20).map(|_| scope.spawn(ask)).collect();
        for request in requests {
            assert_eq!(request.join().unwrap().as_deref(), Some("new"));
        }
    });
    assert_eq!(asked.load(Ordering::Relaxed), 1);
}

/// A crash right after a call would otherwise lose the only refresh token that still works.
#[test]
fn a_renewed_login_is_saved_before_the_waiting_requests_go_on() {
    let sign_in = login(|_| tokens("new"));
    let (saving, is_saving) = channel();
    let (save, may_save) = channel::<()>();
    let may_save = Mutex::new(may_save);
    let owner = Listener::of(&sign_in, move || {
        saving.send(()).unwrap();
        may_save.lock().unwrap().recv().unwrap();
    });
    std::thread::scope(|scope| {
        let ask = || bearer(sent(&sign_in, Some("old")));
        let requests: Vec<_> = (0..3).map(|_| scope.spawn(ask)).collect();
        is_saving.recv().unwrap();
        std::thread::sleep(Duration::from_millis(100));
        assert!(requests.iter().all(|request| !request.is_finished()));
        save.send(()).unwrap();
        for request in requests {
            assert_eq!(request.join().unwrap().as_deref(), Some("new"));
        }
    });
    assert_eq!(owner.heard(), ["refresh of key became next, new"]);
}

/// Whoever leaves while the server thinks loses nothing for the others: the renewal goes on.
#[test]
fn a_renewal_goes_on_when_the_page_that_asked_is_left() {
    let (asking, is_asked) = channel();
    let (answer, answered) = channel::<()>();
    let (asking, answered) = (Mutex::new(asking), Mutex::new(answered));
    let sign_in = login(move |_| {
        asking.lock().unwrap().send(()).unwrap();
        answered.lock().unwrap().recv().unwrap();
        tokens("new")
    });
    let owner = Listener::of(&sign_in, || ());
    let left = Stop::default();
    std::thread::scope(|scope| {
        let first = scope.spawn(|| sign_in.headers(&ActingAs::Current, &left, Some("old")));
        is_asked.recv().unwrap();
        // It waits for its turn, and leaves without having asked the server.
        let queued = scope.spawn(|| sign_in.headers(&ActingAs::Current, &left, Some("old")));
        let second = scope.spawn(|| bearer(sent(&sign_in, Some("old"))));
        left.stop();
        assert!(matches!(first.join().unwrap(), Err(NoLogin::Stopped)));
        assert!(matches!(queued.join().unwrap(), Err(NoLogin::Stopped)));
        assert!(owner.heard().is_empty());
        answer.send(()).unwrap();
        assert_eq!(second.join().unwrap().as_deref(), Some("new"));
    });
    assert!(is_asked.try_recv().is_err());
    assert_eq!(owner.heard().len(), 1);
}

/// What the renewal of a login comes to when `meanwhile` happens before the server answers.
fn renewed_while(meanwhile: fn(&SignIn), answer: fn() -> Answered) -> (Arc<SignIn>, Vec<String>) {
    let itself = Arc::<OnceLock<Arc<SignIn>>>::default();
    let place = itself.clone();
    let sign_in = login(move |_| {
        meanwhile(place.get().unwrap());
        answer()
    });
    assert!(itself.set(sign_in.clone()).is_ok());
    let owner = Listener::of(&sign_in, || ());
    let _ = sent(&sign_in, Some("old"));
    (sign_in, owner.heard())
}

fn another_account(sign_in: &SignIn) {
    let tokens = Tokens {
        access_token: Some("other".into()),
        refresh_token: Some("other-refresh".into()),
        expires_in: Some(3600),
        user: None,
    };
    sign_in.sign_in(Fresh {
        tokens,
        ..Fresh::default()
    });
}

/// The new tokens are worth nothing to the one who acts now, but the account that asked may still be saved. The owner hears
/// whose they are, and decides.
#[test]
fn a_late_renewal_never_touches_whoever_signed_in_meanwhile() {
    let (sign_in, heard) = renewed_while(another_account, || tokens("new"));
    assert_eq!(held(&sign_in), both("other", "other-refresh"));
    assert_eq!(heard, ["refresh of key became next, new"]);
}

#[test]
fn a_late_renewal_never_brings_back_whoever_signed_out() {
    let (sign_in, heard) = renewed_while(SignIn::forget, || tokens("new"));
    assert_eq!(held(&sign_in), (None, None));
    assert!(!sign_in.known().is_signed_in);
    assert_eq!(heard, ["refresh of key became next, new"]);
}

#[test]
fn a_late_refusal_ends_nobody_elses_session() {
    let (sign_in, heard) = renewed_while(another_account, || refused(401));
    assert_eq!(held(&sign_in), both("other", "other-refresh"));
    let (_, after_signing_out) = renewed_while(SignIn::forget, || refused(401));
    assert_eq!(
        [heard, after_signing_out],
        [Vec::<String>::new(), Vec::new()]
    );
}

#[test]
fn another_profile_keeps_the_renewed_login() {
    let choose = |sign_in: &SignIn| sign_in.use_profile(Some("child".into()), None);
    let (sign_in, _) = renewed_while(choose, || tokens("new"));
    assert_eq!(held(&sign_in), both("new", "next"));
    assert_eq!(sign_in.known().profile.as_deref(), Some("child"));
}

/// Not the outage of a server, a proxy's page, or an answer without a login.
#[test]
fn a_renewal_that_fails_keeps_the_login() {
    let unreadable = || {
        let Err(ApiError::Refused(mut refusal)) = refused(403) else {
            panic!()
        };
        refusal.unreadable = true;
        Err(ApiError::Refused(refusal))
    };
    let answers: [fn() -> Answered; 7] = [
        || refused(500),
        || refused(404),
        || refused(429),
        unreadable,
        || Err(ApiError::NoAnswer(crate::http_request::Failure::Timeout)),
        || Ok(None),
        || Ok(Some(Tokens::default())),
    ];
    for answer in answers {
        let (sign_in, heard) = renewed_while(|_| (), answer);
        assert_eq!(held(&sign_in), both("old", "refresh"));
        assert!(heard.is_empty());
        // The next request tries again.
        assert!(sent(&sign_in, Some("old")).is_err());
    }
}

#[test]
fn a_saved_refresh_token_signs_in_without_anything_else() {
    let sign_in = login(|refresh_token| match refresh_token {
        "good" => tokens("new"),
        "bad" => refused(401),
        _ => refused(500),
    });
    let owner = Listener::of(&sign_in, || ());
    sign_in.forget();
    assert!(sign_in.resume("lost".into()).is_err());
    assert!(!sign_in.resume("bad".into()).unwrap());
    assert!(matches!(sent(&sign_in, None), Err(NoLogin::Over)));
    assert!(sign_in.resume("good".into()).unwrap());
    assert_eq!(held(&sign_in), both("new", "next"));
    assert_eq!(bearer(sent(&sign_in, None)).as_deref(), Some("new"));
    assert_eq!(owner.heard(), ["ended", "good of nobody became next, new"]);
}

/// Two logins renew at the same time: each has its own turn.
#[test]
fn a_login_does_not_wait_for_another_ones_renewal() {
    let (answer, answered) = sync_channel::<()>(1);
    let answered = Mutex::new(answered);
    let slow = login(move |_| {
        answered.lock().unwrap().recv().unwrap();
        tokens("slow")
    });
    std::thread::scope(|scope| {
        let first = scope.spawn(|| bearer(sent(&slow, Some("old"))));
        let quick = login(|_| tokens("quick"));
        assert_eq!(bearer(sent(&quick, Some("old"))).as_deref(), Some("quick"));
        answer.send(()).unwrap();
        assert_eq!(first.join().unwrap().as_deref(), Some("slow"));
    });
}
