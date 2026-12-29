//! A viewer's player on a server of the test's own, and what it hears.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::api::ApiError;
use crate::catalog::title::Title;
use crate::home_layout::new_id;
use crate::player_session::asks::{Answer, Asks};
use crate::player_session::attempt::Asked;
use crate::player_session::connection::Connection;
use crate::player_session::error::SessionError;
use crate::player_session::viewer::Viewer;
use crate::player_subtitles::served_play::ServedPlay;
use crate::sign_in::SignIn;
use crate::sign_in::tests::{signed_in, tokens};
use crate::test_http::{Reply, Request, TestServer};

pub const NEVER: Duration = Duration::from_secs(3600);

/// The refresh tokens that were sent, one for each login that the server refused.
type Renewed = Arc<Mutex<Vec<String>>>;

/// A folder of the test's own, removed with it.
pub struct Folder(pub PathBuf);

impl Folder {
    pub fn new() -> Self {
        Folder(std::env::temp_dir().join(format!("bale-journal-{}", new_id())))
    }

    pub fn journal(&self) -> PathBuf {
        self.0.join("playback.v1.json")
    }

    /// What the journal holds of its only session.
    pub fn entry(&self) -> Value {
        let entries = self.entries();
        assert_eq!(entries.len(), 1);
        entries[0].clone()
    }

    pub fn entries(&self) -> Vec<Value> {
        serde_json::from_slice(&std::fs::read(self.journal()).unwrap()).unwrap()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn owner(origin: &str) -> Value {
    json!({ "origin": origin, "login_id": "login", "account_id": "account", "profile_id": "profile",
        "installation_id": "installation" })
}

/// The server for a viewer who stays until somebody else is chosen.
pub fn connection(server: &TestServer) -> (Connection, Arc<SignIn>, Renewed) {
    let renewed = Renewed::default();
    let sent = renewed.clone();
    let session = signed_in(&server.base, move |refresh_token| {
        sent.lock().unwrap().push(refresh_token.to_owned());
        tokens("second")
    });
    let sign_in = session.sign_in().unwrap().clone();
    let viewer = sign_in.known().viewer;
    let connection = Connection::new(Arc::new(session), viewer).unwrap();
    (connection, sign_in, renewed)
}

pub struct Player {
    viewer: Viewer,
    answers: Receiver<(u64, Answer)>,
    early: RefCell<HashMap<u64, Answer>>,
    asked: Cell<u64>,
    pub sign_in: Arc<SignIn>,
    pub renewed: Renewed,
}

impl Player {
    /// What plays as the player's face reads it: the plan's id, and what was asked for.
    pub fn playing(&self, attempt: u64) -> Option<(Option<String>, Asked)> {
        let (plan, asked) = self.viewer.playing(attempt)?;
        Some((plan.plan_id.clone(), asked))
    }

    /// The viewer's picks that play now, as the player reads them.
    pub fn played_tracks(&self, attempt: u64, title: &Title) -> Value {
        let played = self.viewer.played_tracks(attempt, &title.played());
        serde_json::to_value(played).unwrap()
    }

    /// Another profile acts from now on.
    pub fn change_viewer(&self) {
        self.sign_in.use_profile(Some("other".into()), None);
    }

    pub fn open(server: &TestServer, folder: &Folder, interval: Duration) -> Player {
        let player = Player::without_journal(server, interval);
        let journal = json!({ "journal_of": owner(&server.base), "path": folder.journal() });
        player.run(journal).unwrap();
        player
    }

    pub fn without_journal(server: &TestServer, interval: Duration) -> Player {
        let (connection, sign_in, renewed) = connection(server);
        let (sender, answers) = channel();
        let sender = Mutex::new(sender);
        let asks = Asks::new(move |number, answer| {
            let _ = sender.lock().unwrap().send((number, answer));
        });
        let arguments = json!({ "profile_id": "profile", "viewer": sign_in.known().viewer });
        let arguments = serde_json::from_value(arguments).unwrap();
        Player {
            viewer: Viewer::open(connection, arguments, interval, asks),
            answers,
            early: RefCell::default(),
            asked: Cell::new(0),
            sign_in,
            renewed,
        }
    }

    pub fn ask(&self, question: Value) -> u64 {
        let number = self.asked.get() + 1;
        self.asked.set(number);
        self.viewer.ask(number, question.to_string().as_bytes());
        number
    }

    pub fn served_play(&self, attempt: u64) -> ServedPlay {
        self.viewer.served_play(attempt)
    }

    pub fn call_off(&self, number: u64) {
        self.viewer.call_off(number);
    }

    pub fn answer(&self, number: u64) -> Result<Value, SessionError> {
        let answer = loop {
            if let Some(answer) = self.early.borrow_mut().remove(&number) {
                break answer;
            }
            let heard = self.answers.recv_timeout(Duration::from_secs(10));
            let (number, answer) = heard.expect("an answer");
            self.early.borrow_mut().insert(number, answer);
        };
        answer.map(|json| serde_json::from_slice(&json).unwrap())
    }

    pub fn run(&self, question: Value) -> Result<Value, SessionError> {
        self.answer(self.ask(question))
    }

    /// Asks something about the session that is called `session`.
    pub fn at(&self, ask: &str, position: f64, is_paused: bool) -> Result<Value, SessionError> {
        self.run(place(ask, position, is_paused))
    }
}

pub fn place(ask: &str, position: f64, is_paused: bool) -> Value {
    json!({ "ask": ask, "session": "session", "position": position, "is_paused": is_paused })
}

pub fn body(request: &Request) -> Value {
    serde_json::from_slice(&request.body).unwrap_or_default()
}

pub fn reply(status: u16, body: Value) -> Reply {
    Reply::Full {
        status,
        headers: vec![(
            "Content-Type".to_owned(),
            if status < 400 {
                "application/json"
            } else {
                "application/problem+json"
            }
            .to_owned(),
        )],
        body: body.to_string().into_bytes(),
    }
}

pub fn capabilities() -> Value {
    json!({ "installation_id": "installation", "state": "available", "allowed": true,
        "protocol_versions": [3], "features": ["sequenced_progress_v1"] })
}

/// Takes whatever it is told.
pub fn agreeable(request: &Request) -> Reply {
    let told = body(request);
    match request.method.as_str() {
        "GET" => reply(200, capabilities()),
        "DELETE" => reply(
            200,
            json!({ "outcome": "stopped", "stop_id": told["stop_id"] }),
        ),
        _ => {
            let accepted = json!({ "sequence": told["sequence"], "position": told["position"],
                "is_paused": told["is_paused"] });
            reply(200, json!({ "outcome": "applied", "accepted": accepted }))
        }
    }
}

pub fn problem(status: u16, code: &str, reason: Value) -> Reply {
    let kind = format!("https://siloserver.org/docs/api/v2/problems/{code}");
    reply(
        status,
        json!({ "type": kind, "title": "Problem", "status": status, "reason": reason }),
    )
}

/// A session that is attached at the film's beginning.
pub fn playing(server: &TestServer, folder: &Folder) -> Player {
    let player = Player::open(server, folder, NEVER);
    player.at("attach", 0.0, false).unwrap();
    player
}

pub fn bodies(server: &TestServer) -> Vec<Value> {
    server.requests().iter().map(body).collect()
}

pub fn told(server: &TestServer, field: &str) -> Vec<Value> {
    bodies(server)
        .iter()
        .map(|body| body[field].clone())
        .collect()
}

pub fn methods(server: &TestServer) -> Vec<String> {
    server
        .requests()
        .into_iter()
        .map(|request| request.method)
        .collect()
}

pub fn is_impossible(result: Result<Value, SessionError>, expected: &str) -> bool {
    matches!(result, Err(SessionError::Impossible(message)) if message == expected)
}

pub fn is_invalid(result: Result<Value, SessionError>, expected: &str) -> bool {
    matches!(result, Err(SessionError::Api(ApiError::Invalid(message))) if message == expected)
}

pub fn is_stopped(result: Result<Value, SessionError>) -> bool {
    matches!(result, Err(SessionError::Api(ApiError::Stopped)))
}

/// The server holds back its answer to a report until the test ends.
pub fn silent_to_reports() -> (TestServer, std::sync::mpsc::Sender<()>) {
    let (release, held) = channel::<()>();
    let held = Mutex::new(held);
    let server = TestServer::start(move |request| {
        if request.method == "POST" && body(request)["sequence"] == 1 {
            let _ = held.lock().unwrap().recv_timeout(Duration::from_secs(8));
        }
        agreeable(request)
    });
    (server, release)
}

pub fn wait_until(is_so: impl Fn() -> bool) {
    let began = Instant::now();
    while !is_so() {
        assert!(began.elapsed() < Duration::from_secs(10), "it never came");
        std::thread::sleep(Duration::from_millis(5));
    }
}
