//! What a mount of the attempt is made of, and the film that is asked for before there is room for it: its first bytes, its
//! index and what lies at its place are there when the film opens. Only an original opens early. A remux or an HLS film is one
//! stream from the place on, which its mount opens.

use bale_core::film_opening::StreamKind;
use bale_core::route::RouteDecision;
use bale_core::start_budget::StartBudget;

use super::attempt::{EarlyFilm, Mount};
use super::errors::Trouble;
use super::films::FilmStart;
use super::order::{FilmOrder, Order};
use super::world::{OpeningQuestion, SubtitleStart};
use super::{PlayerFlow, Turn};

/// A resumed film may begin this far after its place, if a keyframe lies there (`film_opening`).
const RESUMES_WITHIN: f64 = 3.0;

impl PlayerFlow {
    /// Opens the reader of the attempt's plan for a mount at this second of the player.
    pub(super) fn open_film_early(
        &mut self,
        turn: &mut Turn<'_>,
        player_start: f64,
    ) -> Result<(), Trouble> {
        let start = self.film_start(player_start);
        let server = self.server.clone().unwrap_or_default();
        let Some(attempt) = self.attempt.as_ref() else {
            return Ok(());
        };
        let no_stream = || Trouble::invalid("The playback plan has no playable stream.");
        let stream = attempt.stream(&server).ok_or_else(no_stream)?;
        if stream.kind.is_forward_only() {
            return Ok(());
        }
        let number = self.new_film(turn);
        if let Some(attempt) = self.attempt.as_mut() {
            attempt.early_film = Some(EarlyFilm {
                number,
                plan: attempt.play.as_ref().map_or(0, |play| play.plans),
                player_start,
                reader_opened: None,
            });
        }
        (turn.world).order(Order::Film(number, FilmOrder::Read(start)));
        Ok(())
    }

    /// The attempt's early film, if it was opened for this plan and place. Any other mount closes it.
    fn take_early_film(&mut self, turn: &mut Turn<'_>, start: f64) -> Option<EarlyFilm> {
        let attempt = self.attempt.as_mut()?;
        let plan = attempt.play.as_ref().map_or(0, |play| play.plans);
        let early = attempt.early_film.as_ref()?;
        if early.plan == plan && early.player_start == start {
            return attempt.early_film.take();
        }
        self.close_early_film(turn);
        None
    }

    /// The attempt's next mount, by its film's number. None: the plan has nothing to play.
    pub(super) fn next_mount(
        &mut self,
        turn: &mut Turn<'_>,
        start: f64,
        is_paused: bool,
    ) -> Option<u64> {
        let early = self.take_early_film(turn, start);
        if early.is_none() {
            let server = self.server.clone().unwrap_or_default();
            self.attempt.as_ref()?.stream(&server)?;
        }
        let number = match &early {
            Some(early) => early.number,
            None => self.new_film(turn),
        };
        self.begin_mount(turn, number, is_paused, early);
        Some(number)
    }

    pub(super) fn begin_mount(
        &mut self,
        turn: &mut Turn<'_>,
        number: u64,
        starts_paused: bool,
        early: Option<EarlyFilm>,
    ) {
        let hangs = turn.world.take_hang();
        let budget = turn.world.debug().start_budget_ms;
        let server = self.server.clone().unwrap_or_default();
        let Some(attempt) = self.attempt.as_mut() else {
            return;
        };
        let stream = attempt.stream(&server);
        let plan = attempt.plan();
        attempt.media = Some(Mount {
            number,
            stream: stream.as_ref().map_or(StreamKind::File, |s| s.kind),
            delivery: plan.and_then(|plan| plan.delivery.clone()),
            duration: stream.and_then(|stream| stream.duration),
            timeline: attempt.timeline(),
            route: RouteDecision::default(),
            route_words: "",
            is_rav1g_route: false,
            has_source: false,
            is_cancelled: false,
            is_reading: early.is_some(),
            reader_opened: early.and_then(|early| early.reader_opened),
            has_player: false,
            has_opened: false,
            film_opened: None,
            opens_at_start: false,
            starts_paused,
            is_usable: None,
            is_open: false,
            has_started: false,
            playing_from: None,
            has_failed: false,
            start_budget: StartBudget::new(budget, turn.ms),
            start_budget_ran_out: false,
            is_mounting: true,
            is_reconnecting: false,
            paused_at: None,
            pictures: None,
            engine_refused: false,
            hangs,
            seek: None,
            audio: None,
        });
    }

    /// What a debug file turned out to be, in the mount that read it.
    pub(super) fn take_debug_stream(&mut self, film: u64) {
        let server = self.server.clone().unwrap_or_default();
        let Some(attempt) = self.attempt.as_mut() else {
            return;
        };
        let duration = match attempt.stream(&server) {
            Some(stream) => stream.duration,
            None => (attempt.plan()).and_then(|plan| plan.source.as_ref()?.duration_seconds),
        };
        let delivery = attempt.plan().and_then(|plan| plan.delivery.clone());
        let timeline = attempt.timeline();
        if let Some(media) = attempt.media.as_mut().filter(|media| media.number == film) {
            (media.duration, media.delivery, media.timeline) = (duration, delivery, timeline);
        }
    }

    /// Where the reader begins, and how much of the film it needs there. Only a resume may open beside its place.
    pub(super) fn film_start(&self, place: f64) -> FilmStart {
        let resumes = self.resumes_at(place);
        let play = self.attempt.as_ref().and_then(|a| a.play.as_ref());
        FilmStart {
            play: play.map_or(0, |play| play.number),
            place,
            needed_to: if resumes {
                place + RESUMES_WITHIN
            } else {
                place
            },
        }
    }

    fn resumes_at(&self, place: f64) -> bool {
        let resumes = self.attempt.as_ref().and_then(|a| a.resumes_at) == Some(place);
        self.debug.switches.opens_near.unwrap_or(resumes)
    }

    pub(super) fn opening_question(
        &self,
        film: u64,
        start: f64,
        is_paused: bool,
    ) -> Option<OpeningQuestion<'_>> {
        let attempt = self.attempt.as_ref()?;
        let play = attempt.play.as_ref()?;
        Some(OpeningQuestion {
            mount: film,
            plan: &play.plan,
            asked: &play.asked,
            file: attempt.playing_file(),
            stream: attempt.mount(film)?.stream,
            place: start,
            resumes: attempt.resumes_at == Some(start),
            is_paused,
            downscale_declined: attempt.downscale_declined,
            rav1g_withdrawn: attempt.rav1g_withdrawn,
        })
    }

    pub(super) fn subtitle_start(&self, film: u64) -> Option<SubtitleStart> {
        let attempt = self.attempt.as_ref()?;
        Some(SubtitleStart {
            mount: film,
            play: attempt.play.as_ref()?.number,
            is_ffmpeg: attempt.mount(film)?.route.use_ffmpeg,
            has_recovered: attempt.has_replanned,
            is_look_read: attempt.is_look_read,
        })
    }
}

impl super::attempt::Attempt {
    /// The file that plays: the plan's, else the one that the start named.
    pub fn playing_file(&self) -> Option<&str> {
        let plan = self.plan();
        let source = plan.and_then(|plan| plan.source.as_ref());
        let source = source.and_then(|source| source.media_file_id.as_deref());
        source
            .or_else(|| plan?.effective_media_file_id.as_deref())
            .or(self.file.as_deref())
    }
}
