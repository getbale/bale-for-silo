//! The readings of what Rust draws, and what can be made to fail to open.

use serde_json::json;

use super::*;
use crate::debug_server::answer::CONFLICT;
use crate::debug_server::stage::{Drawn, Part};

const MEASURED: &str = "\nApp memory: 512.3 MiB\nHandles: 740\n";

fn drawn() -> Drawn {
    Drawn {
        stats: json!({"opened": 3}),
        app_memory: Some(537_200_000),
        handles: Some(740),
        ..Drawn::default()
    }
}

fn on(stage: FakeStage) -> Fake {
    Fake {
        stage: RefCell::new(FakeStage {
            drawn: drawn(),
            ..stage
        }),
        ..Fake::default()
    }
}

fn read(around: &Fake, name: &str) -> String {
    let (status, text) = ask(around, &format!("GET /rust-{name}"));
    assert_eq!(status, OK, "{name}");
    text
}

#[test]
fn every_page_s_reading_has_the_same_measurements() {
    let failure = "last open failure: why\n";
    for (name, says, between) in [
        (
            "grid",
            "every grid page is RustAppPage (no switch)",
            "a page\n",
        ),
        (
            "landing",
            "Home, Recommended and For You are RustAppPage (the only landing page)",
            "",
        ),
        (
            "detail",
            "every title's Detail is a page of native/bale-app (RustAppPage)",
            "",
        ),
        (
            "search",
            "the top bar's Search is a page of native/bale-app",
            "",
        ),
        (
            "calendar",
            "the Calendar and its month picker are drawn by native/bale-ui (no switch)",
            failure,
        ),
        (
            "home-sections",
            "Customize Home is drawn by native/bale-ui (no switch)",
            failure,
        ),
        (
            "requests",
            "Requests and Request detail are drawn by native/bale-ui (no switch)",
            failure,
        ),
        (
            "profile-editor",
            "New/Edit profile and Choose a picture are drawn by native/bale-ui (no switch)",
            failure,
        ),
        (
            "signin",
            "the sign-in pages are drawn by native/bale-ui (no switch)",
            failure,
        ),
        (
            "profiles",
            "Who's watching and Manage profiles are drawn by native/bale-ui (no switch)",
            "",
        ),
        (
            "settings",
            "Settings, Accounts and Change account are drawn by native/bale-ui (no switch)",
            failure,
        ),
    ] {
        let around = on(FakeStage {
            page: "a page",
            open_failure: Some("why"),
            ..FakeStage::on_page("grid")
        });
        let expected = format!("rust-{name}: {says}\n{between}{{\"opened\":3}}{MEASURED}");
        assert_eq!(read(&around, name), expected);
        let usage = format!("usage: GET /rust-{name}\n");
        let refused = ask(&around, &format!("GET /rust-{name}?a=1"));
        assert_eq!(refused, said(BAD_REQUEST, &usage));
        assert_eq!(ask(&around, &format!("POST /rust-{name}")).0, NOT_FOUND);
    }
    assert_eq!(ask(&Fake::default(), "GET /rust-other").0, NOT_FOUND);
}

#[test]
fn a_page_that_opened_and_says_nothing_has_no_line() {
    let text = read(&on(FakeStage::on_page("grid")), "grid");
    assert_eq!(text.lines().count(), 4);
    assert_eq!(
        read(&on(FakeStage::on_page("grid")), "calendar")
            .lines()
            .count(),
        4
    );
}

#[test]
fn requests_says_what_the_page_of_a_requested_title_does() {
    let around = on(FakeStage {
        page: "Request detail: state=content",
        ..FakeStage::on_page("requests-title")
    });
    let text = read(&around, "requests");
    assert_eq!(text.lines().nth(1), Some("Request detail: state=content"));
}

#[test]
fn what_is_open_over_the_page_comes_after_the_measurements() {
    let layer = json!({
        "toast": {"shown": false},
        "card_status": {"renderer": "rust", "text": "a line"},
        "menu": {"rows": 2},
        "last_menu_failure": "no room",
    });
    let around = on(FakeStage {
        layer: Some(layer),
        ..FakeStage::on_page("grid")
    });
    let expected = "{\"opened\":3}\nPanel last open failure: no room\nPanel: {\"rows\":2}\n\
        {\"toast\":{\"shown\":false}}\n{\"card_status\":{\"renderer\":\"rust\",\"text\":\"a line\"}}";
    assert!(read(&around, "landing").contains(&format!("{expected}{MEASURED}")));

    let layer = json!({"toast": {"shown": false}, "card_status": null, "menu": null, "last_menu_failure": null});
    around.stage.borrow_mut().layer = Some(layer);
    let expected = "{\"opened\":3}\n{\"toast\":{\"shown\":false}}";
    assert!(read(&around, "landing").contains(&format!("{expected}{MEASURED}")));
}

#[test]
fn what_stands_over_the_page_has_the_words_of_the_player_s_error() {
    let around = on(FakeStage::on_page("grid"));
    let over = json!({"over_page": {"error": "no \"answer\"", "notice": "a notice"}});
    around.stage.borrow_mut().drawn.stats = over.clone();
    let expected = format!(
        "{over}\n{{\"error\":{{\"renderer\":\"rust\",\"text\":\"no \\\"answer\\\"\"}}}}\n{{\"error\":{{\"renderer\":\"rust\",\"text\":\"a notice\"}}}}{MEASURED}"
    );
    assert!(read(&around, "landing").ends_with(&expected));
    // Not under the player, which has its own.
    let mut stage = around.stage.borrow_mut();
    stage.place = Place::Player;
    (stage.drawn.error, stage.drawn.pane) = (Some("a film".to_owned()), Some("rows".to_owned()));
    drop(stage);
    let expected = format!(
        "{over}\n{{\"error\":{{\"renderer\":\"rust\",\"text\":\"a film\"}}}}\n{{\"stats_pane\":{{\"renderer\":\"rust\",\"text\":\"rows\"}}}}{MEASURED}"
    );
    assert!(read(&around, "landing").ends_with(&expected));
}

#[test]
fn what_windows_does_not_say_is_unavailable() {
    let around = on(FakeStage::default());
    let mut stage = around.stage.borrow_mut();
    (stage.drawn.app_memory, stage.drawn.handles) = (None, None);
    drop(stage);
    let expected = "\nApp memory: unavailable\nHandles: unavailable\n";
    assert!(read(&around, "landing").ends_with(expected));
}

#[test]
fn the_player_and_the_pages_can_be_made_to_fail() {
    let around = on(FakeStage::with_player());
    let player = |word: &str| {
        said(
            OK,
            &format!("rust-player: {word}\n{{\"opened\":3}}{MEASURED}"),
        )
    };
    assert_eq!(ask(&around, "GET /rust-player"), player("fail-off"));
    assert_eq!(
        ask(&around, "POST /rust-player?mode=fail-on"),
        player("fail-on")
    );
    assert_eq!(ask(&around, "GET /rust-player"), player("fail-on"));
    assert_eq!(
        ask(&around, "POST /rust-player?mode=fail-off"),
        player("fail-off")
    );

    let pages = |word: &str| said(OK, &format!("rust-pages: forced failure {word}\n"));
    assert_eq!(ask(&around, "GET /rust-pages"), pages("off"));
    assert_eq!(ask(&around, "POST /rust-pages?fail=on"), pages("on"));
    around.stage.borrow_mut().open_failure = Some("why");
    let (_, text) = ask(&around, "GET /rust-pages");
    assert_eq!(
        text,
        "rust-pages: forced failure on\nlast open failure: why\n"
    );
    assert_eq!(
        around.stage.borrow().done,
        ["Player fail=true", "Player fail=false", "Pages fail=true"]
    );
}

#[test]
fn dialogs_can_be_made_to_fail() {
    let layer =
        json!({"dialogs_fail": false, "last_dialog_failure": null, "dialog": {"open": false}});
    let around = on(FakeStage {
        layer: Some(layer),
        ..FakeStage::on_page("grid")
    });
    let says = |forced: &str, rest: &str| {
        let line =
            format!("rust-dialogs: drawn by native/bale-ui (no switch); forced failure {forced}\n");
        said(OK, &format!("{line}{rest}{{\"open\":false}}\n"))
    };
    assert_eq!(ask(&around, "GET /rust-dialogs"), says("off", ""));
    assert_eq!(ask(&around, "POST /rust-dialogs?fail=on"), says("on", ""));
    around.stage.borrow_mut().layer.as_mut().unwrap()["last_dialog_failure"] = json!("forced");
    let failed = says("off", "last open failure: forced\n");
    assert_eq!(ask(&around, "POST /rust-dialogs?fail=off"), failed);
    let asked = [
        "FailDialogs { is_on: true }",
        "FailDialogs { is_on: false }",
    ];
    assert_eq!(around.stage.borrow().done, asked);
    let none = said(OK, "rust-dialogs: the layer over the pages isn't there\n");
    assert_eq!(ask(&Fake::default(), "GET /rust-dialogs"), none);
}

#[test]
fn the_shell_can_be_made_to_fail_and_to_lack_its_connection() {
    let around = on(FakeStage::on_page("home"));
    let after = |acts: usize| said(OK, &format!("shell after {acts} acts\n"));
    assert_eq!(ask(&around, "GET /rust-shell"), after(0));
    assert_eq!(ask(&around, "POST /rust-shell?fail=on"), after(1));
    // The bar is there again at once, as after any page.
    assert_eq!(ask(&around, "POST /rust-shell?fail=off"), after(3));
    assert_eq!(ask(&around, "POST /rust-shell?offline=on"), after(4));
    assert_eq!(ask(&around, "POST /rust-shell?offline=off"), after(5));
    let done = [
        "Shell fail=true",
        "Shell fail=false",
        "PageShown",
        "Reachability { is_offline: true }",
        "Reachability { is_offline: false }",
    ];
    assert_eq!(around.stage.borrow().done, done);

    let away = on(FakeStage::with_player());
    ask(&away, "POST /rust-shell?fail=off");
    assert_eq!(away.stage.borrow().done, ["Shell fail=false"]);
}

#[test]
fn a_switch_that_is_asked_for_something_else_says_what_it_takes() {
    let around = Fake::default();
    let player = "usage: GET /rust-player or POST /rust-player?mode={fail-on|fail-off}\n";
    let pages = "usage: GET /rust-pages or POST /rust-pages?fail={on|off}\n";
    let dialogs = "usage: GET /rust-dialogs or POST /rust-dialogs?fail={on|off}\n";
    let shell = "usage: GET /rust-shell or POST /rust-shell?fail={on|off} or ?offline={on|off}\n";
    for (name, usage) in [
        ("player", player),
        ("pages", pages),
        ("dialogs", dialogs),
        ("shell", shell),
    ] {
        for rest in [
            "",
            "?fail=yes",
            "?mode=on",
            "?fail=on&mode=fail-on",
            "?fail=on&offline=on",
        ] {
            let answer = ask(&around, &format!("POST /rust-{name}{rest}"));
            assert_eq!(answer, said(BAD_REQUEST, usage), "{name}{rest}");
        }
        for query in ["fail=on", "mode=fail-on", "other"] {
            let answer = ask(&around, &format!("GET /rust-{name}?{query}"));
            assert_eq!(answer, said(BAD_REQUEST, usage));
        }
        assert_eq!(ask(&around, &format!("PUT /rust-{name}")).0, NOT_FOUND);
    }
    assert!(around.stage.borrow().done.is_empty());
}

#[test]
fn the_page_at_rest_is_read_for_trueline() {
    let around = Fake::default();
    let none = said(CONFLICT, "no Rust page is open\n");
    assert_eq!(ask(&around, "GET /rust-ui-trueline"), none);
    around.stage.borrow_mut().trueline = Some("{}");
    assert_eq!(ask(&around, "GET /rust-ui-trueline"), said(OK, "{}\n"));
    let usage = said(BAD_REQUEST, "usage: GET /rust-ui-trueline\n");
    assert_eq!(ask(&around, "GET /rust-ui-trueline?a=1"), usage);
}

#[test]
fn the_sample_of_home_is_the_host_s() {
    let around = Fake::default();
    assert_eq!(ask(&around, "GET /rust-home"), said(OK, "host\n"));
    let busy = Fake {
        is_busy: true,
        ..Fake::default()
    };
    assert_eq!(ask(&busy, "GET /rust-grid"), said(UNAVAILABLE, "busy\n"));
    assert!(!busy.stage.borrow().is_failing(Part::Pages));
}

/// It opens in the player's place, where a film would.
#[test]
fn the_sample_of_home_waits_for_no_other_command() {
    let around = on(FakeStage::on_page("home"));
    let held = around.way.lock().unwrap();
    let refused = said(CONFLICT, "another debug navigation is in progress\n");
    assert_eq!(ask(&around, "POST /rust-home?action=open"), refused);
    assert_eq!(ask(&around, "POST /rust-home?action=close"), refused);
    assert!(around.asked.borrow().is_empty());
    // The host says what is wrong with these, and reading takes no turn.
    ask(&around, "POST /rust-home?action=what");
    ask(&around, "POST /rust-home?action=open&x=1");
    ask(&around, "GET /rust-home");
    assert_eq!(around.asked.take().len(), 3);
    drop(held);
    ask(&around, "POST /rust-home?action=open");
    assert_eq!(around.asked.borrow().len(), 1);
    assert!(around.way.try_lock().is_ok());
}
