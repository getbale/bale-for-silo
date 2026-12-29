//! A player's questions and answers as JSON: how the tests ask them.

use std::collections::HashMap;
use std::ops::Deref;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};

use super::attempt::Attempt;
use super::contract::StartBody;
use super::ended::ServerEnd;
use super::error::SessionError;
use super::features::Negotiated;
use super::journal::Owner;
use super::plan_summary::Figures;
use super::plays::{NewPlanQuestion, Plays, StartQuestion, Starting};
use super::reporter_queue::{Job, Reported};
use super::viewer::Viewer;
use crate::api::Stop;
use crate::playback_plan::PlaybackDecision;
use crate::track_preferences::PlayerTrackKind;

/// The JSON of an answer.
pub type Answer = Result<Vec<u8>, SessionError>;

/// The questions that are open. Each has a number, is answered once and can be called off meanwhile.
pub struct Asks {
    /// Hears every answer, from whichever thread has it.
    hear: Box<dyn Fn(u64, Answer) + Send + Sync>,
    open: Mutex<HashMap<u64, Arc<Stop>>>,
}

impl Asks {
    pub fn new(hear: impl Fn(u64, Answer) + Send + Sync + 'static) -> Self {
        Asks {
            hear: Box::new(hear),
            open: Mutex::default(),
        }
    }

    fn open(&self) -> MutexGuard<'_, HashMap<u64, Arc<Stop>>> {
        self.open.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn begin(&self, number: u64) -> Arc<Stop> {
        let stop = Arc::new(Stop::default());
        self.open().insert(number, stop.clone());
        stop
    }

    /// Nobody waits for this answer anymore.
    pub fn call_off(&self, number: u64) {
        if let Some(stop) = self.open().get(&number) {
            stop.stop();
        }
    }

    pub fn call_off_all(&self) {
        self.open().values().for_each(|stop| stop.stop());
    }

    pub fn answer(&self, number: u64, answer: Answer) {
        self.open().remove(&number);
        (self.hear)(number, answer);
    }
}

fn json(value: &impl Serialize) -> Answer {
    serde_json::to_vec(value).map_err(|_| SessionError::Broken("an answer is not JSON"))
}

/// Questions whose answer comes from the server.
#[derive(Deserialize)]
#[serde(tag = "ask", rename_all = "snake_case")]
pub enum Request {
    /// Asks what the server offers, for a start that will come. The question's number names the head start.
    HeadStart {},
    Offer {
        head_start: Option<u64>,
        /// Whoever starts is told here whether they may.
        starts: Option<Starting>,
    },
    Start(Box<StartQuestion>),
    NewPlan(Box<NewPlanQuestion>),
    /// Whether the server took it.
    Summary {
        plan: u64,
        #[serde(flatten)]
        figures: Figures,
    },
}

/// What the player tells or wants to know at once. Nothing is asked of the server.
#[derive(Deserialize)]
#[serde(tag = "ask", rename_all = "snake_case")]
pub enum Note {
    /// The play goes on with the answer to the question that is numbered so.
    TakePlan {
        attempt: u64,
        answer: u64,
    },
    SwitchesAudio {
        attempt: u64,
        audio: i32,
    },
    SwitchedAudio {
        attempt: u64,
        audio: i32,
    },
    /// The viewer picked a track. It waits for a plan that plays it (`Plays::played_tracks`).
    PicksTrack {
        attempt: u64,
        kind: PlayerTrackKind,
        index: i32,
    },
    /// The pick's change was refused, failed or was given up.
    RefusesTrack {
        attempt: u64,
        pick: u64,
    },
    /// The plan that plays now gets a number, by which its summary names it.
    RememberPlan {
        attempt: u64,
    },
    /// The play is over.
    Forget {
        attempt: u64,
    },
    /// For tests: a play that no server was asked for. Answers its number.
    Assume(Box<Assumed>),
}

#[derive(Deserialize)]
pub struct Assumed {
    start: StartBody,
    installation: String,
    added: Vec<String>,
    decision: PlaybackDecision,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Question {
    Report(Job),
    Request(Request),
    Note(Note),
    Journal(OpenJournal),
}

/// Opens the journal, once. A session can be reported from then on.
#[derive(Deserialize)]
struct OpenJournal {
    journal_of: Owner,
    /// Without it, the journal is forgotten with the viewer.
    path: Option<PathBuf>,
}

/// A viewer who is asked with JSON.
pub struct AskedViewer {
    viewer: Viewer,
    asks: Arc<Asks>,
}

impl AskedViewer {
    pub fn new(viewer: Viewer, asks: Asks) -> Self {
        Self {
            viewer,
            asks: Arc::new(asks),
        }
    }

    /// Never waits. What needs no server is answered at once, on this thread, and the rest from another.
    pub fn ask(&self, number: u64, question: &[u8]) {
        let stop = self.asks.begin(number);
        let answer = match serde_json::from_slice(question) {
            Ok(Question::Request(request)) => {
                return self.plays().ask(&self.asks, number, request, stop);
            }
            Ok(Question::Report(job)) => {
                let asks = self.asks.clone();
                return self.viewer.report(job, stop, move |reported| {
                    asks.answer(number, reported.and_then(json_of));
                });
            }
            Ok(Question::Note(note)) => self.plays().note(number, note),
            Ok(Question::Journal(OpenJournal { journal_of, path })) => {
                (self.open_journal(journal_of, path)).and_then(|()| json(&()))
            }
            Err(_) => Err(SessionError::Broken("the player's question is unknown")),
        };
        self.asks.answer(number, answer);
    }

    pub fn call_off(&self, number: u64) {
        self.asks.call_off(number);
        self.viewer.call_off(number);
    }
}

impl Deref for AskedViewer {
    type Target = Viewer;

    fn deref(&self) -> &Viewer {
        &self.viewer
    }
}

impl Drop for AskedViewer {
    fn drop(&mut self) {
        self.asks.call_off_all();
    }
}

/// As the caller reads it.
fn json_of(reported: Reported) -> Answer {
    match reported {
        Reported::Done => json(&()),
        Reported::Replayed(count) => json(&count),
        Reported::Over(end) => json(&serde_json::json!({ "end": end.map(ServerEnd::name) })),
    }
}

impl Plays {
    /// Never waits. The answer comes from the question's own thread.
    pub fn ask(self: &Arc<Self>, asks: &Arc<Asks>, number: u64, request: Request, stop: Arc<Stop>) {
        // Whoever asks next may name the head start already.
        if matches!(request, Request::HeadStart {}) {
            self.keep_head_start(number, stop.clone());
        }
        let (plays, hears) = (self.clone(), asks.clone());
        let thread = std::thread::Builder::new().name("bale-play".into());
        let run = move || {
            let answered = AssertUnwindSafe(|| plays.answer(number, request, &stop));
            let panicked = Err(SessionError::Broken("a play's question panicked"));
            hears.answer(number, catch_unwind(answered).unwrap_or(panicked));
        };
        if let Err(error) = thread.spawn(run) {
            asks.answer(number, Err(error.into()));
        }
    }

    fn answer(&self, number: u64, request: Request, stop: &Stop) -> Answer {
        match request {
            Request::HeadStart {} => {
                self.run_head_start(number);
                json(&())
            }
            Request::Offer { head_start, starts } => json(&self.offer(head_start, starts, stop)?),
            Request::Start(question) => json(&self.start(number, *question, stop)?),
            Request::NewPlan(question) => json(&self.new_plan(number, *question, stop)?),
            Request::Summary { plan, figures } => json(&self.summary(plan, &figures, stop)?),
        }
    }

    /// Answers at once. Only a test's assumed play is kept under the question's number.
    pub fn note(&self, number: u64, note: Note) -> Answer {
        match note {
            Note::TakePlan { attempt, answer } => json(&self.take_plan(attempt, answer)?),
            Note::SwitchesAudio { attempt, audio } => json(&self.switches_audio(attempt, audio)?),
            Note::SwitchedAudio { attempt, audio } => json(&self.switched_audio(attempt, audio)?),
            Note::PicksTrack {
                attempt,
                kind,
                index,
            } => json(&self.pick_track(attempt, kind, index)?),
            Note::RefusesTrack { attempt, pick } => json(&self.refuse_track(attempt, pick)?),
            Note::RememberPlan { attempt } => json(&self.remember_plan(attempt)?),
            Note::Forget { attempt } => json(&self.forget(attempt)),
            Note::Assume(assumed) => {
                let negotiated = Negotiated {
                    added: assumed.added,
                    estimate_kbps: None,
                };
                let (start, installation) = (assumed.start, assumed.installation);
                let play = Attempt::new(start, installation, negotiated, assumed.decision);
                let play = play.ok_or(SessionError::Impossible("the decision isn't playable"))?;
                self.keep(number, play);
                json(&number)
            }
        }
    }
}
