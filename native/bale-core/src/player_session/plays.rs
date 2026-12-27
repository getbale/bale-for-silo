//! What a viewer's player asks about its plays: whether one may start, the start, new plans, and how a plan went. A
//! question that waits for the server has a thread of its own, away from the reports' queue: a start doesn't wait for
//! the last play's stop.

use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use serde::{Deserialize, Serialize};

use super::asks::{Answer, Asks, json};
use super::attempt::{Asked, Attempt, NO_DECISION, NewPlan};
use super::connection::Connection;
use super::contract::StartBody;
use super::delivery_choice::DeliveryChoice;
use super::error::SessionError;
#[cfg(feature = "debug-probes")]
use super::features::Negotiated;
use super::features::{self, Limits, negotiate_start};
use super::head_start::{self, HeadStart};
use super::plan_summary::{self, Figures, PlanIdentity};
use super::replan_body::QualityStep;
use super::start_body::{InvalidStart, StartArguments, start_body};
use crate::api::Stop;
use crate::playback_calls::session;
use crate::playback_plan::{PlaybackDecision, PlaybackPlan};
use crate::sign_in::Renewal;
use crate::track_preferences::{PlayedTitle, PlayerTrackKind, PlayerTrackPlayed};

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
    /// For the .NET tests: a play that no server was asked for. Answers its number.
    #[cfg(feature = "debug-probes")]
    Assume(Box<Assumed>),
}

#[derive(Deserialize)]
pub struct Starting {
    profile_id: String,
    installation: String,
}

#[derive(Deserialize)]
pub struct StartQuestion {
    arguments: Option<StartArguments>,
    #[cfg(feature = "debug-probes")]
    body: Option<StartBody>,
    #[serde(default)]
    delivery: DeliveryChoice,
    installation: String,
    /// What the offer named.
    #[serde(default)]
    server_features: Vec<Option<String>>,
    connection: features::Connection,
}

#[derive(Deserialize)]
pub struct NewPlanQuestion {
    attempt: u64,
    #[serde(flatten)]
    wanted: NewPlan,
    lowered: Option<QualityStep>,
    limits: Limits,
}

#[cfg(feature = "debug-probes")]
#[derive(Deserialize)]
pub struct Assumed {
    start: StartBody,
    installation: String,
    added: Vec<String>,
    decision: PlaybackDecision,
}

#[derive(Serialize)]
struct Started<'a> {
    decision: &'a PlaybackDecision,
    /// The play's number, if there is one.
    attempt: Option<u64>,
    asked: Option<Asked>,
    /// The speed test's reading that was sent.
    estimate_kbps: Option<i32>,
    took_ms: f64,
}

#[derive(Serialize)]
struct Remembered {
    plan: u64,
    /// The server takes its summary.
    is_wanted: bool,
}

#[derive(Default)]
struct Kept {
    head_starts: HashMap<u64, Arc<HeadStart>>,
    attempts: HashMap<u64, Arc<Mutex<Attempt>>>,
    plans: HashMap<u64, PlanIdentity>,
    remembered: u64,
}

pub struct Plays {
    server: Arc<Connection>,
    profile_id: String,
    kept: Mutex<Kept>,
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Plays {
    pub fn new(server: Arc<Connection>, profile_id: String) -> Self {
        Plays {
            server,
            profile_id,
            kept: Mutex::default(),
        }
    }

    /// Never waits. The answer comes from the question's own thread.
    pub fn ask(self: &Arc<Self>, asks: &Arc<Asks>, number: u64, request: Request, stop: Arc<Stop>) {
        // Whoever asks next may name the head start already.
        if matches!(request, Request::HeadStart {}) {
            let mut kept = locked(&self.kept);
            kept.head_starts.retain(|_, old| !old.is_expired());
            let head_start = Arc::new(HeadStart::new(stop.clone()));
            kept.head_starts.insert(number, head_start);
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

    /// A head start's answer no longer counts.
    pub fn call_off(&self, number: u64) {
        if let Some(head_start) = self.head_start(number) {
            head_start.call_off();
        }
    }

    fn answer(&self, number: u64, request: Request, stop: &Stop) -> Answer {
        match request {
            Request::HeadStart {} => {
                if let Some(head_start) = self.head_start(number) {
                    head_start.run(&self.server);
                }
                json(&())
            }
            Request::Offer { head_start, starts } => self.offer(head_start, starts, stop),
            Request::Start(question) => self.start(number, *question, stop),
            Request::NewPlan(question) => self.new_plan(number, *question, stop),
            Request::Summary { plan, figures } => {
                let plan = locked(&self.kept).plans.remove(&plan);
                let plan = plan.ok_or(SessionError::Impossible("there is no such plan"))?;
                json(&plan_summary::send(&self.server, stop, &plan, &figures)?)
            }
        }
    }

    /// An old one is gone, and its start asks itself.
    fn head_start(&self, number: u64) -> Option<Arc<HeadStart>> {
        locked(&self.kept).head_starts.get(&number).cloned()
    }

    fn offer(&self, head_start: Option<u64>, starts: Option<Starting>, stop: &Stop) -> Answer {
        if let Some(starting) = &starts
            && starting.profile_id != self.profile_id
        {
            return Err(SessionError::Impossible("The playback profile changed."));
        }
        let head_start = head_start.and_then(|number| self.head_start(number));
        let offer = head_start::offer(&self.server, stop, head_start.as_deref())?;
        if let Some(starting) = &starts {
            head_start::admit(&offer.capabilities, &starting.installation)?;
        }
        json(&offer)
    }

    fn start(&self, number: u64, question: StartQuestion, stop: &Stop) -> Answer {
        let connection = question.connection;
        let (installation, offered) = (
            question.installation.clone(),
            question.server_features.clone(),
        );
        let start = question.start()?;
        let (sent, negotiated) = negotiate_start(&start, &installation, &offered, connection);
        let sent = serde_json::to_string(&sent);
        let sent = sent.map_err(|_| SessionError::Broken("a start is not JSON"))?;
        let asked = Instant::now();
        let decision = self
            .server
            .ask(stop, Renewal::Never, |api| session::start(api, &sent))?;
        let took_ms = asked.elapsed().as_secs_f64() * 1000.0;
        let decision = decision.ok_or(NO_DECISION)?;
        let estimate_kbps = negotiated.estimate_kbps;
        let is_play = decision.is_playable();
        let play = is_play.then(|| Attempt::new(start, installation, negotiated, decision.clone()));
        let asked = play.flatten().map(|attempt| self.keep(number, attempt));
        json(&Started {
            decision: &decision,
            attempt: asked.is_some().then_some(number),
            asked,
            estimate_kbps,
            took_ms,
        })
    }

    /// Nothing else of the play waits while the server is asked.
    fn new_plan(&self, number: u64, asked: NewPlanQuestion, stop: &Stop) -> Answer {
        let attempt = self.attempt(asked.attempt)?;
        let lowered = asked.lowered.as_ref();
        let question = locked(&attempt).question(number, asked.wanted, lowered, asked.limits)?;
        let decision = question.send(&self.server, stop)?;
        let answer = locked(&attempt).answered(&question, decision, self.server.address())?;
        json(&answer)
    }

    /// What `read` finds in the plan that the play has now. None once the play is over.
    pub fn read_plan<T>(&self, attempt: u64, read: impl FnOnce(&PlaybackPlan) -> T) -> Option<T> {
        let attempt = self.attempt(attempt).ok()?;
        let attempt = locked(&attempt);
        Some(read(attempt.plan()))
    }

    /// The plan that the play has now, with what it asked for. None once the play is over.
    pub fn playing(&self, attempt: u64) -> Option<(PlaybackPlan, Asked)> {
        let attempt = self.attempt(attempt).ok()?;
        let attempt = locked(&attempt);
        Some((attempt.plan().clone(), attempt.asked()))
    }

    /// The viewer's picks that play now, once each, with what remembers them for `title`.
    pub fn played_tracks(&self, attempt: u64, title: &PlayedTitle) -> Vec<PlayerTrackPlayed> {
        let attempt = self.attempt(attempt).ok();
        attempt.map_or_else(Vec::new, |attempt| {
            locked(&attempt).take_played_tracks(title)
        })
    }

    fn keep(&self, number: u64, attempt: Attempt) -> Asked {
        let asked = attempt.asked();
        let attempt = Arc::new(Mutex::new(attempt));
        locked(&self.kept).attempts.insert(number, attempt);
        asked
    }

    fn attempt(&self, number: u64) -> Result<Arc<Mutex<Attempt>>, SessionError> {
        let attempt = locked(&self.kept).attempts.get(&number).cloned();
        attempt.ok_or(SessionError::Impossible("there is no such play"))
    }

    /// Answers at once. Only a test's assumed play is kept under the question's number.
    #[cfg_attr(not(feature = "debug-probes"), allow(unused_variables))]
    pub fn note(&self, number: u64, note: Note) -> Answer {
        match note {
            Note::TakePlan { attempt, answer } => {
                let attempt = self.attempt(attempt)?;
                json(&locked(&attempt).take(answer)?)
            }
            Note::SwitchesAudio { attempt, audio } => {
                let attempt = self.attempt(attempt)?;
                json(&locked(&attempt).switches_audio_itself(audio))
            }
            Note::SwitchedAudio { attempt, audio } => {
                let attempt = self.attempt(attempt)?;
                json(&locked(&attempt).take_switched_audio(audio)?)
            }
            Note::PicksTrack {
                attempt,
                kind,
                index,
            } => {
                let attempt = self.attempt(attempt)?;
                json(&locked(&attempt).pick_track(kind, index))
            }
            Note::RefusesTrack { attempt, pick } => {
                let attempt = self.attempt(attempt)?;
                locked(&attempt).refuse_track(pick);
                json(&())
            }
            Note::RememberPlan { attempt } => {
                let attempt = self.attempt(attempt)?;
                let plan = locked(&attempt).plan_identity();
                json(&self.remember(plan))
            }
            Note::Forget { attempt } => {
                locked(&self.kept).attempts.remove(&attempt);
                json(&())
            }
            #[cfg(feature = "debug-probes")]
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

    fn remember(&self, plan: PlanIdentity) -> Remembered {
        let mut kept = locked(&self.kept);
        kept.remembered += 1;
        let (number, is_wanted) = (kept.remembered, plan.is_wanted);
        kept.plans.insert(number, plan);
        Remembered {
            plan: number,
            is_wanted,
        }
    }
}

impl StartQuestion {
    /// What the play asks for, before the server's own features are added.
    fn start(self) -> Result<StartBody, SessionError> {
        #[cfg(feature = "debug-probes")]
        if let Some(body) = self.body {
            return Ok(body);
        }
        let nothing = SessionError::Broken("a start without a file");
        let mut body = start_body(self.arguments.ok_or(nothing)?)?;
        self.delivery.apply(&mut body);
        Ok(body)
    }
}

impl From<InvalidStart> for SessionError {
    fn from(invalid: InvalidStart) -> Self {
        match invalid {
            InvalidStart::Position => SessionError::Position,
            InvalidStart::NoFile => SessionError::Impossible("a start needs a file"),
            InvalidStart::NoProfile => SessionError::Impossible("a start needs a profile"),
            InvalidStart::NoAttempt => SessionError::Impossible("a start needs a name"),
            InvalidStart::Audio | InvalidStart::Subtitle => {
                SessionError::Impossible("there is no such track")
            }
            InvalidStart::Channels => SessionError::Impossible("the output has no channels"),
            InvalidStart::SoftwareDecoder => {
                let foreign =
                    "Software video decoding is restricted to the bundled FFmpeg decoders.";
                SessionError::Impossible(foreign)
            }
        }
    }
}
