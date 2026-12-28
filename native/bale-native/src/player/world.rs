//! What the flows see of a visit at once (`bale_app::player_flow::world`).

use std::rc::Rc;
use std::sync::Arc;

use bale_app::player_face::PlayerFace;
use bale_app::player_face::facts::Facts;
use bale_app::player_face::request::Request;
use bale_app::player_flow::debug::{Hang, Switches};
use bale_app::player_flow::errors::Trouble;
use bale_app::player_flow::films::{FilmNow, Reads};
use bale_app::player_flow::order::{Number, Order};
use bale_app::player_flow::world::{
    ControlsNews, OpeningQuestion, Opens, RememberedPlan, SubtitleAnswer, SubtitleCall, TrackPick,
    World,
};
use bale_core::buffering::Mode;
use bale_core::catalog::title::Title;
use bale_core::playback_plan::PlaybackPlan;
use bale_core::player_session::attempt::Asked;
use bale_core::player_session::plays::Plays;
use bale_core::player_subtitles::Moment;
use bale_core::track_preferences::{PlayerTrackKind, PlayerTrackPlayed};

use super::films;
use super::visit::Visit;
use crate::console::{self, Console};
use crate::film;

pub struct Hands(pub Rc<Visit>);

impl Hands {
    fn plays(&self) -> Option<Arc<Plays>> {
        let prepared = self.0.questions.prepared()?;
        Some(Arc::clone(prepared.viewer.plays()))
    }
}

impl World for Hands {
    fn order(&mut self, order: Order) {
        self.0.carry_order(order);
    }

    fn new_film(&mut self) -> u64 {
        self.0.film_comes();
        self.0.new_film()
    }

    fn film(&self, mount: u64) -> FilmNow {
        films::now(mount)
    }

    fn reads(&self, mount: u64) -> Reads {
        films::reads(mount)
    }

    fn run_film(&mut self, mount: u64, plays: bool) -> bool {
        film::film(mount).is_some_and(|film| film.play(plays))
    }

    fn ask_opening(&mut self, question: OpeningQuestion<'_>) -> Opens {
        self.0.ask_opening(&question)
    }

    // ---- The play

    fn take_plan(&mut self, play: Number, answer: Number) -> Result<Asked, Trouble> {
        let plays = self.plays().ok_or_else(nobody_watches)?;
        Ok(plays.take_plan(play, answer)?)
    }

    fn switches_audio(&mut self, play: Number, audio: i32) -> bool {
        let plays = self.plays();
        plays.is_some_and(|plays| plays.switches_audio(play, audio).unwrap_or(false))
    }

    fn switched_audio(
        &mut self,
        play: Number,
        audio: i32,
    ) -> Result<(PlaybackPlan, Asked), Trouble> {
        let plays = self.plays().ok_or_else(nobody_watches)?;
        let asked = plays.switched_audio(play, audio)?;
        let playing = plays.playing(play);
        let (plan, _) = playing.ok_or_else(|| Trouble::impossible("The play is over."))?;
        Ok((plan, asked))
    }

    fn pick_track(&mut self, play: Number, kind: PlayerTrackKind, index: i32) -> Option<TrackPick> {
        let picked = self.plays()?.pick_track(play, kind, index).ok()?;
        Some(TrackPick {
            number: picked.pick,
            is_playing: picked.is_playing,
        })
    }

    fn refuse_track(&mut self, play: Number, pick: Number) {
        if let Some(plays) = self.plays() {
            // A play that is over has no picks any more.
            _ = plays.refuse_track(play, pick);
        }
    }

    fn played_tracks(&mut self, play: Number) -> Vec<PlayerTrackPlayed> {
        let title = self.0.title.borrow().clone();
        let plays = self.plays();
        plays.map_or_else(Vec::new, |plays| plays.played_tracks(play, &title.played()))
    }

    fn remember_plan(&mut self, play: Number) -> Option<RememberedPlan> {
        let remembered = self.plays()?.remember_plan(play).ok()?;
        Some(RememberedPlan {
            number: remembered.plan,
            is_wanted: remembered.is_wanted,
        })
    }

    fn forget_play(&mut self, play: Number) {
        if let Some(plays) = self.plays() {
            plays.forget(play);
        }
    }

    // ---- The controls and the subtitles

    fn controls(&mut self, facts: Facts, news: ControlsNews) -> (bool, Vec<Request>) {
        self.0.tell_controls_in_step(facts, news)
    }

    fn shows_wait(&self) -> bool {
        self.0.controls.read(PlayerFace::shows_wait) == Some(true)
    }

    fn shows_figures(&self) -> bool {
        self.0.controls.read(PlayerFace::shows_figures) == Some(true)
    }

    fn subtitles(&mut self, call: SubtitleCall, now: Moment) -> SubtitleAnswer {
        self.0.tell_subtitles(call, &now)
    }

    // ---- The console and its settings

    fn lowering_mode(&self) -> Mode {
        if self.0.attempts.ignores_limits() {
            Mode::Never
        } else {
            self.0.lowering()
        }
    }

    fn network_changes(&self) -> u32 {
        console::here().map_or(0, Console::network_changes)
    }

    fn debug(&self) -> Switches {
        self.0.switches()
    }

    fn take_hang(&mut self) -> Option<Hang> {
        self.0.take_hang()
    }

    fn take_seek_hang(&mut self) -> bool {
        self.0.take_seek_hang()
    }

    fn take_debug_title(&mut self, title: Arc<Title>) {
        self.0.take_debug_title(title);
    }

    fn rav1g_trouble(&self) -> Option<String> {
        self.0.rav1g_trouble()
    }

    fn describe_captions(&self, film: Option<String>) -> String {
        self.0.describe_captions(film)
    }
}

fn nobody_watches() -> Trouble {
    Trouble::impossible("Nobody watches.")
}

/// A viewer's build has nobody who sets any of it.
#[cfg(not(feature = "debug-probes"))]
impl Visit {
    fn film_comes(&self) {}

    fn switches(&self) -> Switches {
        Switches::default()
    }

    fn take_hang(&self) -> Option<Hang> {
        None
    }

    fn take_seek_hang(&self) -> bool {
        false
    }

    fn take_debug_title(&self, _: Arc<Title>) {}

    fn rav1g_trouble(&self) -> Option<String> {
        None
    }

    fn describe_captions(&self, _: Option<String>) -> String {
        String::new()
    }
}
