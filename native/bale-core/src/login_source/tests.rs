use std::sync::mpsc::{Receiver, Sender, channel};

use super::*;
use crate::test_http::{Reply, Request, TestServer};

/// Plays C#: gives the answers in their order and notes what it was asked.
struct Host {
    asked: Mutex<Vec<Option<String>>>,
    answers: Mutex<Receiver<&'static str>>,
}

extern "C" fn ask(
    context: *mut c_void,
    question: *const Question,
    rejected: *const u8,
    len: usize,
) {
    // SAFETY: the test keeps its host until every call has ended.
    let host = unsafe { &*context.cast_const().cast::<Host>() };
    let rejected = (!rejected.is_null()).then(|| {
        // SAFETY: the token is readable during this call.
        let token = unsafe { bytes(rejected, len) }.unwrap();
        String::from_utf8(token.to_vec()).unwrap()
    });
    host.asked.lock().unwrap().push(rejected);
    let question = question as usize;
    if let Ok(answer) = host.answers.lock().unwrap().try_recv() {
        // From another thread, as C# does.
        std::thread::spawn(move || {
            // SAFETY: the question is answered once, with a readable text.
            unsafe { bale_core_api_login(question as *const _, answer.as_ptr(), answer.len()) };
        });
    }
}

fn host() -> (&'static Host, Sender<&'static str>) {
    let (sender, receiver) = channel();
    let host = Host {
        asked: Mutex::default(),
        answers: Mutex::new(receiver),
    };
    (Box::leak(Box::new(host)), sender)
}

fn session(server: &TestServer, host: &'static Host) -> ApiSession {
    let session = ApiSession::new(server.base.trim_end_matches('/').to_owned());
    let context = std::ptr::from_ref(host).cast_mut().cast();
    // SAFETY: the session is open, and the host is never freed.
    let set = unsafe { bale_core_api_set_login(&session, Some(ask), context) };
    assert_eq!(set, 0);
    session
}

const OLD: &str = r#"[["Authorization","Bearer old"]]"#;
const NEW: &str = r#"[["Authorization","Bearer new"]]"#;

/// Answers only the new token.
fn guarded(request: &Request) -> Reply {
    let bearer = request
        .headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("authorization"));
    let status = if bearer.is_some_and(|(_, value)| value == "Bearer new") {
        200
    } else {
        401
    };
    Reply::Full {
        status,
        headers: Vec::new(),
        body: b"[]".to_vec(),
    }
}

fn read(session: &ApiSession, stop: &Stop) -> Result<Vec<u8>, ApiError> {
    session.with_login(stop, |api| api.get_bytes("/x", &[]))
}

#[test]
fn a_call_brings_the_headers_of_the_moment() {
    let server = TestServer::start(guarded);
    let (host, answers) = host();
    answers.send(NEW).unwrap();
    assert_eq!(
        read(&session(&server, host), &Stop::default()).unwrap(),
        b"[]"
    );
    assert_eq!(*host.asked.lock().unwrap(), [None]);
}

#[test]
fn a_refused_login_is_renewed_once() {
    let server = TestServer::start(guarded);
    let (host, answers) = host();
    let session = session(&server, host);
    answers.send(OLD).unwrap();
    answers.send(NEW).unwrap();
    assert_eq!(read(&session, &Stop::default()).unwrap(), b"[]");
    assert_eq!(*host.asked.lock().unwrap(), [None, Some("old".to_owned())]);

    for answer in [OLD, OLD] {
        answers.send(answer).unwrap();
    }
    assert!(
        read(&session, &Stop::default())
            .unwrap_err()
            .is_login_rejected()
    );
    assert_eq!(host.asked.lock().unwrap().len(), 4);
}

#[test]
fn without_a_login_to_renew_the_refusal_stands() {
    let server = TestServer::start(guarded);
    let (host, answers) = host();
    let session = session(&server, host);
    // Nobody is signed in.
    answers.send("[]").unwrap();
    assert!(
        read(&session, &Stop::default())
            .unwrap_err()
            .is_login_rejected()
    );
    // Signed out while the login was being renewed.
    answers.send(OLD).unwrap();
    answers.send("[]").unwrap();
    assert!(
        read(&session, &Stop::default())
            .unwrap_err()
            .is_login_rejected()
    );
    assert_eq!(host.asked.lock().unwrap().len(), 3);
}

#[test]
fn a_question_that_has_no_headers_ends_the_call() {
    let server = TestServer::start(guarded);
    let (host, answers) = host();
    let session = session(&server, host);
    answers.send(r#""network""#).unwrap();
    assert!(matches!(
        read(&session, &Stop::default()),
        Err(ApiError::NoAnswer(_))
    ));
    for answer in [r#""other""#, "nonsense", ""] {
        answers.send(answer).unwrap();
        assert!(matches!(
            read(&session, &Stop::default()),
            Err(ApiError::Unreadable)
        ));
    }
    assert!(server.requests().is_empty());
}

#[test]
fn a_stop_ends_the_wait_for_an_answer() {
    let server = TestServer::start(guarded);
    let (host, _answers) = host();
    let session = session(&server, host);
    let stop = Stop::default();
    std::thread::scope(|scope| {
        let call = scope.spawn(|| read(&session, &stop));
        while host.asked.lock().unwrap().is_empty() {
            std::thread::yield_now();
        }
        stop.stop();
        assert!(matches!(call.join().unwrap(), Err(ApiError::Stopped)));
    });
}

/// As C# answers while the login is good: before the question returns.
extern "C" fn answer_at_once(_: *mut c_void, question: *const Question, _: *const u8, _: usize) {
    // SAFETY: the question is answered once, with a readable text.
    unsafe { bale_core_api_login(question, OLD.as_ptr(), OLD.len()) };
}

#[test]
fn what_is_remembered_is_looked_up_with_a_login_that_is_there_at_once() {
    let bearer = |api: Api| Some(api.headers[0].1.clone());
    let session = ApiSession::new(String::new());
    assert_eq!(session.at_hand(bearer), None);
    // SAFETY: the session is open, and the answer needs no context.
    let set =
        unsafe { bale_core_api_set_login(&session, Some(answer_at_once), std::ptr::null_mut()) };
    assert_eq!(set, 0);
    assert_eq!(session.at_hand(bearer).as_deref(), Some("Bearer old"));

    // C# has to renew the login first, or has none.
    let server = TestServer::start(guarded);
    let (host, answers) = host();
    let session = self::session(&server, host);
    assert_eq!(session.at_hand(bearer), None);
    answers.send(r#""other""#).unwrap();
    assert_eq!(session.at_hand(bearer), None);
}
