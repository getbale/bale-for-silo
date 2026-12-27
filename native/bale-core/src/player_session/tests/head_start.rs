//! What the server offers, asked for before the rest of a start is known: the same questions as without it, in the same
//! order, the first one earlier.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::player::*;
use crate::api::{ApiError, Stop};
use crate::player_session::error::SessionError;
use crate::player_session::head_start::{HeadStart, offer};
use crate::test_http::{Reply, TestServer};

const HEAD_START: &str = "head_start";

fn head_start() -> Value {
    json!({ "ask": HEAD_START })
}

fn offer_after(head_start: Option<u64>) -> Value {
    json!({ "ask": "offer", "head_start": head_start, "starts": null })
}

fn is_stopped(answer: Result<Value, SessionError>) -> bool {
    matches!(answer, Err(SessionError::Api(ApiError::Stopped)))
}

/// Answers the first, second … question for the offer.
fn offering(answer: impl Fn(usize) -> Reply + Send + Sync + 'static) -> TestServer {
    let asked = AtomicUsize::new(0);
    TestServer::start(move |_| answer(asked.fetch_add(1, Ordering::AcqRel) + 1))
}

fn wait_for_requests(server: &TestServer, count: usize) {
    let end = Instant::now() + Duration::from_secs(10);
    while server.requests().len() < count && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(server.requests().len(), count);
}

#[test]
fn a_start_takes_the_answer_that_was_asked_for_early() {
    let server = offering(|_| reply(200, capabilities()));
    let player = Player::without_journal(&server, NEVER);
    let early = player.ask(head_start());
    player.answer(early).unwrap();
    // The session's services and the start both take it.
    for _ in 0..2 {
        let offer = player.run(offer_after(Some(early))).unwrap();
        assert_eq!(offer["is_early"], true);
        assert_eq!(offer["capabilities"]["installation_id"], "installation");
        assert!(offer["took_ms"].as_f64().unwrap() > 0.0);
    }
    assert_eq!(server.requests().len(), 1);
    let offer = player.run(offer_after(None)).unwrap();
    assert_eq!(offer["is_early"], false);
    assert_eq!(server.requests().len(), 2);
}

#[test]
fn an_answer_that_is_on_its_way_is_waited_for() {
    let (answer, answers) = channel::<()>();
    let answers = std::sync::Mutex::new(answers);
    let server = offering(move |_| {
        answers.lock().unwrap().recv().unwrap();
        reply(200, capabilities())
    });
    let player = Player::without_journal(&server, NEVER);
    let early = player.ask(head_start());
    let start = player.ask(offer_after(Some(early)));
    std::thread::sleep(Duration::from_millis(150));
    assert_eq!(server.requests().len(), 1);
    answer.send(()).unwrap();
    assert_eq!(player.answer(start).unwrap()["is_early"], true);
    assert_eq!(server.requests().len(), 1);
}

#[test]
fn a_failed_question_is_nobodys_failure_and_the_start_asks_itself() {
    let server = offering(|asked| match asked {
        1 => {
            std::thread::sleep(Duration::from_millis(300));
            problem(500, "internal_error", Value::Null)
        }
        _ => reply(200, capabilities()),
    });
    let player = Player::without_journal(&server, NEVER);
    let early = player.ask(head_start());
    player.answer(early).unwrap();
    let offer = player.run(offer_after(Some(early))).unwrap();
    assert_eq!(offer["is_early"], false);
    // The log says how long the start's own question took.
    assert!(offer["took_ms"].as_f64().unwrap() < 300.0);
    assert_eq!(server.requests().len(), 2);
}

#[test]
fn the_answer_to_the_starts_own_question_counts() {
    let server = offering(|asked| match asked {
        1 => problem(500, "first", Value::Null),
        _ => problem(403, "second", Value::Null),
    });
    let player = Player::without_journal(&server, NEVER);
    let early = player.ask(head_start());
    match player.run(offer_after(Some(early))) {
        Err(SessionError::Api(ApiError::Refused(refusal))) => assert_eq!(refusal.status, 403),
        _ => panic!("the server refused"),
    }
}

#[test]
fn an_answer_counts_for_half_a_minute() {
    for (age, counts) in [(29_500, true), (30_000, false)] {
        let server = offering(|_| reply(200, capabilities()));
        let (connection, ..) = connection(&server);
        let mut early = HeadStart::new(Arc::new(Stop::default()));
        early.run(&connection);
        early.age(Duration::from_millis(age));
        let offer = offer(&connection, &Stop::default(), Some(&early));
        assert_eq!(offer.ok().unwrap().is_early, counts, "{age} ms");
        assert_eq!(server.requests().len(), if counts { 1 } else { 2 });
    }
}

/// The question never got its answer: `run` wasn't called.
#[test]
fn an_old_question_without_an_answer_is_not_waited_for() {
    let server = offering(|_| reply(200, capabilities()));
    let (connection, ..) = connection(&server);
    let mut early = HeadStart::new(Arc::new(Stop::default()));
    early.age(Duration::from_secs(30));
    let offer = offer(&connection, &Stop::default(), Some(&early));
    assert!(!offer.ok().unwrap().is_early);
}

#[test]
fn nothing_is_asked_once_the_player_is_left() {
    // The answer is there, a busy server would be asked again, or nothing comes.
    for answer in [200, 503, 0] {
        let server = offering(move |_| match answer {
            200 => reply(200, capabilities()),
            503 => busy(),
            _ => Reply::Stalled {
                body: vec![b' '; 10],
                sent: 1,
                hold: Duration::from_secs(1),
            },
        });
        let player = Player::without_journal(&server, NEVER);
        let early = player.ask(head_start());
        wait_for_requests(&server, 1);
        let services = player.ask(offer_after(Some(early)));
        if answer == 200 {
            player.answer(services).unwrap();
        }
        player.call_off(early);
        if answer != 200 {
            assert!(is_stopped(player.answer(services)), "{answer}");
        }
        assert!(is_stopped(player.run(offer_after(Some(early)))), "{answer}");
        // Longer than the busy server asked for.
        std::thread::sleep(Duration::from_millis(1200));
        assert_eq!(server.requests().len(), 1, "{answer}");
    }
}

fn busy() -> Reply {
    Reply::Full {
        status: 503,
        headers: vec![("Retry-After".to_owned(), "1".to_owned())],
        body: b"{}".to_vec(),
    }
}

#[test]
fn a_start_that_is_called_off_does_not_wait_for_the_early_answer() {
    let (_answer, answers) = channel::<()>();
    let answers = std::sync::Mutex::new(answers);
    let server = offering(move |_| {
        let _ = answers.lock().unwrap().recv_timeout(Duration::from_secs(5));
        reply(200, capabilities())
    });
    let player = Player::without_journal(&server, NEVER);
    let early = player.ask(head_start());
    let start = player.ask(offer_after(Some(early)));
    let asked = Instant::now();
    player.call_off(start);
    assert!(is_stopped(player.answer(start)));
    assert!(asked.elapsed() < Duration::from_secs(2));
}

#[test]
fn an_answer_does_not_count_once_another_viewer_watches() {
    let server = offering(|_| reply(200, capabilities()));
    let player = Player::without_journal(&server, NEVER);
    let early = player.ask(head_start());
    player.answer(early).unwrap();
    player.is_current.store(false, Ordering::Release);
    assert!(is_stopped(player.run(offer_after(Some(early)))));
}

/// The first gone ones would otherwise be kept as long as the viewer.
#[test]
fn a_head_start_that_is_not_known_is_none() {
    let server = offering(|_| reply(200, capabilities()));
    let player = Player::without_journal(&server, NEVER);
    let offer = player.run(offer_after(Some(77))).unwrap();
    assert_eq!(offer["is_early"], false);
}
