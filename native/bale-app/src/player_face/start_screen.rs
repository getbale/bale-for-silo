//! The start screen, from Play until the first picture, and the wait bar after that. The art that it shows first stays: a
//! logo that is up is never taken for another one.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use bale_core::catalog::address::Address;

use super::calls::Call;
use super::pieces::FADE_MS;
use super::request::{Picture, Step, Timer};
use super::spinner::Spinner;
use super::{Cx, Opened, PlayerFace, texts};

/// A film that goes on starts this many seconds earlier than the viewer left it.
const REWIND: f64 = 7.0;
/// Not where so little was seen.
const LEAST_TO_REWIND: f64 = 30.0;

#[derive(Clone, Debug, PartialEq)]
pub struct StartLook {
    pub title: Arc<str>,
    pub episode: Arc<str>,
    pub status: Arc<str>,
    pub backdrop: Option<Arc<Path>>,
    pub logo: Option<Arc<Path>>,
    /// The name stands where the logo would: it is known that none comes, or it still has to be read.
    pub shows_title: bool,
    pub fades: bool,
    pub animates: bool,
}

#[derive(Debug, Default)]
pub struct StartScreen {
    /// None: it is not on screen.
    pub look: Option<StartLook>,
    /// Counts the start screens, so that what was asked for an earlier one does nothing.
    count: u32,
    /// The first picture was there, in this visit to the player. A later attempt has no start screen.
    pub has_played: bool,
    spinner: Spinner,
    /// The spinner's time isn't over yet when the first picture comes: it is not drawn as a wait.
    is_finishing: bool,
    /// The bar of a wait is on screen.
    pub waits: bool,
}

impl StartScreen {
    pub fn is_visible(&self) -> bool {
        self.look.is_some()
    }

    pub fn is_spinner_visible(&self) -> bool {
        self.spinner.is_visible()
    }

    /// What was waited for is there, and covers the film. The spinner's own time still runs.
    pub fn end_wait_at_once(&mut self) {
        self.is_finishing = self.spinner.is_visible();
        self.waits = false;
    }

    fn of(&mut self, start: u32) -> Option<&mut StartLook> {
        // One that fades out takes no more art.
        self.look
            .as_mut()
            .filter(|look| self.count == start && !look.fades)
    }
}

impl Opened {
    /// Where the film starts, as the server is asked for it. None: at its beginning, unless the server knows better.
    pub fn start_position(&self) -> Option<f64> {
        let asked = self.override_position;
        let is_place = |place: &f64| place.is_finite() && *place >= 0.0;
        let known = self.title.playback_position_seconds;
        let place = asked
            .filter(is_place)
            .or(known.filter(|place| place.is_finite() && *place > 0.0))?;
        // Start over is a place that the viewer chose.
        let is_moved = !self.keeps_place && asked != Some(0.0) && place >= LEAST_TO_REWIND;
        Some(if is_moved { place - REWIND } else { place })
    }

    fn start_look(&self, animates: bool) -> StartLook {
        let status = match self.start_position() {
            Some(place) if place > 0.0 => {
                format!("Resuming at {}", texts::clock(texts::whole(place), false))
            }
            _ => "Starting".to_owned(),
        };
        StartLook {
            title: self.title.title.as_str().into(),
            episode: texts::episode_line(&self.title, self.episode_number_end).into(),
            status: status.into(),
            backdrop: None,
            logo: None,
            shows_title: false,
            fades: false,
            animates,
        }
    }
}

impl PlayerFace {
    /// The host's loading began or ended, an attempt starts, or time went by.
    pub(super) fn update_wait(&mut self, cx: &mut Cx) {
        let facts = cx.facts;
        let start = &mut self.start;
        let waits = facts.waits() || self.up_next.search.is_waiting();
        let is_visible = start.spinner.update(waits, facts.now_ms);
        // Without the spinner's delay, so that a start never opens on plain black.
        let starts = (facts.waits() || facts.is_starting())
            && !start.has_played
            && facts.is_active()
            && !facts.has_failed();
        if starts {
            self.show_start_screen(cx);
        } else if start.look.as_ref().is_some_and(|look| !look.fades) {
            self.clear_start_screen(cx);
        }
        let start = &mut self.start;
        if !is_visible || waits && start.has_played {
            start.is_finishing = false;
        }
        start.waits = is_visible && !starts && !start.is_finishing;
    }

    fn show_start_screen(&mut self, cx: &mut Cx) {
        if self.start.is_visible() {
            return;
        }
        let title = &self.opened.title;
        self.start.count += 1;
        let start = self.start.count;
        self.start.look = Some(self.opened.start_look(cx.facts.animates()));
        if let Some(backdrop) = &title.backdrop_url {
            cx.step(Step::Picture(Picture::Backdrop { start }, backdrop.clone()));
        }
        match &title.series_id {
            Some(series) if title.kind == "episode" => cx.step(Step::Call(Call::SeriesLogo {
                start,
                series: series.clone(),
                library: self.opened.library.clone(),
            })),
            _ => self.read_logo(start, title.logo_url.clone(), cx),
        }
        self.update_subtitles(cx);
    }

    pub(super) fn read_logo(&mut self, start: u32, logo: Option<Address>, cx: &mut Cx) {
        match logo {
            Some(logo) if self.start.of(start).is_some() => {
                cx.step(Step::Picture(Picture::Logo { start }, logo));
            }
            _ => self.show_title(start),
        }
    }

    /// No logo comes.
    pub(super) fn show_title(&mut self, start: u32) {
        if let Some(look) = self.start.of(start) {
            look.shows_title = true;
        }
    }

    pub(super) fn show_backdrop(&mut self, start: u32, file: Option<PathBuf>) {
        if let Some(look) = self.start.of(start) {
            look.backdrop = file.map(Into::into);
        }
    }

    pub(super) fn show_logo(&mut self, start: u32, file: Option<PathBuf>) {
        if let Some(look) = self.start.of(start) {
            if look.logo.is_none() {
                look.logo = file.map(Into::into);
            }
            look.shows_title = true;
        }
    }

    /// The film's first picture is there.
    pub(super) fn begin_film(&mut self, cx: &mut Cx) {
        let start = &mut self.start;
        if std::mem::replace(&mut start.has_played, true) {
            return;
        }
        start.is_finishing = start.spinner.is_visible();
        let Some(look) = &mut start.look else {
            return;
        };
        if !cx.facts.animates() {
            return self.clear_start_screen(cx);
        }
        look.fades = true;
        let timer = Timer::StartFaded { start: start.count };
        cx.step(Step::Wait(timer, Duration::from_millis(FADE_MS.into())));
    }

    pub(super) fn end_start_fade(&mut self, start: u32, cx: &mut Cx) {
        let fades = self.start.look.as_ref().is_some_and(|look| look.fades);
        if fades && self.start.count == start {
            self.clear_start_screen(cx);
        }
    }

    pub(super) fn clear_start_screen(&mut self, cx: &mut Cx) {
        self.start.look = None;
        self.update_subtitles(cx);
    }
}
