//! Looking at the screen, waiting for it and going somewhere.

use super::run::{FINE, assert_asks, assert_refuses, assert_refuses_words, run};

#[test]
fn it_looks_and_presses() {
    assert_asks(&[
        ("focus", "GET /focus"),
        ("targets", "GET /targets"),
        // Short, as a console that hangs must not hold up whoever looks.
        ("where", "GET /where 5s"),
        ("overlays", "GET /overlays 5s"),
        ("artwork-loads", "GET /artwork-loads 5s"),
        ("artwork-loads clear", "POST /artwork-loads 30s"),
        ("toast sample", "POST /toast?kind=sample"),
        ("rust-ui trueline", "GET /rust-ui-trueline 5s"),
    ]);
    assert_refuses(&[
        "overlays now",
        "artwork-loads drop",
        "toast",
        "toast hello",
        "rust-ui",
        "rust-ui stats",
        "rust-ui trueline a b",
    ]);
}

#[test]
fn it_waits_a_little_longer_than_bale_does() {
    assert_asks(&[
        ("wait loaded", "GET /wait 10s for=loaded timeout=8000"),
        (
            "wait page Detail",
            "GET /wait 10s for=page Detail timeout=8000",
        ),
        (
            "wait --timeout 12001 focus Play",
            "GET /wait 15s for=focus Play timeout=12001",
        ),
        (
            "wait loaded --timeout 0",
            "GET /wait 2s for=loaded timeout=0",
        ),
        (
            "wait --timeout 15000 loaded",
            "GET /wait 17s for=loaded timeout=15000",
        ),
    ]);
    // A text may have spaces, in one word or in many.
    for words in [&["Clear filters"][..], &["Clear", "filters"]] {
        let ran = run(&[&["wait", "text"], words].concat(), &FINE);
        let asked = "GET /wait 10s for=text Clear filters timeout=8000";
        assert_eq!(ran.asked, [asked]);
    }
    assert_refuses(&[
        "wait",
        "wait page",
        "wait text ''",
        "wait loaded now",
        "wait nothing",
        "wait loaded --timeout",
        "wait --timeout 15001 loaded",
        "wait --timeout 1s loaded",
        "wait --timeout -1 loaded",
    ]);
}

#[test]
fn it_goes_to_a_title_and_plays_it() {
    assert_asks(&[
        ("home", "POST /home 35s"),
        ("navlog", "GET /navlog 5s n=50"),
        ("navlog 1", "GET /navlog 5s n=1"),
        ("navlog 200", "GET /navlog 5s n=200"),
        ("open movie-1", "POST /open 35s id=movie-1"),
        (
            "open movie-1 file=file-2",
            "POST /open 35s id=movie-1 file=file-2",
        ),
        // It answers once the film plays.
        ("play episode-1", "POST /play 95s id=episode-1"),
        (
            "play episode-1 start=120.5 file=file-2",
            "POST /play 95s id=episode-1 start=120.5 file=file-2",
        ),
    ]);
    assert_refuses(&[
        "home now",
        "navlog ''",
        "navlog 0",
        "navlog 201",
        "navlog -1",
        "navlog 1 2",
        "open",
        "open ''",
        "play ''",
        "open movie/id",
        "open movie-1 start=2",
        "open movie-1 file=",
        "open movie-1 file=a file=b",
        "open movie-1 unknown=a",
        "open movie-1 =a",
        "open movie-1 ''",
        "play movie-1 start=-1",
        "play movie-1 start=NaN",
        "play movie-1 start=1,5",
        "play movie-1 start=1 start=2",
    ]);
}

#[test]
fn it_plays_a_file_by_its_address() {
    const FILE: &str = "https://example.invalid/clip.mkv";
    for options in [
        &[][..],
        &["start=12.5"],
        &["sub=0"],
        &["start=3", "sub=65535"],
        &["sub=1", "start=3"],
    ] {
        let ran = run(&[&["play-url", FILE], options].concat(), &FINE);
        let sent = [&["url=https://example.invalid/clip.mkv"], options].concat();
        assert_eq!(
            ran.asked,
            [format!("POST /play-url 95s {}", sent.join(" "))]
        );
    }
    assert_refuses(&["play-url", "play-url file:///clip.mkv"]);
    for options in [
        &["start=-1"][..],
        &["start=1", "start=2"],
        &["file=1"],
        &["sub="],
        &["sub=-1"],
        &["sub=65536"],
        &["sub=1", "sub=2"],
        &["sub=1", "start=1", "x=1"],
    ] {
        assert_refuses_words(&[&["play-url", FILE], options].concat());
    }
}

/// The same request for every page that Rust draws, and what some of them can be told.
#[test]
fn it_reads_the_state_of_the_drawn_pages() {
    for page in [
        "grid",
        "detail",
        "search",
        "calendar",
        "dialogs",
        "shell",
        "pages",
        "home-sections",
        "requests",
        "player",
        "profile-editor",
        "signin",
        "profiles",
        "settings",
        "landing",
    ] {
        let command = format!("rust-{page}");
        let asked = format!("GET /{command} 5s");
        assert_asks(&[(&command, &asked), (&format!("{command} stats"), &asked)]);
        assert_refuses_words(&[&command, "close"]);
    }
    assert_asks(&[
        ("rust-dialogs fail-on", "POST /rust-dialogs?fail=on 5s"),
        ("rust-pages fail-off", "POST /rust-pages?fail=off 5s"),
        ("rust-shell fail-on", "POST /rust-shell?fail=on 5s"),
        ("rust-shell offline-off", "POST /rust-shell?offline=off 5s"),
        ("rust-player fail-on", "POST /rust-player?mode=fail-on 5s"),
    ]);
}

#[test]
fn it_shows_the_previews() {
    for (preview, route) in [
        ("login", "login"),
        ("login expired", "login/expired"),
        ("login password", "login/password"),
        ("servers", "servers"),
        ("accounts", "accounts"),
        ("server", "server"),
        ("server http-warning", "server/http-warning"),
        ("server discovery", "server/discovery"),
        ("profiles manage", "profiles/manage"),
        ("profile create", "profile/create"),
        ("profile edit", "profile/edit"),
        ("profile picture", "profile/picture"),
        ("profile pin", "profile/pin"),
        ("home", "home"),
        ("requests sample", "requests-sample"),
        ("search-request some", "search-request/some"),
        ("search-request none", "search-request/none"),
        ("search-request people", "search-request/people"),
        ("search-request filter", "search-request/filter"),
    ] {
        let (command, asked) = (format!("show {preview}"), format!("POST /show/{route}"));
        assert_asks(&[(&command, &asked)]);
    }
    assert_refuses(&[
        "show",
        "show profile",
        "show profile pin now",
        "show login/password",
        "show search-request",
    ]);
}

#[test]
fn it_makes_a_load_fail_once() {
    for fault in [
        "profiles",
        "search",
        "catalog",
        "home",
        "home-empty",
        "requests",
        "requests-empty",
        "request-detail",
        "change-account",
        "playback",
    ] {
        assert_asks(&[(&format!("fault {fault}"), &format!("POST /fault/{fault}"))]);
    }
    let ran = run(&["fault", "app", "a person"], &FINE);
    assert_eq!(ran.asked, ["POST /fault/app call=a person"]);
    assert_refuses(&["fault", "fault everything", "fault home now"]);
}
