//! The changes as the app's first version (PlaybackSettingsFeed.cs, SubtitleSettingsFeed.cs) made them, with what the
//! server answered, was asked and what was known afterwards.

use std::collections::BTreeMap;

use serde::Deserialize;

use super::*;

#[derive(Deserialize)]
struct Case {
    /// Status and body of every read.
    read: (u16, String),
    /// Those of a change: each of them gave the same steps.
    answers: Vec<(u16, String)>,
    steps: Vec<Step>,
}

#[derive(Deserialize)]
struct Step {
    /// A [`Change`], or the name of the call that reads the subtitle settings.
    change: Value,
    /// "READ" for a read.
    asked: Vec<String>,
    #[serde(default)]
    failed: bool,
    /// The settings that are another value than before the step.
    #[serde(default)]
    news: BTreeMap<String, Value>,
}

fn reply((status, body): &(u16, String)) -> Reply {
    Reply::Full {
        status: *status,
        headers: Vec::new(),
        body: body.clone().into_bytes(),
    }
}

/// "playback.audio_language" and so on.
fn by_name(settings: &ViewerSettings) -> BTreeMap<String, Value> {
    let known = serde_json::to_value(settings.known()).unwrap();
    let mut named = BTreeMap::new();
    for part in ["playback", "subtitles"] {
        for (name, value) in known[part].as_object().unwrap() {
            named.insert(format!("{part}.{name}"), value.clone());
        }
    }
    named
}

/// The body apart, for the members of an object may come in any order.
fn split(asked: &str) -> (&str, Option<Value>) {
    match asked.split_once('{') {
        Some((start, _)) => (start, serde_json::from_str(&asked[start.len()..]).ok()),
        None => (asked, None),
    }
}

fn asked_since(server: &TestServer, start: usize) -> Vec<String> {
    let requests = server.requests().into_iter().skip(start);
    let asked = requests.map(|request| {
        let Some(setting) = request
            .target
            .strip_prefix("/api/v2/settings/values/playback.")
        else {
            return "READ".to_owned();
        };
        let body = String::from_utf8(request.body).unwrap();
        let asked = format!("{} {setting} {body}", request.method);
        asked.trim_end().to_owned()
    });
    asked.collect()
}

fn play(case: &Case, answer: &(u16, String)) {
    let (read, change) = (case.read.clone(), answer.clone());
    let server = TestServer::start(move |request| {
        reply(if request.method == "GET" {
            &read
        } else {
            &change
        })
    });
    let settings = ViewerSettings::default();
    let mut known = BTreeMap::new();
    for step in &case.steps {
        let what = format!("{:?}, {answer:?}: {}", case.read, step.change);
        let start = server.requests().len();
        let stop = Stop::default();
        let done = match step.change.as_str() {
            Some("settings.subtitles") => settings.read_subtitles(api(&server, &stop), 0).map(drop),
            Some(call) => panic!("{call}"),
            None => {
                let change: Change = serde_json::from_value(step.change.clone()).unwrap();
                settings.change(api(&server, &stop), 0, &change)
            }
        };
        assert_eq!(done.is_err(), step.failed, "{what}");
        let asked = asked_since(&server, start);
        let asked: Vec<_> = asked.iter().map(|asked| split(asked)).collect();
        let first: Vec<_> = step.asked.iter().map(|asked| split(asked)).collect();
        assert_eq!(asked, first, "{what}");
        known.extend(step.news.clone());
        assert_eq!(by_name(&settings), known, "{what}");
    }
}

#[test]
fn changes_are_those_of_the_first_version() {
    let cases = include_str!("../../../tests/fixtures/viewer-settings-changes.json");
    let cases: Vec<Case> = serde_json::from_str(cases).unwrap();
    assert_eq!(cases.len(), 23);
    for case in &cases {
        for answer in &case.answers {
            play(case, answer);
        }
    }
}
