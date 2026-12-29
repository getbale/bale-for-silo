//! The visit's controls (`bale_app::player_face`): what they are told, and what they leave to be done.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use bale_app::page::Call as _;
use bale_app::player_face::calls::{Answer, Call};
use bale_app::player_face::facts::Facts;
use bale_app::player_face::guarded::GuardedFace;
use bale_app::player_face::request::{Picture, Request, Step, Timer};
use bale_app::player_face::{Now, PlayerFace, Playing};
use bale_app::player_flow::order::Event;
use bale_app::player_flow::world::ControlsNews;
use bale_core::api::{ApiError, Stop};
use bale_core::catalog::address::Address;
use bale_core::models::DecodeClaim;
use bale_core::picture_folder;
use bale_core::playback_stats::rows::ShelfArgs;
use bale_core::title_choice::AudioCapabilities;
use ui::log;

use super::super::app_abi::calls;
use super::super::app_abi::timers::Waiting;
use super::drawing::{Drawn, LayerState};
use super::visit::{Happened, Visit};
use super::with;
use crate::console;

/// Something that the controls hear or do.
pub type FaceWork = Box<dyn FnOnce(&mut GuardedFace, Now) -> Vec<Step>>;

pub struct Controls {
    /// Away while something is done with it, and for good once the visit is over.
    face: RefCell<Option<Box<GuardedFace>>>,
    pub layer: Rc<LayerState>,
    /// Ends the visit's own calls to the server.
    stop: Arc<Stop>,
    timer: RefCell<Option<Waiting>>,
    /// How things stood when the controls heard of them last.
    last: Cell<Facts>,
}

impl Controls {
    pub fn new(face: PlayerFace) -> Self {
        Self {
            face: RefCell::new(Some(Box::new(GuardedFace::new(face)))),
            layer: Rc::default(),
            stop: Arc::default(),
            timer: RefCell::default(),
            last: Cell::new(Facts::unknown()),
        }
    }

    /// What they say of themselves. None: they are gone, or they failed.
    pub fn read<T>(&self, read: impl FnOnce(&PlayerFace) -> T) -> Option<T> {
        let face = self.face.borrow();
        face.as_deref().and_then(GuardedFace::awake).map(read)
    }

    /// Changes what they know, without anything that is drawn.
    fn note(&self, work: impl FnOnce(&mut GuardedFace)) {
        if let Some(face) = self.face.borrow_mut().as_deref_mut() {
            work(face);
        }
    }

    pub fn is_seeking(&self) -> bool {
        self.last.get().is_seeking()
    }

    #[cfg(feature = "debug-probes")]
    pub fn has_started(&self) -> bool {
        self.last.get().is_started()
    }

    #[cfg(feature = "debug-probes")]
    pub fn take_debug_title(&self, title: Arc<bale_core::catalog::title::Title>) {
        self.note(|face| face.take_debug_title(title));
    }

    /// The next episode's tracks are chosen for the outputs of now.
    pub fn outputs_changed(&self) {
        let display = console::here().and_then(console::Console::display_match);
        self.note(|face| face.outputs_changed(AudioCapabilities::of_bale(), display));
    }
}

impl Drop for Controls {
    fn drop(&mut self) {
        self.stop.stop();
    }
}

/// What a step list left beside the requests: answers that were at hand.
type Known = Vec<(Call, Answer)>;

impl Visit {
    pub fn work_on_controls(self: &Rc<Self>, work: FaceWork) {
        self.enter_controls(|face, now| ((), work(face, now)));
    }

    /// Something of the controls, outside a step of the flows. None: they are gone.
    pub fn enter_controls<T>(
        self: &Rc<Self>,
        work: impl FnOnce(&mut GuardedFace, Now) -> (T, Vec<Step>),
    ) -> Option<T> {
        let facts = self.flow(|flow, turn| flow.facts(turn));
        let (answer, steps) = self.on_face(facts, work)?;
        let (requests, known) = self.carry_out(steps);
        if !requests.is_empty() {
            self.note(Happened::Flow(Event::Controls(requests)));
        }
        self.note_known(known);
        Some(answer)
    }

    /// The flows' own news of something. What it makes the controls ask for goes back to the flows.
    pub fn tell_controls_in_step(&self, facts: Facts, news: ControlsNews) -> (bool, Vec<Request>) {
        if let ControlsNews::TakePlan(news) = news {
            let tracks = if self.request.debug_file.is_some() {
                (None, None)
            } else {
                let asked = &news.asked;
                (asked.audio_track_index, asked.subtitle_track_index)
            };
            self.statistics.take_plan(&news.plan);
            let mut playing = Playing::new(news.plan, tracks);
            let decoders = news.asked.video_decode.iter();
            playing.decoders = decoders.map(DecodeClaim::from).collect();
            let file = news.file;
            self.controls.note(|face| face.take_plan(file, playing));
            return (false, Vec::new());
        }
        let told = self.on_face(facts, |face, now| hear(face, news, now));
        let Some((answer, steps)) = told else {
            return (false, Vec::new());
        };
        let (requests, known) = self.carry_out(steps);
        self.note_known(known);
        (answer, requests)
    }

    fn on_face<T>(&self, facts: Facts, work: impl FnOnce(&mut GuardedFace, Now) -> T) -> Option<T> {
        let face = self.controls.face.borrow_mut().take();
        let mut face = face?;
        let facts = self.complete(facts);
        self.controls.last.set(facts);
        let mut drawn = Drawn::new(self.host.clone(), Rc::clone(&self.controls.layer));
        let answer = work(&mut face, (facts, &mut drawn));
        *self.controls.face.borrow_mut() = Some(face);
        Some(answer)
    }

    /// Adds what the flows don't know.
    fn complete(&self, mut facts: Facts) -> Facts {
        let page = self.facts();
        facts.day_seconds = page.day_seconds;
        for (is_so, flag) in [
            (page.animates, Facts::ANIMATIONS),
            (page.is_host_focused, Facts::HOST_FOCUSED),
            (self.outside.shows_notice(), Facts::NOTICE_SHOWS),
        ] {
            facts.flags |= if is_so { flag } else { 0 };
        }
        facts
    }

    /// The figures for the shelf, in the middle of a step. What that makes them ask for comes after it.
    pub fn give_figures(&self, figures: &ShelfArgs) {
        let given = self.on_face(self.controls.last.get(), |face, now| {
            face.tell(now, |face, now| face.figures(Some(figures), now))
        });
        let Some(steps) = given else {
            return;
        };
        let (requests, known) = self.carry_out(steps);
        if !requests.is_empty() {
            self.note(Happened::Flow(Event::Controls(requests)));
        }
        self.note_known(known);
    }

    /// The viewer has left: what is drawn goes, and so do the calls to the server, but for the viewer's settings.
    pub fn close_controls(&self) {
        let mut facts = self.controls.last.get();
        facts.flags &= !Facts::ACTIVE;
        if let Some(steps) = self.on_face(facts, GuardedFace::shut_down) {
            let (requests, _) = self.carry_out(steps);
            for request in requests {
                self.do_for_controls(request);
            }
        }
        self.controls.face.take();
        self.controls.stop.stop();
        self.controls.timer.take();
    }

    // ---- What they leave to be done

    /// The requests are the flows'. An answer that is at hand already comes after all of them, before anything is on screen.
    fn carry_out(&self, steps: Vec<Step>) -> (Vec<Request>, Known) {
        let (mut requests, mut known) = (Vec::new(), Vec::new());
        for step in steps {
            match step {
                Step::Ask(request) => requests.push(request),
                Step::Call(call) => match self.at_hand(&call) {
                    Some(answer) => known.push((call, answer)),
                    None => self.make(call),
                },
                Step::Picture(picture, address) => self.get_picture(picture, &address),
                Step::Wait(timer, after) => self.wait_for(timer, after),
            }
        }
        (requests, known)
    }

    fn note_known(&self, known: Known) {
        for (call, answer) in known {
            self.note(Happened::Controls(answered(call, Ok(answer))));
        }
    }

    // ---- The server

    fn at_hand(&self, call: &Call) -> Option<Answer> {
        if !call.may_be_at_hand() {
            return None;
        }
        let session = &self.session;
        session.at_hand(|api| call.at_hand(api, &session.memory))
    }

    fn make(&self, call: Call) {
        let stop = if call.outlives_the_visit() {
            Arc::<Stop>::default()
        } else {
            Arc::clone(&self.controls.stop)
        };
        let (session, ui, visit) = (Arc::clone(&self.session), self.ui.clone(), self.number);
        calls::ask(session, ui, stop, call, move |call, answer| {
            with(visit, |visit| {
                if let Err(error) = &answer {
                    let (name, kind) = (call.name(), calls::kind_of(error));
                    visit.host.write(&format!("player: {name} {kind}"));
                }
                visit.tell_controls(answered(call, answer));
            });
        });
    }

    fn get_picture(&self, picture: Picture, address: &Address) {
        let (visit, ui) = (self.number, self.ui.clone());
        let give = move |path: Option<PathBuf>| {
            let come: FaceWork = Box::new(move |face, now| {
                face.tell(now, |face, now| face.picture(picture, path, now))
            });
            with(visit, |visit| visit.tell_controls(come));
        };
        picture_folder::file(
            address,
            Box::new(move |path, is_at_hand| {
                if is_at_hand {
                    give(path);
                } else {
                    ui.post(move || give(path));
                }
            }),
        );
    }

    // ---- Time

    /// One at a time: a new wait takes the place of the one before.
    fn wait_for(&self, timer: Timer, after: Duration) {
        let visit = self.number;
        let over = move || {
            let waited: FaceWork =
                Box::new(move |face, now| face.tell(now, |face, now| face.waited(timer, now)));
            with(visit, |visit| visit.tell_controls(waited));
        };
        let started = Waiting::new(over).and_then(|mut waiting| {
            waiting.start(0, after)?;
            *self.controls.timer.borrow_mut() = Some(waiting);
            Ok(())
        });
        if let Err(error) = started {
            log::write(&format!("no timer: {error}"));
        }
    }
}

fn answered(call: Call, answer: Result<Answer, ApiError>) -> FaceWork {
    Box::new(move |face, now| face.tell(now, |face, now| face.answered(call, answer, now)))
}

/// Whether they say yes, where the news is a question. Of Back and the film's end: they are there, and ask to leave
/// themselves if they have nothing else.
fn hear(face: &mut GuardedFace, news: ControlsNews, now: Now) -> (bool, Vec<Step>) {
    let steps = match news {
        ControlsNews::Tick => return face.enter(now, false, PlayerFace::tick),
        ControlsNews::SystemToggle => {
            return (face.accepts_system_toggle(now.0.now_ms), Vec::new());
        }
        ControlsNews::FilmEnds => return (true, face.film_ends(now)),
        ControlsNews::Back => return (true, face.back(now)),
        ControlsNews::FilmBegan => face.film_began(now),
        ControlsNews::RecordReturn => face.record_return(now),
        ControlsNews::BeginAttempt(number) => face.begin_attempt(number, now),
        ControlsNews::ShowTracks(captions) => face.tracks(captions, now),
        ControlsNews::WaitChanged => face.tell(now, PlayerFace::wait_changed),
        ControlsNews::HideSkipFeedback => face.tell(now, PlayerFace::hide_skip_feedback),
        ControlsNews::PickEnded => face.tell(now, PlayerFace::pick_ended),
        ControlsNews::SystemSkip { forward } => {
            face.tell(now, |face, now| face.system_skip(forward, now))
        }
        ControlsNews::QualityPill { pill, has_come } => face.tell(now, |face, now| {
            if has_come {
                face.quality_pill_came(pill, now)
            } else {
                face.quality_pill(pill, now)
            }
        }),
        ControlsNews::QualityNotice(notice) => {
            face.tell(now, |face, now| face.quality_changed(notice, now))
        }
        // Heard before anything is drawn (`tell_controls_in_step`).
        ControlsNews::TakePlan(_) => Vec::new(),
    };
    (false, steps)
}
