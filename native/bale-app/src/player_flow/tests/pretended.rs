//! The pretended film, play, controls, subtitles and console. Each order is written down in a few words ([`Pretended::trace`]),
//! and what must never happen is checked as it comes.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::sync::Arc;

use bale_core::buffering::Mode;
use bale_core::catalog::title::Title;
use bale_core::film_opening::StreamKind;
use bale_core::playback_closed_captions::ClosedCaptionsState;
use bale_core::player_session::attempt::{Asked, NewPlan};
use bale_core::player_subtitles::Moment;
use bale_core::player_subtitles::captions::Pick;
use bale_core::route::RouteDecision;
use bale_core::track_preferences::PlayerTrackKind;

use super::plans;
use super::words::words_of;
use crate::player_face::facts::{Facts, Media};
use crate::player_face::request::Request;
use crate::player_flow::debug::{Hang, Switches};
use crate::player_flow::films::{FilmNow, Reads};
use crate::player_flow::order::{FilmOrder, Number, Question};
use crate::player_flow::world::Opens;

/// What was asked for and isn't done yet.
#[derive(Debug)]
pub enum Due {
    Question(Number, Box<Question>),
    Film(u64, FilmOrder),
    /// Nobody waits for the watch over a session any more.
    WatchEnds(Number),
}

#[derive(Debug, Default)]
pub struct Film {
    pub now: FilmNow,
    pub reads: Reads,
    pub place: f64,
    pub stream: Option<StreamKind>,
    pub is_open: bool,
    pub is_interrupted: bool,
    pub is_closing: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Session {
    pub is_attached: bool,
    /// The server gave it in place of the one that plays, and nobody took it.
    pub is_ignored: bool,
    pub stops: u32,
    pub is_abandoned: bool,
}

pub struct PickedTrack {
    pub number: Number,
    pub kind: PlayerTrackKind,
    pub index: i32,
}

pub struct Pretended {
    /// Every order in words, but for the ticks and the clock.
    pub trace: Vec<String>,
    pub due: Vec<Due>,
    /// Orders that nobody waits for any more.
    pub called_off: HashSet<Number>,
    /// The head starts for a next episode, and whether its player has got them.
    pub next_starts: BTreeMap<Number, bool>,
    pub films: BTreeMap<u64, Film>,
    pub sessions: BTreeMap<String, Session>,
    /// How each film opens.
    pub opens: Opens,
    /// How the film's own seeks, plays and pauses end: at once, or never.
    pub obeys: bool,
    pub asked: Asked,
    pub questions: HashMap<Number, NewPlan>,
    pub switches_audio: bool,
    pub refuses_plans: bool,
    pub wants_summaries: bool,
    pub picks: Vec<PickedTrack>,
    /// What the controls ask for when they hear this.
    pub controls_ask: HashMap<&'static str, VecDeque<Vec<Request>>>,
    /// They have something to close, go on from the film's end, or have heard a button's press as a key.
    pub controls_take: bool,
    pub shows_wait: bool,
    pub shows_figures: bool,
    pub facts: Option<Facts>,
    pub moment: Option<Moment>,
    /// The subtitle of the film can't be drawn.
    pub subtitle_fails: bool,
    pub finds_captions: bool,
    pub pick: Pick,
    pub captions: ClosedCaptionsState,
    pub mode: Mode,
    pub network_changes: u32,
    pub switches: Switches,
    pub hang: Option<Hang>,
    pub seek_hangs: bool,
    pub debug_title: Option<Arc<Title>>,
    /// What panics when the trace is this long: the first, then the next.
    pub panics_at: VecDeque<usize>,
    pub panicked: u32,
    pub leases: Leases,
    /// The visit has ended: nothing new may begin.
    pub has_ended: bool,
}

#[derive(Debug, Default, PartialEq)]
pub struct Leases {
    pub is_display_active: bool,
    pub has_resources: bool,
    pub media_plays: bool,
    pub clock_runs: bool,
    pub is_hdmi_switched: bool,
}

impl Default for Pretended {
    fn default() -> Self {
        Self {
            trace: Vec::new(),
            due: Vec::new(),
            called_off: HashSet::new(),
            next_starts: BTreeMap::new(),
            films: BTreeMap::new(),
            sessions: BTreeMap::new(),
            opens: Opens {
                route: RouteDecision {
                    use_ffmpeg: true,
                    ..RouteDecision::default()
                },
                route_words: "ffmpeg-hardware",
                has_source: true,
                ..Opens::default()
            },
            obeys: true,
            asked: plans::asked(),
            questions: HashMap::new(),
            switches_audio: false,
            refuses_plans: false,
            wants_summaries: true,
            picks: Vec::new(),
            controls_ask: HashMap::new(),
            controls_take: false,
            shows_wait: false,
            shows_figures: false,
            facts: None,
            moment: None,
            subtitle_fails: false,
            finds_captions: false,
            pick: Pick::AskServer,
            captions: ClosedCaptionsState::new(),
            mode: Mode::Ask,
            network_changes: 0,
            switches: Switches::default(),
            hang: None,
            seek_hangs: false,
            debug_title: None,
            panics_at: VecDeque::new(),
            panicked: 0,
            leases: Leases::default(),
            has_ended: false,
        }
    }
}

impl Pretended {
    pub fn note(&mut self, words: impl Into<String>) {
        self.trace.push(words.into());
    }

    /// After what was asked for is done, so that the player must know of it.
    pub fn may_panic(&mut self) {
        if (self.panics_at.front()).is_some_and(|at| self.trace.len() >= *at) {
            self.panics_at.pop_front();
            self.panicked += 1;
            // Without a word on the test's output.
            std::panic::resume_unwind(Box::new("pretended"));
        }
    }

    /// Nothing is left behind when a visit is over.
    pub fn check_end(&self) {
        assert!(self.has_ended, "the visit never ended");
        assert_eq!(self.leases, Leases::default(), "not given back");
        for (number, film) in &self.films {
            assert!(film.is_closing, "film {number} was never closed");
        }
        for (number, is_taken) in &self.next_starts {
            let is_called_off = self.called_off.contains(number);
            assert!(
                *is_taken != is_called_off,
                "head start {number}: {is_taken}"
            );
        }
        for (name, session) in &self.sessions {
            let ends = session.stops + u32::from(session.is_abandoned || session.is_ignored);
            assert_eq!(ends, 1, "{name}: {session:?} {:#?}", self.trace);
        }
    }

    pub fn attached_session(&self) -> Option<String> {
        let mut sessions = self.sessions.iter();
        let attached = sessions.find(|(_, session)| session.is_attached);
        attached.map(|(name, _)| name.clone())
    }

    /// The server heard of it, but the player never got as far as to stop it.
    pub fn never_attached(&mut self, session: &str) {
        let session = self.sessions.get_mut(session).expect("a session");
        // One that came too late is stopped without a look at this.
        if session.stops == 0 {
            (session.is_attached, session.is_abandoned) = (false, true);
        }
    }

    pub fn order_film(&mut self, number: u64, order: FilmOrder) {
        let words = match &order {
            FilmOrder::Read(start) => format!("film {number} read {}", start.place),
            FilmOrder::Open(parts) if parts.begins_at == 0.0 => format!("film {number} open"),
            FilmOrder::Open(parts) => format!("film {number} open from {}", parts.begins_at),
            FilmOrder::Seek(place) => format!("film {number} seek {place}"),
            FilmOrder::ChooseAudio(audio) => format!("film {number} audio {audio}"),
            FilmOrder::Interrupt => format!("film {number} interrupt"),
            FilmOrder::Close => format!("film {number} close"),
        };
        self.note(words);
        if let FilmOrder::Open(_) = order {
            let others = self.films.iter().filter(|(other, _)| **other != number);
            let open = others.filter(|(_, film)| film.is_open && !film.is_closing);
            assert_eq!(open.count(), 0, "two films are open");
        }
        let film = self.films.get_mut(&number).expect("a film of ours");
        assert!(!film.is_closing, "film {number} is closed: {order:?}");
        assert!(!self.has_ended, "after the end: {order:?}");
        match &order {
            FilmOrder::Read(start) => film.place = start.place,
            FilmOrder::Open(_) => film.is_open = true,
            FilmOrder::Interrupt => {
                film.is_interrupted = true;
                return;
            }
            FilmOrder::Close => {
                film.is_closing = true;
                film.now.media = Media::None;
            }
            FilmOrder::Seek(_) | FilmOrder::ChooseAudio(_) => {}
        }
        self.due.push(Due::Film(number, order));
    }

    pub fn ask(&mut self, number: Number, question: Box<Question>) {
        self.note(format!("ask {}", words_of(&question)));
        match &*question {
            Question::Attach(place) => {
                let session = self.sessions.entry(place.session.clone()).or_default();
                assert!(!session.is_attached && session.stops == 0, "attached twice");
                session.is_attached = true;
                session.is_ignored = false;
                let attached = self.sessions.values().filter(|s| s.is_attached);
                assert_eq!(
                    attached.count(),
                    1,
                    "two sessions at once: {:#?}",
                    self.trace
                );
            }
            Question::Stop(place) => {
                let session = self.sessions.get_mut(&place.session).expect("a session");
                let is_known = session.is_attached || self.panicked > 0;
                assert!(is_known, "stopped before it was attached");
                session.is_attached = false;
                session.stops += 1;
            }
            Question::Abandon(name) => {
                let session = self.sessions.get_mut(name).expect("a session");
                (session.is_attached, session.is_abandoned) = (false, true);
            }
            Question::NewPlan { wanted, .. } => {
                self.questions.insert(number, wanted.clone());
                assert!(!self.has_ended, "a plan after the end");
            }
            Question::EnableHdr | Question::MatchDisplay(_) => {
                assert!(!self.has_ended, "HDMI after the end");
                self.leases.is_hdmi_switched = true;
            }
            Question::RestoreDisplay => self.leases.is_hdmi_switched = false,
            Question::Start(_) | Question::PrepareStart(_) | Question::Claims(_) => {
                assert!(!self.has_ended, "a start after the end");
            }
            _ => {}
        }
        self.due.push(Due::Question(number, question));
    }

    pub fn call_off(&mut self, number: Number) {
        self.note("call off");
        let is_watch =
            |due: &Due| matches!(due, Due::Question(n, q) if *n == number && is_watch_question(q));
        if let Some(at) = self.due.iter().position(is_watch) {
            self.due[at] = Due::WatchEnds(number);
        }
        self.called_off.insert(number);
    }

    pub fn lease(&mut self, words: &str, set: impl FnOnce(&mut Leases) -> &mut bool, value: bool) {
        let lease = set(&mut self.leases);
        assert_ne!(*lease, value, "twice: {words}");
        assert!(!(self.has_ended && value), "after the end: {words}");
        *lease = value;
        self.note(words);
    }

    pub fn end(&mut self, words: String) {
        self.has_ended = true;
        self.note(words);
    }
}

pub fn is_watch_question(question: &Question) -> bool {
    matches!(question, Question::Watch { .. })
}
