//! What a press becomes for every answer there can be: how often it is sent, what the page says, and whether it reads the
//! title again. The samples are what the app's first version made of them.

use bale_core::session_memory::Memory;

use super::*;

/// An answer (its status, its content type, its body), and how each button's press ends with it: "done", "unconfirmed",
/// "failed" for the page's own words, or the server's words. None: such an answer never comes to that button.
type Sample = (u16, Option<String>, String, [Option<String>; 4]);

/// A button: the title it is for, and what it says when the server may have acted and when it didn't.
struct Button {
    title: fn() -> Library,
    unconfirmed: &'static str,
    failed: &'static str,
    /// The title is read again once the server may have acted.
    reads: bool,
}

const FAILED_FOLLOW: &str = "Failed to update notification";

const BUTTONS: [Button; 4] = [
    Button {
        title: library,
        unconfirmed: "We couldn't confirm the request. Check My Requests before trying again.",
        failed: "Failed to submit request",
        reads: true,
    },
    Button {
        title: || requested("pending"),
        unconfirmed: "We couldn't confirm the cancellation. Refresh your requests to check it.",
        failed: "Couldn't cancel the request",
        reads: true,
    },
    Button {
        title: || theirs(false),
        unconfirmed: "",
        failed: FAILED_FOLLOW,
        reads: false,
    },
    Button {
        title: || theirs(true),
        unconfirmed: "",
        failed: FAILED_FOLLOW,
        reads: false,
    },
];

fn samples() -> Vec<Sample> {
    let text = include_str!("../../../tests/data/request-presses.json");
    let rows: Vec<Sample> = serde_json::from_str(text).unwrap();
    assert_eq!(rows.len(), 172);
    rows
}

fn reply(status: u16, content_type: Option<&str>, body: &str) -> Reply {
    let headers = content_type.map(|name| ("Content-Type".to_owned(), name.to_owned()));
    let has_body = !matches!(status, 204 | 304);
    Reply::Full {
        status,
        headers: headers.into_iter().collect(),
        body: body
            .as_bytes()
            .iter()
            .copied()
            .filter(|_| has_body)
            .collect(),
    }
}

/// `visit` starts again as a new viewer's, on the server that is there.
fn assert_ends(visit: &mut Visit, button: &Button, sample: &Sample, end: &str) {
    let (status, content_type, body, _) = sample;
    let case = format!("{status} {content_type:?} {body}: {end}");
    visit.leave();
    visit.waiting.clear();
    visit.memory = Memory::default();
    visit.page = RequestTitlePage::new(start());
    learn(visit, VIEWER);
    visit.is_slow = false;
    visit.enter();
    give_day(visit);
    visit.is_slow = true;
    asked(visit);
    let before = changes(visit).len();
    let (code, name, text) = (*status, content_type.clone(), body.clone());
    visit.library().change = Box::new(move || reply(code, name.as_deref(), &text));
    visit.select();
    visit.answer();
    give_day(visit);
    let (alert_, may_have_acted) = match end {
        "done" => ("", true),
        "unconfirmed" => (button.unconfirmed, true),
        "failed" => (button.failed, false),
        words => (words, false),
    };
    assert_eq!(alert(visit), alert_, "{case}");
    assert_eq!(changes(visit).len(), before + 1, "{case}");
    let reads = usize::from(button.reads && may_have_acted);
    assert_eq!(visit.waiting.len(), reads, "{case}");
    let has_toast = end == "done" && !button.reads;
    assert_eq!(asked(visit).len(), usize::from(has_toast), "{case}");
}

fn assert_all_end(at: usize) {
    let button = &BUTTONS[at];
    let mut visit = before((button.title)());
    for sample in samples() {
        if let Some(end) = &sample.3[at] {
            assert_ends(&mut visit, button, &sample, end);
        }
    }
}

#[test]
fn a_request_ends_as_the_answer_says() {
    assert_all_end(0);
}

#[test]
fn a_cancellation_ends_as_the_answer_says() {
    assert_all_end(1);
}

#[test]
fn a_follow_ends_as_the_answer_says() {
    assert_all_end(2);
}

#[test]
fn the_end_of_a_follow_ends_as_the_answer_says() {
    assert_all_end(3);
}
