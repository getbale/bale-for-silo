use std::sync::mpsc::channel;
use std::time::Duration;

use super::*;

#[test]
fn only_the_servers_own_refusal_ends_the_session() {
    for status in [400, 401, 403] {
        let sign_in = login(move |_| refused(status));
        let owner = Listener::of(&sign_in, || ());
        let failed = sent(&sign_in, Some("old"));
        // Whoever asked hears what the server said, everybody after it that the session is over.
        assert!(
            matches!(failed, Err(NoLogin::Failed(ApiError::Refused(it))) if it.status == status)
        );
        assert!(matches!(sent(&sign_in, None), Err(NoLogin::Over)));
        assert_eq!(owner.heard(), ["ended"]);
        let known = sign_in.known();
        assert_eq!((known.is_signed_in, known.profile), (false, None));
        assert!(sign_in.headers_at_hand(&ActingAs::Current).is_none());
    }
}

/// The sign-in page is there before a page could show an error of its own.
#[test]
fn no_request_fails_before_the_end_is_shown() {
    let sign_in = login(|_| refused(401));
    let (ending, has_ended) = channel();
    let (show, shown) = channel::<()>();
    let shown = Mutex::new(shown);
    let login = Arc::downgrade(&sign_in);
    let owner = Listener::of(&sign_in, move || {
        // It is forgotten already.
        assert!(!login.upgrade().unwrap().known().is_signed_in);
        ending.send(()).unwrap();
        shown.lock().unwrap().recv().unwrap();
    });
    std::thread::scope(|scope| {
        let mut requests: Vec<_> = (0..4)
            .map(|_| scope.spawn(|| sent(&sign_in, Some("old"))))
            .collect();
        has_ended.recv().unwrap();
        // A new one waits as well.
        requests.push(scope.spawn(|| sent(&sign_in, None)));
        std::thread::sleep(Duration::from_millis(100));
        assert!(requests.iter().all(|request| !request.is_finished()));
        // Whoever leaves doesn't wait for it.
        let left = Stop::default();
        left.stop();
        let gone = sign_in.headers(&ActingAs::Current, &left, None);
        assert!(matches!(gone, Err(NoLogin::Stopped)));
        show.send(()).unwrap();
        for request in requests {
            assert!(request.join().unwrap().is_err());
        }
    });
    assert_eq!(owner.heard(), ["ended"]);
}

#[test]
fn signing_in_again_starts_a_new_session() {
    let sign_in = login(|_| refused(401));
    assert!(sent(&sign_in, Some("old")).is_err());
    sign_in.restore(saved());
    assert_eq!(bearer(sent(&sign_in, None)).as_deref(), Some("old"));
}

/// Signing out is no end: requests go on without a login, and the server's refusal is their answer.
#[test]
fn signing_out_tells_nobody() {
    let sign_in = login(is_never_asked);
    let owner = Listener::of(&sign_in, || ());
    sign_in.forget();
    assert_eq!(token(&sent(&sign_in, None).unwrap()), None);
    assert!(owner.heard().is_empty());
}

#[test]
fn an_owner_that_fails_does_not_hold_the_requests_for_ever() {
    let sign_in = login(|_| refused(401));
    Listener::of(&sign_in, || panic!("the page could not be opened"));
    let request = sign_in.clone();
    let failed = std::thread::spawn(move || {
        let stop = Stop::default();
        std::thread::scope(|scope| {
            let first = scope.spawn(|| request.headers(&ActingAs::Current, &stop, Some("old")));
            std::thread::sleep(Duration::from_millis(300));
            // Its own answer never comes: the renewal's thread is gone.
            stop.stop();
            first.join().unwrap().is_err()
        })
    });
    assert!(failed.join().unwrap());
    assert!(matches!(sent(&sign_in, None), Err(NoLogin::Over)));
}

#[test]
fn a_page_and_the_player_hear_different_things_of_a_missing_login() {
    let over = || NoLogin::Over;
    let refused_renewal = || {
        let Err(error) = refused(401) else { panic!() };
        NoLogin::Failed(error)
    };
    for why in [
        over(),
        refused_renewal(),
        NoLogin::Empty,
        NoLogin::OtherViewer,
    ] {
        assert!(matches!(why.for_page(), ApiError::Unreadable));
    }
    let silent = || NoLogin::Failed(ApiError::NoAnswer(crate::http_request::Failure::Tls));
    for error in [silent().for_page(), silent().for_player()] {
        let other = crate::http_request::Failure::Other as u32;
        assert!(matches!(error, ApiError::NoAnswer(failure) if failure as u32 == other));
    }
    assert!(matches!(NoLogin::Stopped.for_page(), ApiError::Stopped));
    // Another viewer watches: that ends whatever this one still wanted.
    assert!(matches!(
        NoLogin::OtherViewer.for_player(),
        ApiError::Stopped
    ));
    for why in [over(), refused_renewal()] {
        let error = why.for_player();
        assert!(!error.is_login_rejected());
        assert!(matches!(error, ApiError::Refused(refusal) if refusal.status == 401));
    }
    assert!(matches!(NoLogin::Empty.for_player(), ApiError::Unreadable));
}
