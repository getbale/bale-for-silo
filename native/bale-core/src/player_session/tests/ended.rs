use serde_json::json;

use crate::api::{ApiError, Problem, Refusal};
use crate::http_request::Failure;
use crate::player_session::ended::*;
use crate::player_session::error::SessionError;

const ORIGIN: &str = "https://siloserver.org/docs/api/v2/problems/";

fn refused(status: u16, kind: &str, reason: Option<&str>) -> SessionError {
    let problem = Problem::of(&json!({ "type": kind, "title": "Problem", "reason": reason }));
    SessionError::Api(ApiError::Refused(Refusal {
        status,
        login_rejected: false,
        unreadable: false,
        problem,
        errors: Vec::new(),
    }))
}

#[test]
fn only_a_410_with_one_of_two_codes_is_the_servers_end() {
    use ServerEnd::*;
    let ended = "playback_session_ended";
    for (status, code, reason, end) in [
        (410, ended, Some("admin"), Some(Administrator)),
        (410, ended, Some("no_progress"), Some(NoProgress)),
        (410, ended, Some("new_reason"), Some(Unspecified)),
        (410, ended, Some("Admin"), Some(Unspecified)),
        (410, ended, None, Some(Unspecified)),
        (
            410,
            "playback_session_paused_timeout",
            None,
            Some(PausedTimeout),
        ),
        (
            410,
            "playback_session_paused_timeout",
            Some("admin"),
            Some(PausedTimeout),
        ),
        (410, "gone", Some("admin"), None),
        (404, ended, Some("admin"), None),
        (409, ended, Some("admin"), None),
    ] {
        let error = refused(status, &format!("{ORIGIN}{code}"), reason);
        assert_eq!(server_end(&error), end, "{status} {code} {reason:?}");
        // An end is never a loss: a new session would undo it.
        assert!(!is_lost(&error), "{status} {code}");
    }
    let elsewhere = format!("https://proxy.example.com/{ended}");
    assert_eq!(server_end(&refused(410, &elsewhere, Some("admin"))), None);
    assert_eq!(server_end(&refused(410, "about:blank", None)), None);
}

#[test]
fn only_a_404_that_names_the_session_is_a_loss() {
    for (status, kind, lost) in [
        (404, format!("{ORIGIN}playback_session_not_found"), true),
        (404, format!("{ORIGIN}not_found"), true),
        (404, format!("{ORIGIN}profile_not_found"), false),
        (404, "about:blank".to_owned(), false),
        (404, "not_found".to_owned(), false),
        (410, format!("{ORIGIN}playback_session_not_found"), false),
        (409, format!("{ORIGIN}not_found"), false),
    ] {
        assert_eq!(
            is_lost(&refused(status, &kind, None)),
            lost,
            "{status} {kind}"
        );
    }
    let page = Refusal {
        status: 404,
        login_rejected: false,
        unreadable: true,
        problem: Problem::default(),
        errors: Vec::new(),
    };
    for error in [
        ApiError::Refused(page),
        ApiError::NoAnswer(Failure::Other),
        ApiError::Stopped,
    ] {
        assert!(!is_lost(&SessionError::Api(error)));
    }
    assert!(!is_lost(&SessionError::DamagedJournal));
}

#[test]
fn every_end_has_its_word_in_the_log() {
    let ends = [
        ServerEnd::Unspecified,
        ServerEnd::Administrator,
        ServerEnd::NoProgress,
        ServerEnd::PausedTimeout,
    ];
    assert_eq!(
        ends.map(ServerEnd::name),
        [
            "unspecified",
            "administrator",
            "no_progress",
            "paused_timeout"
        ]
    );
}
