//! Every body and rule of a session as the app's first version (PlaybackStartBuilder.cs, PlaybackReplan.cs,
//! PlaybackClient.cs) had it, recorded while its own tests ran, compared byte for byte.
//!
//! The fixture has one value a line that comes more than once, an empty line, and then a case a line: its name, what it
//! was given and what came of it. «n» stands for the value on line n, from 0.

use serde_json::Value;

use crate::player_session::body_probe::outcome;

const CASES: &str = include_str!("../../../tests/fixtures/player-session-bodies.txt");

/// A line of a fixture with the values it shares with others.
pub(crate) fn whole(text: &str, shared: &[String]) -> String {
    let mut parts = text.split('«');
    let mut whole = parts.next().unwrap().to_owned();
    for part in parts {
        let (number, rest) = part.split_once('»').unwrap();
        whole.push_str(&shared[number.parse::<usize>().unwrap()]);
        whole.push_str(rest);
    }
    whole
}

/// The first version threw; what it said stands for which mistake it was.
fn refused(output: &Value) -> Option<(&str, &str)> {
    Some((output["error"].as_str()?, output["message"].as_str()?))
}

/// Every new plan has an id of its own.
fn without_request_id(body: &str) -> String {
    let field = r#""replan_request_id":""#;
    let Some((before, after)) = body.split_once(field) else {
        return body.to_owned();
    };
    let (_, rest) = after.split_once('"').unwrap();
    format!(r#"{before}{field}replan-id"{rest}"#)
}

#[test]
fn every_body_is_what_it_was() {
    let (values, cases) = CASES.split_once("\n\n").unwrap();
    let mut shared = Vec::new();
    for value in values.lines() {
        let value = whole(value, &shared);
        shared.push(value);
    }
    let mut wrong = Vec::new();
    let mut compared = 0;
    for case in cases.lines() {
        let mut parts = case.splitn(3, '\t');
        let name = parts.next().unwrap();
        let input = serde_json::from_str(&whole(parts.next().unwrap(), &shared)).unwrap();
        let expected = whole(parts.next().unwrap(), &shared);
        let actual = outcome(name, &input).unwrap_or_else(|error| panic!("{name}: {error}"));
        let actual = without_request_id(actual.get());
        let is_same = match refused(&serde_json::from_str(&expected).unwrap()) {
            Some(error) => is_refusal(name, error, &actual),
            None => actual == expected,
        };
        compared += 1;
        if !is_same {
            wrong.push(first_difference(name, &expected, &actual));
        }
    }
    let first = wrong
        .iter()
        .take(12)
        .cloned()
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        wrong.is_empty(),
        "{} of {compared} differ\n{first}",
        wrong.len()
    );
    assert!(compared > 100, "{compared}");
}

/// The bodies are long: only the piece around the first byte that differs.
fn first_difference(name: &str, was: &str, is: &str) -> String {
    let same = was.bytes().zip(is.bytes()).take_while(|(a, b)| a == b);
    let from = same.count().saturating_sub(60);
    let piece = |text: &str| {
        let bytes = &text.as_bytes()[from.min(text.len())..];
        String::from_utf8_lossy(&bytes[..bytes.len().min(180)]).into_owned()
    };
    format!("{name}\n  was {}\n  is  {}", piece(was), piece(is))
}

/// Which exception stood for a mistake that has a name now.
fn is_refusal(name: &str, (kind, message): (&str, &str), actual: &str) -> bool {
    let expected = match (kind, message) {
        ("InvalidDataException", "The playback plan has no recovery identity.") => "no_identity",
        ("ArgumentOutOfRangeException", message) if message.contains("attemptCount") => "count",
        ("ArgumentOutOfRangeException", message) if message.contains("osition") => "position",
        ("ArgumentOutOfRangeException", message) if message.contains("Index") => "tracks",
        ("ArgumentException", message) if message.contains("Software video") => "software_decoder",
        ("ArgumentOutOfRangeException", message) if message.contains("device") => "channels",
        ("ArgumentOutOfRangeException", message) if message.contains("selection") => {
            return ["\"audio\"", "\"subtitle\""].contains(&actual);
        }
        _ => panic!("{name}: {kind} {message}"),
    };
    actual == format!("\"{expected}\"")
}
