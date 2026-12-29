//! The script's log, and what it says when something went wrong.

use super::run::{Answer, FINE, run, script_file};

#[test]
fn every_run_is_one_line_with_the_first_line_of_the_answer() {
    let answer = Answer {
        text: "Page: DetailPage content=movie-1\nFocus: Button\n",
        ..FINE
    };
    let ran = run(&["open", "movie-1"], &answer);
    assert_eq!(ran.output, answer.text);
    let (time, rest) = ran.log.split_once('\t').unwrap();
    assert!(time.ends_with('Z'), "{time}");
    let line = "open movie-1\tHTTP=200 exit=0\tPage: DetailPage content=movie-1\n";
    assert_eq!(rest, line);
}

#[test]
fn the_log_holds_no_address_no_secret_and_nothing_typed() {
    let address = "https://example.invalid/clip.mkv?token=private&x=1";
    let answer = Answer {
        text: "https://example.invalid/clip.mkv?token=private token=private\nnext\n",
        ..FINE
    };
    let ran = run(&["play-url", address], &answer);
    assert_eq!(
        ran.asked,
        [format!("POST /play-url 95s url={address}")],
        "{}",
        ran.error
    );
    // What is shown may end up in a note too.
    assert_eq!(ran.output, "[redacted-url] token=[redacted]\nnext\n");
    assert!(ran.log.contains("redacted-url"), "{}", ran.log);
    for secret in ["private", "example.invalid", "next"] {
        assert!(!ran.log.contains(secret), "{secret}: {}", ran.log);
    }

    let answer = Answer {
        text: "typed 14 characters; TextBox text=\"private words\"\n",
        ..FINE
    };
    let ran = run(&["type", "private", "words"], &answer);
    assert_eq!(ran.asked, ["POST /type text=private words"]);
    assert!(ran.log.contains("\ttype [redacted text]\t"), "{}", ran.log);
    assert!(!ran.log.contains("private"), "{}", ran.log);
}

#[test]
fn a_refusal_is_shown_logged_and_told_apart() {
    for status in ["404", "408", "409"] {
        let answer = Answer {
            text: "unknown content id\n",
            status,
            exit: 22,
        };
        let ran = run(&["open", "movie-1"], &answer);
        assert_eq!((ran.exit, &*ran.output), (22, answer.text));
        assert_eq!(
            ran.error,
            format!("bale-debug: open failed (HTTP {status})\n")
        );
        let logged = format!("\tHTTP={status} exit=22\tunknown content id\n");
        assert!(ran.log.ends_with(&logged), "{}", ran.log);
    }
    // A refusal without a word of its own on stderr: the answer has it all.
    let answer = Answer {
        text: "no active player\n",
        status: "400",
        exit: 22,
    };
    for command in ["stats", "frame-trace", "pause", "av1-claim"] {
        let ran = run(&[command], &answer);
        assert_eq!((ran.exit, &*ran.output), (22, answer.text), "{command}");
        assert_eq!(ran.error, "", "{command}");
    }
}

/// Without an answer, the Device Portal says whether Bale still runs.
#[test]
fn a_silent_bale_is_explained() {
    for (portal, exit, told) in [
        ("", 7, "the console is unreachable"),
        (
            r#"{"Processes":[]}"#,
            0,
            "Bale is not running (crashed or closed)",
        ),
        (
            r#"{"Processes":[{"ImageName":"Bale.exe"}]}"#,
            0,
            "Bale is running but its debug port did not answer",
        ),
    ] {
        let answer = Answer {
            text: portal,
            status: "000",
            exit,
        };
        let ran = run(&["where"], &answer);
        let portal = "GET portal/api/resourcemanager/processes 6s";
        assert_eq!(ran.asked[..2], ["GET /where 5s", portal]);
        let told = format!("bale-debug: {told}");
        assert!(ran.error.starts_with(&told), "{}", ran.error);
    }
}

#[test]
fn keys_stop_at_the_first_that_fails() {
    let answer = Answer {
        text: "input timed out\n",
        status: "408",
        exit: 22,
    };
    let ran = run(&["key", "enter", "down"], &answer);
    assert_eq!(ran.exit, 22);
    assert_eq!(ran.asked, ["POST /key/enter"]);
    assert_eq!(ran.log.lines().count(), 1);
    assert!(
        ran.log.contains("\tkey enter down\tHTTP=408 exit=22\t"),
        "{}",
        ran.log
    );

    let ran = run(&["press", "down", "a"], &FINE);
    assert_eq!(ran.asked, ["POST /press/down", "POST /press/a"]);
    assert_eq!(ran.output, "down → done\na → done\n");
}

/// bale.log moves to bale.1.log at 1 MiB, in the middle of a frame log.
#[test]
fn the_log_of_the_app_is_read_from_both_files() {
    let script = std::fs::read_to_string(script_file("xbox-logs.sh")).unwrap();
    assert!(script.contains(r#"[[ "$FILE" == bale.log || "$FILE" == bale.1.log ]]"#));
    assert!(script.contains(r#"--data-urlencode "filename=$FILE""#));
}
