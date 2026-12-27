//! The code that somebody approves on a phone.

use std::time::Duration;

use ui::icon::Icon;
use ui::signin_content::{Code, Gap};

use super::*;

const START: &str = "/api/v2/auth/device/start";
const POLL: &str = "/api/v2/auth/device/poll";
const CANCEL: &str = "/api/v2/auth/device/cancel";

const SCAN: &str = "Scan the code with your phone, or go to silo.example/activate and enter it.";
const HINT: &str =
    "Have Silo on your phone? Open it on the same Wi\u{2011}Fi to sign in this Xbox.";

fn with_poll(poll: Value) -> Silo {
    Silo {
        poll: (200, poll),
        ..Silo::default()
    }
}

/// The server has said this of the first code.
fn polled(poll: Value) -> Visit {
    let mut visit = sign_in(Opens::Login, with_poll(poll));
    visit.time_up();
    visit
}

/// What the server gives for the next code.
fn next_code(visit: &Visit, device: &str) {
    visit.library().code = (201, new_code(device, "9999-1111"));
}

/// Takes a login out of the requests: what the host gets.
fn handed_over(visit: &Visit) -> Vec<Value> {
    let requests = visit.asked.iter();
    let logins = requests.filter(|request| matches!(request, Request::SignedIn(_)));
    logins
        .map(|request| serde_json::to_value(request).unwrap())
        .collect()
}

// ---- The page

#[test]
fn it_shows_the_code_and_where_it_goes() {
    let mut visit = login();
    let host = visit.server.base.strip_prefix("http://").unwrap();
    let not_encrypted = format!("! {host}, Not encrypted");
    assert_eq!(
        visit.lines(),
        [
            not_encrypted.as_str(),
            "Sign in to Cinema",
            SCAN,
            HINT,
            "Sign in with a password | Change server",
        ]
    );
    let gaps: Vec<_> = visit
        .screen
        .content()
        .items
        .iter()
        .map(|it| it.gap)
        .collect();
    assert_eq!(gaps, [Gap::None, Gap::S, Gap::S, Gap::S, Gap::L]);
    assert_eq!(visit.screen.focused(), PASSWORD_BUTTON);
    assert!(visit.fields.is_empty());

    let mut code = Code {
        qr: None,
        waiting: true,
        fallback: None,
        code: "4821\u{2002}7730".into(),
        activate: "silo.example/activate".into(),
        icon: None,
        status: "Waiting for approval".into(),
        busy: true,
        mark: 0xFF4C_AF50,
        qr_name: "Scan to sign in on your phone".into(),
    };
    assert_eq!(*visit.code(), code);
    let Some(Request::QrCode { ticket, text }) = visit.asked.last() else {
        panic!("{:?}", visit.asked);
    };
    assert_eq!(text.0, "https://silo.example/activate?code=4821-7730");
    let svg = Some("<svg/>".to_owned());
    visit.told(Told::QrCode {
        ticket: *ticket,
        svg: svg.clone(),
    });
    code.qr = svg;
    code.waiting = false;
    assert_eq!(*visit.code(), code);
}

#[test]
fn a_code_without_a_picture_is_typed() {
    let mut visit = login();
    let Some(Request::QrCode { ticket, .. }) = visit.asked.last() else {
        panic!("{:?}", visit.asked);
    };
    let ticket = *ticket;
    // Another code's picture is not for this one.
    visit.told(Told::QrCode {
        ticket: ticket - 1,
        svg: Some("<svg/>".into()),
    });
    assert!(visit.code().qr.is_none() && visit.code().waiting);
    visit.told(Told::QrCode { ticket, svg: None });
    assert_eq!(
        visit.code().fallback.as_deref(),
        Some("Use the address\nand code below")
    );
    assert!(!visit.code().waiting);
}

#[test]
fn a_server_without_a_complete_link_has_its_address_in_the_picture() {
    let mut server = Silo::default();
    server.code.1["verification_uri_complete"] = json!(" ");
    let visit = sign_in(Opens::Login, server);
    let last = visit.asked.last();
    assert!(
        matches!(last, Some(Request::QrCode { text, .. }) if text.0 == "https://silo.example/activate")
    );
}

#[test]
fn before_the_code_comes_the_page_says_so() {
    let mut visit = before(Opens::Login, Silo::default());
    visit.is_slow = true;
    visit.open_login(false);
    let base = visit.server.base.clone();
    let scan = format!("Scan the code with your phone, or go to {base}/activate and enter it.");
    assert!(visit.has_line(&scan));
    let code = visit.code();
    assert_eq!(code.status, "Getting a sign-in code…");
    assert!(code.waiting && code.busy && code.code.is_empty());
    let connect = Request::Connect { address: base };
    assert_eq!(visit.asked.last(), Some(&connect));
}

#[test]
fn every_question_says_who_asks_but_the_one_about_looks() {
    let visit = login();
    assert_eq!(
        visit.paths(),
        [
            "/api/v2/theme/branding",
            "/api/v2/auth/providers",
            "/api/v2/auth/device/capability",
            START,
        ]
    );
    for request in visit.server.requests() {
        let mut headers = request.headers.iter();
        let client = headers.find(|(name, _)| name.eq_ignore_ascii_case("X-Silo-Client"));
        assert_eq!(client.is_some(), !request.target.ends_with("branding"));
    }
    let this_xbox = json!({ "device_name": "Living Room", "device_platform": "xbox" });
    assert_eq!(visit.bodies_of(START), [this_xbox]);
}

#[test]
fn the_server_names_itself() {
    let mut visit = before(Opens::Expired, Silo::default());
    visit.is_slow = true;
    visit.open_login(false);
    let host = visit
        .server
        .base
        .strip_prefix("http://")
        .unwrap()
        .to_owned();
    assert_eq!(visit.title(), format!("Sign in to {host}"));
    visit.library().branding =
        json!({ "server_name": " Cinema ", "mark_url": "/mark.svg", "accent_color": "#123456" });
    visit.answer();
    assert_eq!(visit.title(), "Sign in to Cinema");
    assert_eq!(
        visit.lines()[0],
        "! You were signed out of Cinema. Sign in again."
    );
    let base = visit.server.base.clone();
    let mut kept = visit.asked.iter();
    let kept = kept.find(|request| matches!(request, Request::KeepBranding { .. }));
    let expected = json!({ "request": "keep_branding", "address": base, "server_name": "Cinema",
        "mark_url": format!("{base}/mark.svg"), "accent_color": "#123456" });
    assert_eq!(serde_json::to_value(kept).unwrap(), expected);
}

#[test]
fn a_server_that_says_nothing_of_itself_keeps_its_name() {
    let mut visit = before(Opens::Login, Silo::default());
    visit.is_slow = true;
    let base = visit.server.base.clone();
    let mut attach = on_this_xbox(approve_http(saved(&base), &base));
    attach.sign_in.as_mut().unwrap().server_name = Some("Old name".into());
    visit.enter_as(attach);
    visit.fail(no_network());
    assert_eq!(visit.title(), "Sign in to Old name");
    assert!(
        !visit
            .asked
            .iter()
            .any(|request| matches!(request, Request::KeepBranding { .. }))
    );
}

// ---- Waiting

#[test]
fn it_is_asked_about_as_often_as_the_server_wants() {
    let seconds = Duration::from_secs;
    let mut visit = login();
    assert_eq!(visit.last_wait, seconds(5));
    assert_eq!(visit.bodies_of(POLL), [json!(null); 0]);
    visit.library().poll.1 = json!({ "status": "pending", "poll_after": 3 });
    visit.time_up();
    assert_eq!(visit.last_wait, seconds(3));
    visit.library().poll.1 = json!({ "status": "pending" });
    visit.time_up();
    assert_eq!(visit.last_wait, seconds(3));
    let asked = json!({ "device_code": "dc-1" });
    assert_eq!(visit.bodies_of(POLL), [asked.clone(), asked]);
    assert_eq!(visit.waits.len(), 1);
}

#[test]
fn an_opened_link_shows_once() {
    let mut visit = polled(json!({ "status": "pending", "opened": true }));
    assert_eq!(visit.code().status, "Continue on your phone");
    assert_eq!(visit.code().code, "4821\u{2002}7730");
    visit.time_up();
    assert_eq!(visit.code().status, "Continue on your phone");
}

#[test]
fn an_approval_goes_to_the_host_once() {
    let mut visit = polled(approval());
    let base = visit.server.base.clone();
    let login = json!({ "request": "signed_in", "address": base, "tokens": tokens(),
        "profile_id": "p7", "profile_proof": null });
    assert_eq!(handed_over(&visit), [login]);
    // Not in a log, and not with the debug server.
    let shown = format!("{:?} {}", visit.asked, visit.page.describe());
    for secret in ["at-secret", "rt-secret", "dc-1", "4821", "fox"] {
        assert!(!shown.contains(secret), "{secret}");
    }
    assert!(visit.waits.is_empty() && visit.waiting.is_empty());

    visit.told(Told::SignInKept { is_kept: true });
    assert_eq!(visit.code().status, "Signed in as fox");
    assert_eq!(visit.code().icon, Some(Icon::Check));
    assert!(visit.code().qr.is_none() && visit.code().code.is_empty() && !visit.code().busy);
    visit.leave();
    assert_eq!(handed_over(&visit).len(), 1);
    // The code did its work.
    assert!(!visit.on_their_way().contains(&"sign-in withdraw"));
}

#[test]
fn a_user_without_a_name_is_just_signed_in() {
    let mut poll = approval();
    poll["tokens"]["user"]["username"] = json!(" ");
    let mut visit = polled(poll);
    visit.told(Told::SignInKept { is_kept: true });
    assert_eq!(visit.code().status, "Signed in");
}

#[test]
fn a_profiles_proof_goes_with_the_login() {
    let mut poll = approval();
    poll["profile_token"] = json!("proof");
    let visit = polled(poll);
    assert_eq!(handed_over(&visit)[0]["profile_proof"], "proof");
}

#[test]
fn an_approval_without_a_login_is_none() {
    let mut poll = approval();
    poll.as_object_mut().unwrap().remove("tokens");
    let visit = polled(poll);
    assert!(handed_over(&visit).is_empty());
    assert_eq!(visit.waits.len(), 1);
}

#[test]
fn a_login_that_cant_be_kept_says_so() {
    let mut visit = polled(approval());
    visit.told(Told::SignInKept { is_kept: false });
    assert_eq!(
        visit.code().status,
        "Unable to save this session. Try again."
    );
    assert_eq!(visit.screen.focused(), "Try again");
    next_code(&visit, "dc-2");
    visit.press("Try again");
    assert_eq!(visit.code().code, "9999\u{2002}1111");
}

// ---- The code ends

#[test]
fn a_declined_code_leaves_nothing_to_scan() {
    let mut visit = polled(json!({ "status": "denied" }));
    assert_eq!(visit.code().status, "Sign-in was declined.");
    assert_eq!(visit.code().icon, Some(Icon::Info));
    assert!(visit.code().code.is_empty() && visit.code().activate.is_empty());
    assert!(!visit.code().busy && !visit.code().waiting);
    assert_eq!(visit.lines()[2], "Show a new code to try again.");
    let buttons = "Show a new code | Sign in with a password | Change server";
    assert_eq!(visit.lines()[4], buttons);
    assert_eq!(visit.screen.focused(), "Show a new code");
    assert!(visit.waits.is_empty());

    next_code(&visit, "dc-2");
    visit.press("Show a new code");
    assert_eq!(visit.lines()[2], SCAN);
    assert_eq!(visit.code().code, "9999\u{2002}1111");
    assert_eq!(visit.code().status, "Waiting for approval");
    assert_eq!(visit.screen.focused(), PASSWORD_BUTTON);
    // The old one was at its end already.
    assert!(visit.bodies_of(CANCEL).is_empty());
}

#[test]
fn a_canceled_code_can_be_had_again() {
    let visit = polled(json!({ "status": "canceled" }));
    assert_eq!(visit.code().status, "Sign-in paused.");
    assert_eq!(visit.screen.focused(), "Show a new code");
    assert_eq!(visit.lines()[2], SCAN);
}

/// The code ended by itself, and another one is in its place.
fn is_renewed(visit: &Visit) {
    assert_eq!(visit.code().code, "9999\u{2002}1111");
    assert_eq!(visit.code().status, "New code. Waiting for approval.");
    assert_eq!(visit.waits.len(), 1);
    assert_eq!(visit.bodies_of(START).len(), 2);
    assert!(visit.bodies_of(CANCEL).is_empty());
    assert_eq!(visit.screen.focused(), PASSWORD_BUTTON);
}

#[test]
fn a_code_that_ended_is_renewed() {
    for status in ["expired", "consumed"] {
        let mut visit = sign_in(Opens::Login, with_poll(json!({ "status": status })));
        next_code(&visit, "dc-2");
        visit.time_up();
        is_renewed(&visit);
    }
}

#[test]
fn a_code_the_server_doesnt_know_any_more_is_renewed() {
    let mut visit = login();
    next_code(&visit, "dc-2");
    visit.library().poll = (404, json!({ "title": "Not Found", "status": 404 }));
    visit.time_up();
    is_renewed(&visit);
}

#[test]
fn a_code_whose_time_is_over_is_renewed_without_a_question() {
    let mut visit = login();
    next_code(&visit, "dc-2");
    visit.now = 599;
    visit.time_up();
    assert_eq!(visit.bodies_of(POLL).len(), 1);
    visit.now = 600;
    visit.time_up();
    assert_eq!(visit.bodies_of(POLL).len(), 1);
    is_renewed(&visit);
}

#[test]
fn while_a_code_is_renewed_nothing_can_be_scanned() {
    let mut visit = login();
    visit.library().poll.1 = json!({ "status": "expired" });
    visit.is_slow = true;
    visit.time_up();
    visit.answer();
    let code = visit.code();
    assert_eq!(code.status, "Getting a sign-in code…");
    assert!(code.waiting && code.busy && code.qr.is_none() && code.code.is_empty());
    assert_eq!(visit.on_their_way(), ["sign-in code"]);
}

// ---- Without a network, and back

#[test]
fn without_a_network_it_can_be_tried_again() {
    let mut visit = login();
    visit.is_slow = true;
    visit.time_up();
    visit.fail(no_network());
    assert_eq!(
        visit.code().status,
        "Couldn't finish signing in on this Xbox."
    );
    assert_eq!(visit.screen.focused(), "Try again");
    assert!(visit.waits.is_empty());
    visit.is_slow = false;
    next_code(&visit, "dc-2");
    visit.press("Try again");
    assert_eq!(visit.code().code, "9999\u{2002}1111");
    assert_eq!(visit.code().status, "Waiting for approval");
}

#[test]
fn a_code_that_doesnt_come_can_be_tried_again() {
    for (path, code) in [
        ("capability", Silo::default().code),
        ("code", (500, json!({}))),
        ("code", (201, json!({}))),
    ] {
        let mut server = Silo {
            code,
            ..Silo::default()
        };
        if path == "capability" {
            // Not 503: a call would wait before it asks again.
            server.capability = (500, json!({}));
        }
        let visit = sign_in(Opens::Login, server);
        assert_eq!(visit.code().status, "Couldn't get a sign-in code.");
        assert_eq!(visit.screen.focused(), "Try again");
        assert!(visit.waits.is_empty());
    }
}

#[test]
fn a_server_without_any_way_in_says_so() {
    let server = Silo {
        providers: (200, json!({ "password_login": false })),
        capability: (200, json!({ "state": "disabled" })),
        ..Silo::default()
    };
    let visit = sign_in(Opens::Login, server);
    assert_eq!(
        visit.code().status,
        "This server doesn't have sign-in with a code turned on."
    );
    assert_eq!(visit.lines()[4], "Try again | Change server");
    assert_eq!(visit.screen.focused(), "Try again");
}

#[test]
fn a_server_that_cant_say_how_takes_passwords() {
    let server = Silo {
        providers: (500, json!({ "title": "Error", "status": 500 })),
        ..Silo::default()
    };
    let visit = sign_in(Opens::Login, server);
    assert!(visit.has_line("Sign in with a password | Change server"));
    assert_eq!(visit.code().status, "Waiting for approval");
}

#[test]
fn a_server_with_codes_only_has_no_password_button() {
    let server = Silo {
        providers: (200, json!({ "password_login": false })),
        ..Silo::default()
    };
    let visit = sign_in(Opens::Login, server);
    assert_eq!(visit.lines()[4], "Change server");
    assert_eq!(visit.screen.focused(), "Change server");
}

// ---- Leaving it

#[test]
fn a_code_nobody_used_is_withdrawn() {
    let mut visit = login();
    visit.leave();
    // It goes on after the page.
    assert_eq!(visit.bodies_of(CANCEL), [json!({ "device_code": "dc-1" })]);

    let mut visit = login();
    visit.press("Change server");
    assert_eq!(visit.bodies_of(CANCEL).len(), 1);
    assert!(visit.waits.is_empty() || !visit.has_line(SCAN));
}

#[test]
fn an_answer_about_another_server_changes_nothing() {
    let mut visit = login();
    visit.is_slow = true;
    visit.library().poll.1 = approval();
    visit.time_up();
    let call = visit.waiting.remove(0);
    let (timer, ticket) = (0, call.ticket);
    visit.press("Change server");
    let count = visit.asked.len();
    let lines = visit.lines();
    let answer = Ok(Answer::Poll(Some(Box::default())));
    visit.step(Event::Answered { call, answer });
    visit.step(Event::TimeUp { timer, ticket });
    assert_eq!(visit.lines(), lines);
    assert!(visit.since(count).is_empty());
    assert_eq!(visit.on_their_way(), ["sign-in withdraw"]);
}

#[test]
fn a_page_off_the_screen_does_nothing() {
    let mut visit = login();
    visit.is_slow = true;
    visit.time_up();
    let call = visit.waiting.remove(0);
    visit.leave();
    let count = visit.asked.len();
    let steps = visit.page.step(Event::Answered {
        call,
        answer: Ok(Answer::Poll(Some(Box::default()))),
    });
    assert!(steps.is_empty() && visit.since(count).is_empty());
}

#[test]
fn change_server_forgets_one_that_nobody_signed_in_to() {
    let forgets = |request: &Request| matches!(request, Request::ForgetServer { .. });
    let mut visit = login();
    visit.press("Change server");
    // This one has an account.
    assert!(!visit.asked.iter().any(forgets));
    assert_eq!(visit.title(), "Connect to your server");
    assert_eq!(visit.field_text("server"), "");
    assert_eq!(visit.screen.focused(), "media.example.com");

    let mut visit = before(Opens::Expired, Silo::default());
    let base = visit.server.base.clone();
    let mut state = approve_http(saved(&base), &base);
    state.accounts.clear();
    visit.enter_as(on_this_xbox(state));
    visit.press("Change server");
    let forget = Request::ForgetServer {
        server: "open".into(),
    };
    assert!(visit.asked.contains(&forget));
    // The login that ended was of that server.
    visit.is_ready(&base, Some("Cinema"));
    assert!(!visit.has_line("! You were signed out of Cinema. Sign in again."));
}
