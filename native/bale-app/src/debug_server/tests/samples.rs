//! The commands that show something without the server, or have a request fail.

use super::*;
use crate::debug_server::answer::CONFLICT;

fn on(stage: FakeStage) -> Fake {
    Fake {
        stage: RefCell::new(stage),
        ..Fake::default()
    }
}

fn done(around: &Fake) -> Vec<String> {
    around.stage.borrow().done.clone()
}

/// What the layer is asked for this toast.
fn toast(title: &str, detail: Option<&str>, kind: &str) -> String {
    format!("Toast {{ title: {title:?}, detail: {detail:?}, kind: {kind} }}")
}

type Shown = fn() -> FakeStage;

#[test]
fn each_toast_shows_where_it_belongs() {
    let requests = || FakeStage::on_page("requests");
    let detail = || FakeStage::on_page("requests-title");
    let grid = || FakeStage::on_page("grid");
    let player = FakeStage::with_player;
    let removed = toast("Request removed", None, "Done");
    let card = toast("Couldn't load playback details. Try again.", None, "Info");
    let exit = "Playback stopped because it was paused for too long.";
    let sample = "You'll be told when it's ready to watch";
    let status = r#"CardStatus { text: "Couldn't update that. Try again." }"#;
    let shows: [(&str, Shown, String); 10] = [
        ("requests", requests, removed.clone()),
        ("requests", detail, removed),
        ("version", player, "Version".to_owned()),
        ("buffering", player, "Quality".to_owned()),
        ("card", grid, card.clone()),
        ("card", player, card),
        ("card-status", grid, status.to_owned()),
        ("exit", grid, toast(exit, None, "Info")),
        ("sample", grid, toast("Request sent", Some(sample), "Done")),
        (
            "sample",
            player,
            toast("Request sent", Some(sample), "Done"),
        ),
    ];
    for (kind, stage, asked) in shows {
        let around = on(stage());
        let answer = ask(&around, &format!("POST /toast?kind={kind}"));
        assert_eq!(answer, said(OK, "toast triggered\n"), "{kind}");
        assert_eq!(done(&around), [asked]);
    }
}

#[test]
fn a_toast_without_its_page_says_so() {
    let elsewhere: [(&str, FakeStage); 8] = [
        ("requests", FakeStage::on_page("grid")),
        ("requests", FakeStage::with_player()),
        ("version", FakeStage::on_page("grid")),
        ("buffering", FakeStage::on_page("grid")),
        ("card-status", FakeStage::with_player()),
        ("card", FakeStage::default()),
        ("sample", FakeStage::default()),
        ("nothing", FakeStage::on_page("requests")),
    ];
    for (kind, stage) in elsewhere {
        let around = on(stage);
        let answer = ask(&around, &format!("POST /toast?kind={kind}"));
        assert_eq!(answer, said(OK, "open the page that shows this toast\n"));
        assert!(done(&around).is_empty(), "{kind}");
    }
}

const CONNECTION: &str = "connection preview opened; no network requests or saved-state writes; Back or show home returns\n";
const HOUSEHOLD: &str = "profile preview opened; Save/Delete only change this disposable household; primary PIN 1234; Back or show home returns; signed-in profile unchanged\n";

#[test]
fn a_page_with_made_up_content_opens() {
    for (name, preview, says) in [
        ("login", "SignIn { sample: Code }", CONNECTION),
        ("login/expired", "SignIn { sample: Expired }", CONNECTION),
        ("login/password", "SignIn { sample: Password }", CONNECTION),
        ("server", "SignIn { sample: Address }", CONNECTION),
        (
            "server/http-warning",
            "SignIn { sample: Consent }",
            CONNECTION,
        ),
        ("server/discovery", "SignIn { sample: Nearby }", CONNECTION),
        ("servers", "Accounts", CONNECTION),
        ("accounts", "ChangeAccount", CONNECTION),
        (
            "profiles/manage",
            "Profiles { opens_pad: false }",
            HOUSEHOLD,
        ),
        ("profile/pin", "Profiles { opens_pad: true }", HOUSEHOLD),
        ("profile/create", "NewProfile", HOUSEHOLD),
        ("profile/edit", "EditProfile", HOUSEHOLD),
        ("profile/picture", "ProfilePicture", HOUSEHOLD),
    ] {
        let around = on(FakeStage::on_page("home"));
        assert_eq!(ask(&around, &format!("POST /show/{name}")), said(OK, says));
        assert_eq!(
            done(&around),
            [format!("DebugPreview {{ preview: {preview} }}")]
        );
    }
    assert_eq!(ask(&Fake::default(), "POST /show/other").0, NOT_FOUND);
    assert_eq!(ask(&Fake::default(), "GET /show/login").0, NOT_FOUND);
}

#[test]
fn the_app_comes_back_from_what_is_made_up() {
    let around = on(FakeStage::on_page("profiles"));
    let answer = ask(&around, "POST /show/home");
    let says = "returned to the signed-in app; session unchanged\n";
    assert_eq!(answer, said(OK, says));
    assert_eq!(done(&around), ["DebugClosePreviews"]);
}

#[test]
fn nothing_made_up_opens_without_somebody_signed_in() {
    let says = "previews require an existing signed-in session\n";
    for name in ["login", "home", "requests-sample", "profile/edit"] {
        let around = on(FakeStage {
            is_signed_in: false,
            ..FakeStage::on_page("home")
        });
        let answer = ask(&around, &format!("POST /show/{name}"));
        assert_eq!(answer, said(CONFLICT, says));
        assert!(done(&around).is_empty());
    }
}

#[test]
fn the_requests_sample_opens_in_the_shell_that_is_under_the_previews() {
    let says = "Requests sample opened: built-in rows, no feed read; Select on a card and Cancel/Remove only show a toast; Back leaves\n";
    let preview = "DebugPreview { preview: Requests }";
    let around = on(FakeStage {
        has_shell: false,
        under_previews: Some(Box::new(FakeStage::on_page("home"))),
        ..FakeStage::on_page("profiles")
    });
    assert_eq!(ask(&around, "POST /show/requests-sample"), said(OK, says));
    assert_eq!(done(&around), ["DebugClosePreviews", preview]);

    let refused = [
        (FakeStage::with_player(), "the shell is not open\n"),
        (
            FakeStage::on_page("requests"),
            "leave the Requests page first\n",
        ),
    ];
    for (stage, says) in refused {
        let around = on(stage);
        let answer = ask(&around, "POST /show/requests-sample");
        assert_eq!(answer, said(CONFLICT, says));
        assert_eq!(done(&around), ["DebugClosePreviews"]);
    }
}

#[test]
fn a_made_up_search_opens_in_the_shell() {
    let says = "Search sample opened: made-up results, no search; Select on a card only shows a toast; the filter Movies has more rows; Back leaves\n";
    for (name, sample) in [
        ("some", "Some"),
        ("none", "None"),
        ("people", "People"),
        ("filter", "Filter"),
    ] {
        let around = on(FakeStage::on_page("home"));
        let route = format!("POST /show/search-request/{name}");
        assert_eq!(ask(&around, &route), said(OK, says));
        let preview = format!("DebugPreview {{ preview: Search({sample}) }}");
        assert_eq!(done(&around), ["DebugClosePreviews", &preview]);
    }
    let around = on(FakeStage::with_player());
    let answer = ask(&around, "POST /show/search-request/some");
    assert_eq!(answer, said(CONFLICT, "the shell is not open\n"));
    assert_eq!(done(&around), ["DebugClosePreviews"]);
    let answer = ask(&Fake::default(), "POST /show/search-request/other");
    assert_eq!(answer.0, NOT_FOUND);
}

#[test]
fn only_change_account_hears_that_an_account_could_not_be_opened() {
    let around = on(FakeStage::on_page("change-account"));
    let answer = ask(&around, "POST /fault/change-account");
    assert_eq!(answer, said(OK, "account error triggered\n"));
    assert_eq!(done(&around), ["DebugFailAccountChange"]);
    let around = on(FakeStage::on_page("accounts"));
    let answer = ask(&around, "POST /fault/change-account");
    assert_eq!(answer, said(OK, "open Change account first\n"));
    assert!(done(&around).is_empty());
}

#[test]
fn a_fault_is_for_the_next_call_of_its_name() {
    for (name, call, says) in [
        (
            "profiles",
            "profiles empty=false",
            "next picker profile-list load will fail once; Retry will load normally\n",
        ),
        (
            "search",
            "search titles empty=false",
            "the next search for titles will fail once; Retry searches normally\n",
        ),
        (
            "catalog",
            "a page of cards empty=false",
            "the next page a grid reads will fail once; Retry reads it from the server\n",
        ),
        (
            "home",
            "Home's rows empty=false",
            "next Home load will fail once; existing rows survive quiet refresh failures; Retry will load normally\n",
        ),
        (
            "home-empty",
            "Home's rows empty=true",
            "next Home load will return no rows once; Refresh will load normally\n",
        ),
        (
            "requests",
            "the requests empty=false",
            "next Requests load will fail once; existing shelves survive; Retry will read normally\n",
        ),
        (
            "requests-empty",
            "the requests empty=true",
            "next Requests load will return no rows once; re-enter Requests to read normally\n",
        ),
        (
            "request-detail",
            "a requested title empty=false",
            "next request-detail load will fail once; Retry will read normally\n",
        ),
        (
            "app?call=a+person",
            "a person empty=false",
            "the next \"a person\" that a page reads itself will fail once\n",
        ),
    ] {
        let around = Fake::default();
        assert_eq!(ask(&around, &format!("POST /fault/{name}")), said(OK, says));
        assert_eq!(*around.done.borrow(), [format!("fail {call}")]);
    }
    let around = Fake::default();
    let says = "call=<name>: as the log calls it, such as \"a person\"\n";
    for query in ["", "?call="] {
        let answer = ask(&around, &format!("POST /fault/app{query}"));
        assert_eq!(answer, said(BAD_REQUEST, says));
    }
    assert_eq!(ask(&around, "POST /fault/other").0, NOT_FOUND);
    assert!(around.done.borrow().is_empty());
}

/// Ends what is armed, which nothing is. A real outage would reach the other tests' films.
#[test]
fn the_faults_of_films_are_read_and_set() {
    let around = Fake::default();
    let (status, state) = ask(&around, "GET /media-fault");
    assert_eq!(status, OK);
    assert!(state.starts_with("outage-remaining-ms: 0\nhang-remaining-ms: 0\n"));
    assert!(around.log.borrow().is_empty());
    let (status, state) = ask(&around, "POST /media-fault?outage=0&empty-tail=0");
    assert_eq!((status.as_str(), state.lines().count()), (OK, 13));
    let log = around.log.borrow();
    assert!(log[0].starts_with("Debug media fault: outage-remaining-ms: 0 hang-remaining-ms: 0 "));
    assert_eq!(log[0], log[0].trim_end());

    let usage = "usage: GET /media-fault or POST /media-fault?server={0..600}&outage={0..600}&hang={0..600}&empty-tail={0..20}\n";
    for line in [
        "GET /media-fault?a=1",
        "POST /media-fault",
        "POST /media-fault?outage=601",
    ] {
        assert_eq!(ask(&around, line), said(BAD_REQUEST, usage));
    }
}

#[test]
fn the_connection_is_read_checked_and_tested() {
    let cases: [(&str, &[&str]); 3] = [
        ("GET /speed", &["read at 0"]),
        ("POST /speed?mode=check", &["check", "read at 9000"]),
        ("POST /speed?mode=test", &["test", "read at 200"]),
    ];
    for (line, does) in cases {
        let around = Fake::default();
        assert_eq!(ask(&around, line), said(OK, "connection\n"));
        assert_eq!(*around.done.borrow(), does);
    }
    let around = Fake {
        cannot_test: true,
        ..Fake::default()
    };
    let says = "Test speed not run (media active or no schedule)\nconnection\n";
    assert_eq!(ask(&around, "POST /speed?mode=test"), said(OK, says));
    for line in ["POST /speed", "POST /speed?mode=other"] {
        assert_eq!(ask(&around, line), said(OK, "mode must be check or test\n"));
    }
}

/// What the list says, native/bale-core/src/app_storage/tests.rs proves.
#[test]
fn what_is_stored_is_listed() {
    let (status, list) = ask(&Fake::default(), "GET /storage");
    assert_eq!(status, OK);
    assert!(list.starts_with("settings: ") && list.contains("\nvault: "));
    let usage = said(BAD_REQUEST, "usage: GET /storage\n");
    assert_eq!(ask(&Fake::default(), "GET /storage?a=1"), usage);
}
