//! The face with a net under it. When something in it panics, the viewer loses what is over the film and nothing else: the
//! film plays on without controls, the next key tries again, and Back always leaves.

use std::panic::{AssertUnwindSafe, catch_unwind};

use bale_core::formatting::DisplayMatch;
use bale_core::playback_closed_captions::ClosedCaptionsState;
use bale_core::title_choice::AudioCapabilities;

use super::request::{Request, Step};
use super::{Now, PlayerFace, Playing, Press};

pub struct GuardedFace {
    face: PlayerFace,
    /// It has panicked, and does nothing until the next key: the same panic would come back with every tick.
    is_asleep: bool,
}

impl GuardedFace {
    pub fn new(face: PlayerFace) -> Self {
        Self {
            face,
            is_asleep: false,
        }
    }

    /// The face for questions that change nothing. None: it doesn't know anything now.
    pub fn awake(&self) -> Option<&PlayerFace> {
        (!self.is_asleep).then_some(&self.face)
    }

    /// One call into the face. `otherwise` is the answer of a face that is asleep or panics.
    pub fn enter<T>(
        &mut self,
        now: Now,
        otherwise: T,
        work: impl FnOnce(&mut PlayerFace, Now) -> (T, Vec<Step>),
    ) -> (T, Vec<Step>) {
        if self.is_asleep {
            return (otherwise, Vec::new());
        }
        self.try_it(now, otherwise, work)
    }

    /// [`Self::enter`] for what has no answer.
    pub fn tell(
        &mut self,
        now: Now,
        work: impl FnOnce(&mut PlayerFace, Now) -> Vec<Step>,
    ) -> Vec<Step> {
        self.enter(now, (), |face, now| ((), work(face, now))).1
    }

    fn try_it<T>(
        &mut self,
        (facts, drawing): Now,
        otherwise: T,
        work: impl FnOnce(&mut PlayerFace, Now) -> (T, Vec<Step>),
    ) -> (T, Vec<Step>) {
        let run = || work(&mut self.face, (facts, &mut *drawing));
        if let Ok(done) = catch_unwind(AssertUnwindSafe(run)) {
            return done;
        }
        self.is_asleep = true;
        self.face = self.face.start_over();
        let closes = catch_unwind(AssertUnwindSafe(|| drawing.close()));
        let line = if closes.is_ok() {
            "player: controls failed"
        } else {
            "player: controls failed, and their layer doesn't close"
        };
        (otherwise, after_a_panic(line))
    }

    /// The viewer asks for something, so that a face which has panicked is tried again.
    pub fn wake(&mut self) {
        self.is_asleep = false;
    }

    pub fn begin_attempt(&mut self, number: u64, now: Now) -> Vec<Step> {
        if self.is_asleep {
            self.face.note_attempt(number);
        }
        self.tell(now, |face, now| face.begin_attempt(number, now))
    }

    pub fn take_plan(&mut self, file: Option<String>, playing: Playing) {
        self.face.take_plan(file, playing);
    }

    pub fn outputs_changed(&mut self, audio: AudioCapabilities, display: Option<DisplayMatch>) {
        self.face.outputs_changed(audio, display);
    }

    #[cfg(any(test, feature = "debug-probes"))]
    pub fn take_debug_title(&mut self, title: std::sync::Arc<bale_core::catalog::title::Title>) {
        self.face.take_debug_title(title);
    }

    pub fn film_began(&mut self, now: Now) -> Vec<Step> {
        if self.is_asleep {
            self.face.start.has_played = true;
        }
        self.tell(now, PlayerFace::film_began)
    }

    pub fn tracks(&mut self, captions: ClosedCaptionsState, now: Now) -> Vec<Step> {
        if self.is_asleep {
            self.face.note_captions(captions);
        }
        self.tell(now, |face, now| face.tracks(captions, now))
    }

    pub fn accepts_system_toggle(&mut self, now_ms: i64) -> bool {
        self.face.accepts_system_toggle(now_ms)
    }

    pub fn key(&mut self, press: Press, now: Now) -> (bool, Vec<Step>) {
        if press.is_down && press.is_first {
            self.wake();
        }
        // A press that ends in a panic has done something.
        let is_awake = !self.is_asleep;
        self.enter(now, is_awake, |face, now| face.key(press, now))
    }

    pub fn back(&mut self, now: Now) -> Vec<Step> {
        self.or_leaves(now, PlayerFace::back)
    }

    /// Nobody would close the player otherwise.
    pub fn film_ends(&mut self, now: Now) -> Vec<Step> {
        self.or_leaves(now, PlayerFace::film_ends)
    }

    fn or_leaves(
        &mut self,
        now: Now,
        work: impl FnOnce(&mut PlayerFace, Now) -> Vec<Step>,
    ) -> Vec<Step> {
        let leaves = || Step::Ask(Request::Leave);
        if self.is_asleep {
            return vec![leaves()];
        }
        let (is_done, mut steps) = self.try_it(now, false, |face, now| (true, work(face, now)));
        if !is_done {
            steps.push(leaves());
        }
        steps
    }

    /// Also from a face that is asleep: the page underneath has to know.
    pub fn record_return(&mut self, now: Now) -> Vec<Step> {
        let work = |face: &mut PlayerFace, now: Now| ((), face.record_return(now));
        self.try_it(now, (), work).1
    }

    pub fn shut_down(&mut self, now: Now) -> Vec<Step> {
        let work = |face: &mut PlayerFace, now: Now| ((), face.shut_down(now));
        self.try_it(now, (), work).1
    }
}

/// The host is left as if nothing were over the film.
fn after_a_panic(line: &str) -> Vec<Step> {
    let requests = [
        Request::Log(line.to_owned()),
        Request::HideSubtitles(false),
        Request::CoverSubtitles {
            is_covered: false,
            milliseconds: 0,
        },
        Request::LetHostFocus(false),
        Request::ShowHost(false),
        Request::FocusPage,
        Request::Toast("This couldn't open"),
    ];
    requests.into_iter().map(Step::Ask).collect()
}

impl PlayerFace {
    /// A new face in this one's place: it knows of the visit what the host has told, and nothing else.
    fn start_over(&mut self) -> Self {
        let mut face = Self::new(
            self.opened.clone(),
            self.console.clone(),
            self.viewer_settings.clone(),
        );
        face.attempt = self.attempt.take();
        face.start.has_played = self.start.has_played;
        face.told = std::mem::take(&mut self.told);
        face.tracks = std::mem::take(&mut self.tracks);
        // As after a layer that couldn't open: only a key brings something up.
        face.layer_has_failed = true;
        face
    }
}
