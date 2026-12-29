//! The questions whose answers take a while. Each has a stop of its own and is answered once, on this thread, whatever happens.
//! What waits does so on a thread of its own; the session's reports have a queue of theirs (`bale_core::player_session`).

use std::cell::RefCell;
use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex, PoisonError};

use bale_app::player_flow::errors::Trouble;
use bale_app::player_flow::order::{Answer, NewPlanAnswer, Number, Place, PlanSummary, Question};
use bale_app::player_host::{Answer as HostAnswer, Question as HostQuestion};
use bale_core::api::Stop;
use bale_core::player_session::attempt::NewPlan;
use bale_core::player_session::journal;
use bale_core::player_session::keeper::Prepared;
use bale_core::player_session::plan_summary::Figures;
use bale_core::player_session::plays::NewPlanQuestion;
use bale_core::player_session::replan_body::QualityStep;
use bale_core::player_session::reporter_queue::{Job, Reported};
use bale_core::title_calls::{self, TrackChoiceArguments, TrackKind};
use bale_core::track_preferences::{PlayerTrackKind, TrackPreferenceWrite};

use super::super::app_abi::calls;
use super::super::app_abi::window::way;
use super::visit::{Happened, Visit};
use super::{session, start, with};

/// What a question's thread comes to: an answer, or None when it comes another way.
type Found = Result<Option<Answer>, Trouble>;

#[derive(Default)]
pub struct Questions {
    /// Of what runs.
    stops: RefCell<HashMap<Number, Arc<Stop>>>,
    /// Who watches, from the last start on.
    prepared: Arc<Mutex<Option<Arc<Prepared>>>>,
    /// Waits until the window has settled.
    settles: RefCell<Vec<Number>>,
}

impl Questions {
    pub fn prepared(&self) -> Option<Arc<Prepared>> {
        let prepared = self.prepared.lock().unwrap_or_else(PoisonError::into_inner);
        prepared.clone()
    }

    /// Nobody waits for this answer any more.
    pub fn call_off(&self, number: Number) {
        if let Some(stop) = self.stops.borrow().get(&number) {
            stop.stop();
        }
        session::call_off_head_start(number);
    }

    /// The questions that waited for the window.
    pub fn settled(&self) -> Vec<Number> {
        self.settles.take()
    }

    /// It ends with the viewer, too.
    fn begin(&self, number: Number) -> Arc<Stop> {
        let stop = match self.prepared() {
            Some(prepared) => prepared.viewer.begin(),
            None => Arc::default(),
        };
        self.stops.borrow_mut().insert(number, Arc::clone(&stop));
        stop
    }
}

fn place_of(place: Place) -> (String, journal::Place) {
    let is_paused = place.is_paused;
    let position = place.position;
    (
        place.session,
        journal::Place {
            position,
            is_paused,
        },
    )
}

impl Visit {
    pub fn ask(&self, number: Number, question: Question) {
        match question {
            Question::Settled => self.wait_until_settled(number),
            Question::FreeMemory => self.ask_host(number, HostQuestion::FreeMemory),
            Question::PrepareStart(head_start) => self.prepare_start(number, head_start),
            Question::Claims(request) => self.read_claims(number, request),
            #[cfg(feature = "debug-probes")]
            Question::Probe(film) => self.look_into_file(number, film),
            #[cfg(not(feature = "debug-probes"))]
            Question::Probe(_) => self.answer_later(number, Answer::Failed(no_debug_server())),
            Question::Start(question) => self.start(number, question),
            Question::NewPlan {
                play,
                wanted,
                lowered,
            } => self.ask_new_plan(number, play, wanted, lowered),
            Question::Attach(place) => {
                let (session, place) = place_of(place);
                self.report(number, Job::Attach { session, place });
            }
            Question::Post(place) => {
                let (session, place) = place_of(place);
                self.report(number, Job::Post { session, place });
            }
            Question::Watch { session, renews } => {
                self.report(number, Job::Watch { session, renews });
            }
            Question::Abandon(session) => self.report(number, Job::Abandon { session }),
            Question::Stop(place) => {
                let (session, place) = place_of(place);
                self.report(number, Job::Stop { session, place });
            }
            Question::Summary(summary) => self.send_summary(number, summary),
            Question::SaveTrack(write) => self.save_track(number, write),
            Question::ReadAppearance => self.read_appearance(number),
            Question::EnableHdr => self.ask_host(number, HostQuestion::EnableHdr),
            Question::MatchDisplay(wish) => self.ask_host(number, HostQuestion::MatchDisplay(wish)),
            Question::RestoreDisplay => self.ask_host(number, HostQuestion::RestoreDisplay),
        }
    }

    /// The step that asked goes on first.
    pub fn answer_later(&self, number: Number, answer: Answer) {
        self.questions.stops.borrow_mut().remove(&number);
        let answered = bale_app::player_flow::order::Event::Answered(number, answer);
        self.note(Happened::Flow(answered));
    }

    /// Works on it on a thread of its own.
    pub fn away(&self, number: Number, work: impl FnOnce(&Stop) -> Found + Send + 'static) {
        self.away_until(self.questions.begin(number), number, work);
    }

    fn away_until(
        &self,
        stop: Arc<Stop>,
        number: Number,
        work: impl FnOnce(&Stop) -> Found + Send + 'static,
    ) {
        let (visit, ui) = (self.number, self.ui.clone());
        let run = move || {
            let found = catch_unwind(AssertUnwindSafe(|| work(&stop)));
            let broken = Err(Trouble::broken("a question of the player panicked"));
            let answer = match found.unwrap_or(broken) {
                Ok(None) => return,
                Ok(Some(answer)) => answer,
                Err(trouble) => Answer::Failed(trouble),
            };
            ui.post(move || hear(visit, number, answer));
        };
        if calls::on_a_thread(run).is_err() {
            let trouble = Trouble::broken("there is no thread for a question of the player");
            self.answer_later(number, Answer::Failed(trouble));
        }
    }

    fn wait_until_settled(&self, number: Number) {
        if way(|way| way.is_fading()) == Some(true) {
            self.questions.settles.borrow_mut().push(number);
        } else {
            self.answer_later(number, Answer::Done);
        }
    }

    // ---- The program

    fn ask_host(&self, number: Number, question: HostQuestion) {
        self.host.answers(number, question);
    }

    /// What it says to one of these.
    pub fn host_answered(self: &std::rc::Rc<Self>, number: Number, answer: HostAnswer) {
        let answer = match answer {
            HostAnswer::Done => Answer::Done,
            HostAnswer::Is(is_so) => Answer::Is(is_so),
            HostAnswer::Failed(hresult) => Answer::Failed(Trouble::of_hresult(hresult)),
        };
        self.answer(number, answer);
    }

    // ---- The session

    fn prepare_start(&self, number: Number, head_start: Option<Number>) {
        let kept = Arc::clone(&self.questions.prepared);
        let head_start = head_start.and_then(session::head_start);
        self.away(number, move |stop| {
            let prepared = start::prepare(head_start.as_ref())?;
            if !stop.is_stopped() {
                *kept.lock().unwrap_or_else(PoisonError::into_inner) = Some(prepared);
            }
            Ok(Some(Answer::Done))
        });
    }

    fn ask_new_plan(
        &self,
        number: Number,
        play: Number,
        wanted: NewPlan,
        lowered: Option<QualityStep>,
    ) {
        let Some(prepared) = self.questions.prepared() else {
            return self.answer_later(number, Answer::Failed(nobody_watches()));
        };
        let question = NewPlanQuestion {
            attempt: play,
            wanted,
            lowered,
            limits: self.limits(),
        };
        self.away(number, move |stop| {
            let answer = prepared.viewer.plays().new_plan(number, question, stop)?;
            Ok(Some(Answer::NewPlan(Box::new(NewPlanAnswer {
                number,
                decision: answer.decision,
                change: answer.change,
                subtitle_opens_source: answer.subtitle_opens_source,
                keeps_route: answer.keeps_route,
            }))))
        });
    }

    /// The session's own queue keeps the order in which these were asked.
    fn report(&self, number: Number, job: Job) {
        let Some(prepared) = self.questions.prepared() else {
            return self.answer_later(number, Answer::Failed(nobody_watches()));
        };
        let stop = self.questions.begin(number);
        let (visit, ui) = (self.number, self.ui.clone());
        prepared.viewer.report(job, stop, move |reported| {
            let answer = match reported {
                Ok(Reported::Over(end)) => Answer::SessionOver(end),
                Ok(Reported::Done | Reported::Replayed(_)) => Answer::Done,
                Err(error) => Answer::Failed(Trouble::from(error)),
            };
            ui.post(move || hear(visit, number, answer));
        });
    }

    /// For the server's next report. It doesn't matter what becomes of it.
    pub fn note_place(&self, place: Place) {
        if let Some(prepared) = self.questions.prepared() {
            let (session, place) = place_of(place);
            let job = Job::Place { session, place };
            prepared.viewer.report(job, Arc::default(), |_| {});
        }
    }

    fn send_summary(&self, number: Number, summary: PlanSummary) {
        let Some(prepared) = self.questions.prepared() else {
            return self.answer_later(number, Answer::Failed(nobody_watches()));
        };
        let read = summary.figures;
        let figures = Figures {
            played_ms: read.played_ms,
            stall_count: read.stall_count.into(),
            stall_total_ms: read.stall_total_ms,
            stall_longest_ms: read.stall_longest_ms,
            mode: read.mode,
            action: read.action,
            delivered_kbps: read.delivered_kbps,
            bandwidth_estimate_kbps: read.bandwidth_estimate_kbps,
            throughput_kbps: summary.throughput_kbps,
        };
        self.away(number, move |stop| {
            let plays = prepared.viewer.plays();
            let is_taken = plays.summary(summary.plan, &figures, stop)?;
            Ok(Some(Answer::Is(is_taken)))
        });
    }

    // ---- What the server keeps for the viewer

    /// One after another, and beyond the visit: the page behind waits for it.
    fn save_track(&self, number: Number, write: TrackPreferenceWrite) {
        let session = Arc::clone(&self.session);
        let turn = session.memory.titles.begin_track();
        self.away_until(Arc::default(), number, move |stop| {
            turn.wait_for_turn();
            let body = serde_json::to_value(&write.body);
            let body = body.map_err(|_| Trouble::broken("a choice of a track is no JSON"))?;
            let arguments = TrackChoiceArguments {
                owner_id: write.owner_id,
                kind: match write.kind {
                    PlayerTrackKind::Audio => TrackKind::Audio,
                    PlayerTrackKind::Subtitle => TrackKind::Subtitles,
                },
                body: Some(body),
            };
            let written =
                session.with_login(stop, |api| title_calls::choose_track(api, &arguments));
            // Whoever waits for it may go on before anyone hears of it.
            drop(turn);
            written?;
            Ok(Some(Answer::Done))
        });
    }

    fn read_appearance(&self, number: Number) {
        let session = Arc::clone(&self.session);
        self.away_until(Arc::default(), number, move |stop| {
            let settings = &session.memory.settings;
            let viewer = settings.viewer();
            session.with_login(stop, |api| settings.read_subtitles(api, viewer))?;
            Ok(Some(Answer::Done))
        });
    }
}

/// An answer from another thread.
fn hear(visit: u64, number: Number, answer: Answer) {
    with(visit, |visit| {
        visit.questions.stops.borrow_mut().remove(&number);
        visit.answer(number, answer);
    });
}

fn nobody_watches() -> Trouble {
    Trouble::impossible("Nobody watches.")
}

#[cfg(not(feature = "debug-probes"))]
fn no_debug_server() -> Trouble {
    Trouble::impossible("There is no debug server.")
}
