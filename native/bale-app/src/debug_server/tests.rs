use std::cell::RefCell;

use bale_core::app_log::Moment;

use super::answer::{BAD_REQUEST, FAILED, OK};
use super::*;

#[derive(Default)]
struct Fake {
    history: History,
    asked: RefCell<Vec<String>>,
    has_no_host: bool,
}

impl Around for Fake {
    fn log_since(&self, since: i64) -> (Vec<String>, i64) {
        let lines = (since + 1..=3).map(|n| format!("line {n}")).collect();
        (lines, 3)
    }

    fn history(&self) -> &History {
        &self.history
    }

    fn ask_host(&self, request: &Request) -> Option<Answer> {
        if self.has_no_host {
            return None;
        }
        self.asked.borrow_mut().push(request.json().to_string());
        Some(match request.method.as_str() {
            "PANIC" => panic!("a command"),
            "GET" => Answer::ok("host\n"),
            _ => Answer::text(NOT_FOUND, ""),
        })
    }
}

fn ask(around: &Fake, line: &str) -> (String, String) {
    let answer = answer(&format!("{line} HTTP/1.1"), around);
    let (status, text) = answer.read();
    (status.to_owned(), text.to_owned())
}

fn said(status: &str, text: &str) -> (String, String) {
    (status.to_owned(), text.to_owned())
}

#[test]
fn a_line_without_an_address_is_no_request() {
    let answer = answer("GET", &Fake::default());
    assert_eq!(answer.read(), (BAD_REQUEST, "bad request\n"));
}

#[test]
fn the_log_is_read_from_a_number_on() {
    let around = Fake::default();
    let all = said(OK, "3\nline 1\nline 2\nline 3\n");
    assert_eq!(ask(&around, "GET /log"), all);
    assert_eq!(ask(&around, "GET /log?since=x"), all);
    assert_eq!(ask(&around, "GET /log?since=2"), said(OK, "3\nline 3\n"));
    assert_eq!(ask(&around, "GET /log/?since=3"), said(OK, "3\n"));
}

#[test]
fn the_history_is_read_by_count() {
    let around = Fake::default();
    assert_eq!(ask(&around, "GET /navlog"), said(OK, ""));
    let at = Moment {
        ticks: 0,
        offset_minutes: 0,
    };
    for n in 0..60 {
        around.history.add(at, "page", &n.to_string());
    }
    let lines = |line: &str| ask(&around, line).1.lines().count();
    assert_eq!(lines("GET /navlog"), 50);
    assert_eq!(lines("GET /navlog?n=1"), 1);
    assert_eq!(lines("GET /navlog?n=200"), 60);
    let refused = said(BAD_REQUEST, "navlog n must be 1 to 200 (default 50)\n");
    for query in [
        "n=0", "n=201", "n=-1", "n=", "n=%202", "n=+2", "n=1&x=1", "x=1",
    ] {
        assert_eq!(ask(&around, &format!("GET /navlog?{query}")), refused);
    }
}

#[test]
fn what_is_not_answered_here_goes_to_the_host() {
    let around = Fake::default();
    assert_eq!(ask(&around, "GET /caps?only=gpu"), said(OK, "host\n"));
    assert_eq!(
        *around.asked.borrow(),
        [r#"{"method":"GET","path":"/caps","query":{"only":"gpu"},"raw":"only=gpu"}"#]
    );
    let routes = said(NOT_FOUND, &routes::unknown());
    // The host doesn't know it either.
    assert_eq!(ask(&around, "PUT /caps"), routes);
    assert_eq!(ask(&around, "GET /nothing"), routes);
    assert_eq!(ask(&around, "GET /"), routes);
    assert_eq!(around.asked.borrow().len(), 2);
}

#[test]
fn a_program_without_a_host_says_what_it_lacks() {
    let around = Fake {
        has_no_host: true,
        ..Fake::default()
    };
    let lacks = said(NOT_FOUND, "this build doesn't have /caps\n");
    assert_eq!(ask(&around, "GET /caps"), lacks);
    let routes = said(NOT_FOUND, &routes::unknown());
    assert_eq!(ask(&around, "GET /nothing"), routes);
}

#[test]
fn a_key_that_comes_twice_does_nothing() {
    let around = Fake::default();
    let refused = said(BAD_REQUEST, "query keys must appear at most once\n");
    assert_eq!(ask(&around, "POST /ffmpeg-tune?a=1&a=1"), refused);
    assert_eq!(ask(&around, "GET /navlog?n=1&n=2"), refused);
    assert!(around.asked.borrow().is_empty());
    // Where it did no harm it does none now.
    assert_eq!(ask(&around, "GET /caps?a=1&a=2"), said(OK, "host\n"));
}

#[test]
fn a_panic_is_a_failed_command() {
    let failed = said(FAILED, "debug command failed hr=0x8000FFFF\n");
    assert_eq!(ask(&Fake::default(), "PANIC /caps"), failed);
}
