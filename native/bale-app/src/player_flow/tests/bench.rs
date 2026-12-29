//! One pretended visit: it hands the state events, lets the time pass, and answers what was asked for. A kind of answer can be
//! held back, so that anything else can happen first. When it goes, it ends the visit and looks that nothing is left behind.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;

use bale_core::catalog::title::Title;
use bale_core::film_opening::StreamKind;
use bale_core::film_order::Failure;
use bale_core::playback_plan::PlaybackDecision;
use bale_core::player_session::attempt::NewPlan;
use bale_core::player_session::ended::ServerEnd;

use super::plans::{self, Delivery, Offer, SERVER, keyframe};
use super::pretended::{Due, Pretended, Session, is_watch_question};
use crate::player_face::facts::Media;
use crate::player_face::request::Request;
use crate::player_flow::debug_file::ProbedFile;
use crate::player_flow::errors::Trouble;
use crate::player_flow::films::{AudioPick, FilmNews};
use crate::player_flow::order::{
    Answer, Event, FilmOrder, Leave, NewPlanAnswer, Number, Question, Started,
};
use crate::player_flow::request::PlayRequest;
use crate::player_flow::{PlayerFlow, Turn};

const TICK: i64 = 100;
/// Longer than anything waits.
const LONG: i64 = 60_000;

/// What comes instead of the usual answer, once.
pub enum Says {
    Answer(Answer),
    /// The server's decision, for a start or a new plan.
    Decides(Box<PlaybackDecision>),
    /// A plan as usual that changes this about the stream.
    Changes(&'static str),
    /// A plan as usual, but by another route.
    OtherRoute,
    /// A plan as usual, but in a new session.
    OtherSession,
    News(FilmNews),
}

pub struct Bench {
    pub flow: PlayerFlow,
    pub world: Pretended,
    pub ms: i64,
    pub is_offline: bool,
    pub offer: Offer,
    /// As its owner has it: what panics doesn't end the test.
    pub is_guarded: bool,
    held: HashSet<&'static str>,
    says: HashMap<&'static str, VecDeque<Says>>,
    starts: u32,
    others: u32,
    ticked_at: i64,
    next_number: Number,
}

impl Default for Bench {
    fn default() -> Self {
        Self::of(plans::title(None), plans::request())
    }
}

impl Bench {
    pub fn of(title: Arc<Title>, request: PlayRequest) -> Self {
        Self {
            flow: PlayerFlow::new(title, Some(SERVER.to_owned()), request, 0),
            world: Pretended::default(),
            ms: 1_000_000,
            is_offline: false,
            offer: Offer::default(),
            is_guarded: false,
            // Nobody hears of a session until something happens to it.
            held: HashSet::from(["watch"]),
            says: HashMap::new(),
            starts: 0,
            others: 0,
            ticked_at: 1_000_000,
            next_number: 1 << 32,
        }
    }

    pub fn delivering(delivery: Delivery) -> Self {
        let mut bench = Self::default();
        bench.offer.delivery = delivery;
        bench
    }

    /// The film has played for ten seconds from here on.
    pub fn playing(delivery: Delivery) -> Self {
        Self::delivering(delivery).played()
    }

    pub fn played(mut self) -> Self {
        let bench = &mut self;
        bench.play_on();
        self
    }

    pub fn play_on(&mut self) {
        self.send(Event::Loaded);
        self.pass(10_000);
        assert_eq!(self.film().now.media, Media::Playing);
        self.forget();
    }

    pub fn send(&mut self, event: Event) {
        self.tell(event);
        self.run();
    }

    /// The event alone: nothing that it asks for is answered yet.
    pub fn tell(&mut self, event: Event) {
        let mut turn = Turn {
            ms: self.ms,
            is_offline: self.is_offline,
            world: &mut self.world,
        };
        if self.is_guarded {
            self.flow.handle_safely(&mut turn, event);
            assert_eq!(self.flow.panics, self.world.panicked, "a panic of its own");
        } else {
            self.flow.handle(&mut turn, event);
        }
    }

    /// The controls ask for this.
    pub fn ask(&mut self, request: Request) {
        self.send(Event::Controls(vec![request]));
    }

    pub fn hear(&mut self, news: FilmNews) {
        let film = self.last_film();
        self.send(Event::Film(film, news));
    }

    pub fn debug(&mut self, command: crate::player_flow::debug::Command) -> Number {
        self.next_number += 1;
        self.send(Event::Debug(self.next_number, command));
        self.next_number
    }

    pub fn hold(&mut self, kind: &'static str) -> &mut Self {
        self.held.insert(kind);
        self
    }

    pub fn let_go(&mut self, kind: &'static str) {
        self.held.remove(kind);
        self.run();
    }

    pub fn says(&mut self, kind: &'static str, says: Says) {
        self.says.entry(kind).or_default().push_back(says);
    }

    pub fn fails(&mut self, kind: &'static str, trouble: Trouble) {
        self.says(kind, Says::Answer(Answer::Failed(trouble)));
    }

    /// A film that doesn't open.
    pub fn refuses(&mut self, kind: &'static str, failure: Failure, was_engine: bool) {
        let news = FilmNews::NotOpened {
            failure,
            was_engine,
        };
        self.says(kind, Says::News(news));
    }

    /// Answers everything that isn't held back, one after the other.
    pub fn run(&mut self) {
        let is_free = |bench: &Self, due: &Due| !bench.held.contains(kind_of(due));
        while let Some(at) = self.world.due.iter().position(|due| is_free(self, due)) {
            let due = self.world.due.remove(at);
            self.answer(due);
        }
    }

    pub fn is_due(&self, kind: &str) -> bool {
        self.world.due.iter().any(|due| kind_of(due) == kind)
    }

    /// The time goes by, with its ticks and everything that waits for it.
    pub fn pass(&mut self, ms: i64) {
        let end = self.ms + ms;
        self.run();
        while self.ms < end {
            let tick = self.ticked_at + TICK;
            let wake = self.flow.next_wake().map(|at| at.max(self.ms));
            let next = tick.min(end).min(wake.unwrap_or(end));
            self.move_films(next - self.ms);
            self.ms = next;
            if wake == Some(next) {
                self.send(Event::Woke);
            }
            if next == tick {
                self.ticked_at = tick;
                self.send(Event::Tick);
            }
        }
    }

    fn move_films(&mut self, ms: i64) {
        for film in self.world.films.values_mut() {
            if film.now.media == Media::Playing {
                let at = (film.now.position * 1_000.0).round() + ms as f64;
                film.now.position = at / 1_000.0;
            }
        }
    }

    pub fn answer(&mut self, due: Due) {
        match due {
            Due::Question(number, question) => {
                let kind = kind_of_question(&question);
                let says = self.says.get_mut(kind).and_then(VecDeque::pop_front);
                let attaches = match &*question {
                    Question::Attach(place) => Some(place.session.clone()),
                    _ => None,
                };
                let answer = self.answer_to(number, *question, says);
                if let (Some(session), Answer::Failed(_)) = (attaches, &answer) {
                    self.world.never_attached(&session);
                }
                if let Answer::Started(_) | Answer::NewPlan(_) = &answer {
                    self.note_session(&answer);
                }
                self.tell(Event::Answered(number, answer));
            }
            Due::WatchEnds(number) => {
                let trouble = Trouble::stopped();
                self.tell(Event::Answered(number, Answer::Failed(trouble)));
            }
            Due::Film(film, order) => self.answer_film(film, &order),
        }
    }

    /// The server has made this session, whoever hears of it.
    fn note_session(&mut self, answer: &Answer) {
        let decision = match answer {
            Answer::Started(started) => &started.decision,
            Answer::NewPlan(plan) => &plan.decision,
            _ => return,
        };
        let session = decision.session_id.clone();
        if decision.outcome.as_deref() == Some("playable")
            && let Some(session) = session.filter(|session| !session.trim().is_empty())
        {
            let is_ignored = matches!(answer, Answer::NewPlan(_));
            let new = Session {
                is_ignored,
                ..Session::default()
            };
            self.world.sessions.entry(session).or_insert(new);
        }
    }

    fn answer_to(&mut self, number: Number, question: Question, says: Option<Says>) -> Answer {
        let says = match says {
            Some(Says::Answer(answer)) => return answer,
            says => says,
        };
        match question {
            Question::Settled
            | Question::PrepareStart(_)
            | Question::Attach(_)
            | Question::Post(_)
            | Question::Abandon(_)
            | Question::Stop(_)
            | Question::SaveTrack(_)
            | Question::ReadAppearance
            | Question::RestoreDisplay => Answer::Done,
            Question::Probe(_) => Answer::Probed(Ok(Box::new(ProbedFile {
                title: plans::title(None),
                plan: Offer::default().plan_at(0.0, 0).playback_plan.unwrap(),
                words: "codec=h264".to_owned(),
            }))),
            Question::FreeMemory
            | Question::Summary(_)
            | Question::EnableHdr
            | Question::MatchDisplay(_) => Answer::Is(true),
            Question::Claims(_) => Answer::Claims {
                file: "42".to_owned(),
                without_server: Some(Box::new(plans::asked())),
            },
            Question::Watch { .. } => Answer::SessionOver(None),
            Question::Start(start) => {
                self.starts += 1;
                self.offer.session = format!("session-{}", self.starts);
                let decision = match says {
                    Some(Says::Decides(decision)) => *decision,
                    _ => self.offer.plan_at(start.place.unwrap_or(0.0), 0),
                };
                Answer::Started(Box::new(Started {
                    decision,
                    play: Some((1, self.world.asked.clone())),
                    estimate_kbps: None,
                    times: "capabilities=0ms (early=no) start=0ms".to_owned(),
                }))
            }
            Question::NewPlan { wanted, .. } => {
                Answer::NewPlan(Box::new(self.new_plan(number, &wanted, says)))
            }
        }
    }

    fn new_plan(&mut self, number: Number, wanted: &NewPlan, says: Option<Says>) -> NewPlanAnswer {
        // The server answers for the session that it knows to play.
        if let Some(session) = self.world.attached_session() {
            self.offer.session = session;
        }
        let (place, audio) = match wanted {
            NewPlan::Seek { position }
            | NewPlan::Quality { position, .. }
            | NewPlan::Failure { position, .. }
            | NewPlan::HdrOutput { position } => (*position, None),
            NewPlan::Tracks {
                position, audio, ..
            } => (*position, *audio),
            NewPlan::AudioReport { position, audio } => (*position, Some(*audio)),
            _ => (None, None),
        };
        let audio = audio.or(self.world.asked.audio_track_index).unwrap_or(0);
        let mut answer = NewPlanAnswer {
            number,
            decision: self.offer.plan_at(place.unwrap_or(0.0), audio),
            change: None,
            subtitle_opens_source: false,
            keeps_route: true,
        };
        match says {
            Some(Says::Decides(decision)) => answer.decision = *decision,
            Some(Says::Changes(change)) => answer.change = Some(change),
            Some(Says::OtherRoute) => answer.keeps_route = false,
            Some(Says::OtherSession) => {
                self.others += 1;
                let other = match self.others {
                    1 => "session-other".to_owned(),
                    more => format!("session-other-{more}"),
                };
                answer.decision.session_id = Some(other);
            }
            _ => {}
        }
        answer
    }

    fn answer_film(&mut self, number: u64, order: &FilmOrder) {
        if let FilmOrder::Close = order {
            return self.tell(Event::FilmClosed(number));
        }
        let says = self.says.get_mut(kind_of_film(order));
        let says = says.and_then(VecDeque::pop_front);
        let Some(film) = self.world.films.get_mut(&number) else {
            return;
        };
        let opens = matches!(order, FilmOrder::Read(_) | FilmOrder::Open(_));
        let news = match (order, says) {
            _ if opens && film.is_interrupted => FilmNews::NotOpened {
                failure: Failure::Cancelled,
                was_engine: false,
            },
            (_, Some(Says::News(news))) => news,
            (FilmOrder::Read(start), _) => FilmNews::ReaderOpened {
                starts_at: match self.offer.delivery {
                    Delivery::Hls => keyframe(start.place),
                    _ => start.place,
                },
            },
            (FilmOrder::Open(_), _) => {
                let place = film.place;
                film.now.media = Media::Paused;
                film.now.position = match film.stream {
                    Some(StreamKind::Hls) => place - keyframe(place),
                    _ => place,
                };
                film.now.duration = plans::LENGTH;
                FilmNews::Opened {
                    subtitles: Vec::new(),
                }
            }
            (FilmOrder::Seek(place), _) => {
                film.now.position = *place;
                FilmNews::SeekLanded
            }
            _ => FilmNews::Audio(AudioPick::Plays { is_fed: false }),
        };
        self.tell(Event::Film(number, news));
    }

    /// The server says that the session is over: ended by it, or lost if there is no reason.
    pub fn end_session(&mut self, end: Option<ServerEnd>) {
        let is_watch = |due: &Due| matches!(due, Due::Question(_, q) if is_watch_question(q));
        let at = self.world.due.iter().position(is_watch);
        let Due::Question(number, _) = self.world.due.remove(at.expect("a watch")) else {
            return;
        };
        self.send(Event::Answered(number, Answer::SessionOver(end)));
    }

    /// Interrupts what `go` begins at each of these steps, in each way that a visit ends. Then nothing says an error, asks for
    /// a plan or opens a film, and the visit ends (see [`Drop`]).
    pub fn leave_at_every_step(steps: &[&'static str], make: fn() -> Self, go: fn(&mut Self)) {
        let ways: [fn(&mut Self); 4] = [
            |bench| bench.send(Event::Back),
            |bench| bench.send(Event::Suspend(Leave::Suspended)),
            |bench| bench.send(Event::LeaveScreen),
            |bench| {
                if bench.is_due("watch") {
                    bench.end_session(Some(ServerEnd::Administrator));
                } else {
                    bench.send(Event::Back);
                }
            },
        ];
        for step in steps {
            for way in ways {
                let mut bench = make();
                bench.hold(step);
                go(&mut bench);
                assert!(bench.is_due(step), "{step}: {:#?}", bench.world.trace);
                bench.forget();
                way(&mut bench);
                bench.pass(7_000);
                for words in ["error", "ask plan", "ask start", "player: opened"] {
                    bench.assert_never(words);
                }
                bench.let_go(step);
                bench.pass(7_000);
                for words in ["error", "ask plan", "ask start", "player: opened"] {
                    bench.assert_never(words);
                }
                assert!(bench.has_ended(), "{step}: {:#?}", bench.world.trace);
            }
        }
    }

    pub fn last_film(&self) -> u64 {
        *self.world.films.keys().last().expect("a film")
    }

    pub fn film(&mut self) -> &mut super::pretended::Film {
        let film = self.last_film();
        self.world.films.get_mut(&film).expect("a film")
    }

    pub fn session(&self) -> Session {
        self.world.sessions["session-1"]
    }

    pub fn forget(&mut self) {
        self.world.trace.clear();
    }

    /// The log since the last [`Self::forget`].
    pub fn log(&self) -> Vec<&str> {
        let lines = self.world.trace.iter().map(String::as_str);
        lines.filter(|line| line.starts_with("player: ")).collect()
    }

    /// What was asked of anybody since then.
    pub fn asked(&self) -> Vec<&str> {
        let lines = self.world.trace.iter().map(String::as_str);
        lines.filter_map(|line| line.strip_prefix("ask ")).collect()
    }

    /// The steps of the films, and what was asked, without what goes on beside.
    pub fn steps(&self) -> Vec<&str> {
        let lines = self.world.trace.iter().map(String::as_str);
        lines
            .filter(|line| line.starts_with("film ") || line.starts_with("ask "))
            .collect()
    }

    pub fn did(&self, words: &str) -> bool {
        self.world.trace.iter().any(|line| line.starts_with(words))
    }

    /// These came, in this order.
    #[track_caller]
    pub fn assert_order(&self, wanted: &[&str]) {
        let mut trace = self.world.trace.iter();
        for words in wanted {
            assert!(
                trace.any(|line| line.starts_with(words)),
                "no {words:?} (after the ones before it) in {:#?}",
                self.world.trace
            );
        }
    }

    #[track_caller]
    pub fn assert_never(&self, words: &str) {
        assert!(!self.did(words), "{words:?} in {:#?}", self.world.trace);
    }

    pub fn has_ended(&self) -> bool {
        self.flow.is_over()
    }

    fn finish(&mut self) {
        self.held.clear();
        self.held.insert("watch");
        self.says.clear();
        self.is_offline = false;
        self.world.controls_take = false;
        self.world.controls_ask.clear();
        self.world.shows_wait = false;
        self.run();
        if !self.flow.is_over() {
            self.send(Event::Back);
        }
        self.pass(LONG);
        if !self.flow.is_over() {
            panic!("still waits: {:#?}", self.world.trace);
        }
        self.world.check_end();
        assert_eq!(self.flow.next_wake(), None, "still waits for the clock");
    }
}

impl Drop for Bench {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            self.finish();
        }
    }
}

pub fn kind_of(due: &Due) -> &'static str {
    match due {
        Due::Question(_, question) => kind_of_question(question),
        Due::Film(_, order) => kind_of_film(order),
        Due::WatchEnds(_) => "watch ends",
    }
}

fn kind_of_film(order: &FilmOrder) -> &'static str {
    match order {
        FilmOrder::Read(_) => "read",
        FilmOrder::Open(_) => "open",
        FilmOrder::Seek(_) => "film seek",
        FilmOrder::ChooseAudio(_) => "film audio",
        FilmOrder::Interrupt | FilmOrder::Close => "close",
    }
}

fn kind_of_question(question: &Question) -> &'static str {
    match question {
        Question::Settled => "settled",
        Question::FreeMemory => "memory",
        Question::PrepareStart(_) => "prepare",
        Question::Claims(_) => "claims",
        Question::Probe(_) => "probe",
        Question::Start(_) => "start",
        Question::NewPlan { .. } => "plan",
        Question::Attach(_) => "attach",
        Question::Post(_) => "post",
        Question::Watch { .. } => "watch",
        Question::Abandon(_) => "abandon",
        Question::Stop(_) => "stop",
        Question::Summary(_) => "summary",
        Question::SaveTrack(_) => "save",
        Question::ReadAppearance => "look",
        Question::EnableHdr => "hdr",
        Question::MatchDisplay(_) => "match",
        Question::RestoreDisplay => "restore",
    }
}
