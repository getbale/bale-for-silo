//! What two addresses on trial come to: every status with every kind of body to one question after the other, bodies at the
//! limit of their length, and odd fields. Recorded from the C# class that asked them.

use std::sync::Mutex;

use bale_core::api::{Api, Stop};
use bale_core::server_probe::SetupArguments;
use bale_core::session_memory::Memory;
use bale_core::test_http::{Reply, TestServer};

use super::*;
use crate::page::Call as _;
use crate::sign_in_page::texts::probe_failure;

const ADDRESSES: [&str; 2] = ["/first", "/last"];
const QUESTIONS: [&str; 5] = [
    "/api/v2/system/info",
    "/api/v2/system/setup",
    "/api/v2/auth/signup",
    "/api/v2/system/identity",
    "/Branding/Configuration",
];

/// Status (0: the connection ends), content type, body, and the length it is filled up to with spaces.
type Recorded = (u16, Option<String>, String, Option<usize>);
/// Of each address, which answer each question gets.
type Trial = [[usize; QUESTIONS.len()]; ADDRESSES.len()];

#[derive(serde::Deserialize)]
struct Samples {
    answers: Vec<Recorded>,
    outcomes: Vec<Recording>,
    cases: Vec<(Trial, usize)>,
}

#[derive(Debug, Default, PartialEq, serde::Deserialize)]
struct Recording {
    /// The one that is a server.
    address: Option<usize>,
    needs_setup: bool,
    signup: bool,
    server_id: Option<String>,
    error: Option<String>,
    contracts: Vec<String>,
    requests: Vec<String>,
}

fn reply((status, kind, body, length): &Recorded) -> Reply {
    if *status == 0 {
        return Reply::Drop;
    }
    let mut body = body.clone().into_bytes();
    body.resize(length.unwrap_or(body.len()), b' ');
    let kind = kind
        .iter()
        .map(|kind| ("Content-Type".to_owned(), kind.clone()));
    Reply::Full {
        status: *status,
        headers: kind.collect(),
        body,
    }
}

/// Asks the addresses one after the other, as the page does.
fn try_addresses(server: &str) -> Recording {
    let mut recording = Recording::default();
    for (index, path) in ADDRESSES.iter().enumerate() {
        let last = index + 1 == ADDRESSES.len();
        let call = Call {
            task: Task::Setup(SetupArguments { last }),
            server: format!("{server}{path}"),
            device: Arc::new(device()),
            ticket: 0,
        };
        let api = Api {
            server,
            headers: &[],
            stop: &Stop::default(),
        };
        let Ok(Answer::Setup(setup)) = call.make(api, &Memory::default()) else {
            unreachable!()
        };
        recording.contracts.push(format!("{:?}", setup.contract));
        match setup.outcome {
            Outcome::TryNext => continue,
            Outcome::Ready { signup, server_id } => {
                recording.address = Some(index);
                (recording.signup, recording.server_id) = (signup, server_id);
            }
            Outcome::NeedsSetup => {
                (recording.address, recording.needs_setup) = (Some(index), true);
            }
            outcome => recording.error = Some(probe_failure(&outcome)),
        }
        return recording;
    }
    unreachable!()
}

#[test]
fn every_answer_means_what_was_recorded() {
    let samples = include_str!("../../../tests/data/server-answers.json");
    let samples: Samples = serde_json::from_str(samples).unwrap();
    let answers = Arc::new(samples.answers);
    // Each part on a server of its own, all at the same time: together they take many seconds.
    std::thread::scope(|scope| {
        for cases in samples.cases.chunks(samples.cases.len().div_ceil(8)) {
            scope.spawn(|| compare(cases, &answers, &samples.outcomes));
        }
    });
}

fn compare(cases: &[(Trial, usize)], answers: &Arc<Vec<Recorded>>, outcomes: &[Recording]) {
    let trial = Arc::new(Mutex::new(Trial::default()));
    let (known, asked_for) = (Arc::clone(answers), Arc::clone(&trial));
    let server = TestServer::start(move |request| {
        let path = request.path();
        let place =
            |all: &[&str], fits: &dyn Fn(&str) -> bool| all.iter().position(|one| fits(one));
        let address = place(&ADDRESSES, &|one| path.starts_with(one)).unwrap();
        let question = place(&QUESTIONS, &|one| path.ends_with(one)).unwrap();
        let answer = asked_for.lock().unwrap()[address][question];
        reply(&known[answer])
    });
    let mut asked = 0;
    for (answered, outcome) in cases {
        *trial.lock().unwrap() = *answered;
        let mut result = try_addresses(&server.base);
        let requests = server.requests();
        let targets = requests[asked..].iter();
        result.requests = targets.map(|request| request.target.clone()).collect();
        asked = requests.len();
        let given = answered.map(|address| address.map(|answer| &answers[answer]));
        assert_eq!(result, outcomes[*outcome], "{given:?}");
    }
}
