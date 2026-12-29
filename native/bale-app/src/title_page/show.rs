//! What a title's page draws, and what follows from it for the host.

use bale_core::calendar_view::date_after;
use bale_core::catalog::title_json::DrawOptions;
use bale_core::catalog::wire::Date;
use bale_core::title_page::{Extent, Loading};
use ui::detail_content::State;
use ui::layout::{Layout, XBOX};

use super::{TitlePage, drawing};
use crate::detail_cards::Draw;
use crate::host::Request;
use crate::page::Step;

/// What the debug server asks, as it was after the last event.
#[cfg(any(test, feature = "debug-probes"))]
#[derive(Default)]
pub struct Debug {
    progress: bale_core::title_page::Progress,
    /// How often the viewer picked a track: while the debug server looks a file up, another one makes it a matter of the
    /// past.
    pub track_picks: u32,
}

impl TitlePage {
    pub(super) fn show_state(&mut self, loading: Option<Loading>, error: Option<String>) {
        if !self.is_open {
            return;
        }
        if let Some(loading) = loading {
            let state = State::Loading(drawing::shape(loading));
            self.steps.push(Step::Draw(Draw::State(state)));
        }
        if let Some(message) = error {
            let button = "Retry".to_owned();
            let state = State::Error { message, button };
            self.steps.push(Step::Draw(Draw::State(state)));
            self.clear_names();
        }
    }

    /// Nothing while the page is off the screen: what is for one drawing only is for the next one.
    pub(super) fn show(&mut self, what: Extent) {
        let Some(today) = self.date().filter(|_| self.is_open) else {
            return;
        };
        let options = DrawOptions {
            preferences: self.look.badges.clone(),
            poster_width: f64::from(Layout::new(XBOX).poster.width),
            raster_scale: f64::from(self.scale),
            today,
            thousands: self.thousands.clone(),
        };
        let mut more_button = None;
        let draw = self.title.drawing(what, &options, |drawing| {
            more_button = drawing.action("more");
            match what {
                Extent::All => drawing::page(drawing),
                Extent::Top => drawing::top(drawing),
            }
        });
        // Nothing is drawn before the page has its title.
        let Some(draw) = draw else {
            return;
        };
        self.more_button = more_button;
        self.steps.push(Step::Draw(draw));
        if what == Extent::All {
            self.clear_names();
        }
        self.tell_title();
        self.warm_decoder();
    }

    /// Each stop's name is told when focus comes to it.
    fn clear_names(&mut self) {
        self.ask(Request::Names {
            names: Vec::new(),
            append: false,
            total: None,
        });
    }

    /// A screen reader reads the page's name, and the host looks at the id when a page that was opened from this one leads
    /// back here.
    fn tell_title(&mut self) {
        let id = self.title.ids().map(|ids| ids.title.to_owned());
        if self.told_id != id {
            self.told_id.clone_from(&id);
            let name = self.title.name().map(str::to_owned);
            let page = name.map(|title| Request::Page { title });
            self.steps.extend(page.map(Step::Ask));
            let shown = id.map(|content_id| Request::Shows { content_id });
            self.steps.extend(shown.map(Step::Ask));
        }
    }

    /// An AV1 file the viewer may play warms its decoder while they read this page. The host does that once.
    fn warm_decoder(&mut self) {
        let Some(shown) = self.title.av1_file() else {
            return;
        };
        let Some(title) = self.title.title_to_start(&shown.title) else {
            return;
        };
        let warmed = (title.clone(), shown.file);
        let is_told = self.warmed.as_ref().is_some_and(|(title, file)| {
            title.content_id == warmed.0.content_id && *file == warmed.1
        });
        if !is_told {
            let request = Request::WarmDecoder {
                content_id: warmed.0.content_id.clone(),
                file: warmed.1.clone(),
            };
            self.warmed = Some(warmed);
            self.ask(request);
        }
    }

    /// The viewer's date now: the page may be open past midnight.
    pub(super) fn date(&self) -> Option<Date> {
        const DAY: i64 = 24 * 60 * 60;
        match self.tomorrow.filter(|&tomorrow| self.now >= tomorrow) {
            Some(tomorrow) => Some(date_after(self.today?, (self.now - tomorrow) / DAY + 1)),
            None => self.today,
        }
    }
}

// ---- For the debug server

#[cfg(any(test, feature = "debug-probes"))]
impl TitlePage {
    pub(super) fn note_progress(&mut self) {
        self.debug.progress = self.title.progress();
    }

    /// `state` is "loaded" once the title, a series' seasons and Play's own title are here, and it is known what Auto goes
    /// by.
    pub(super) fn description(&self) -> String {
        let progress = &self.debug.progress;
        let waits = !progress.seasons_read || progress.play_loading || self.viewer.auto.is_none();
        let state = match progress.state {
            "loaded" if waits => "loading",
            "" => "loading",
            state => state,
        };
        let ids = self.title.ids();
        let play = self.title.play_target();
        let none = "none";
        format!(
            "Detail: state={state} content={} episode={} library={} play={} file={} cast={} picks={} opening={}",
            self.shown_id(),
            (ids.and_then(|ids| ids.play))
                .or(self.start.episode.as_deref())
                .unwrap_or(none),
            self.start.library.as_deref().unwrap_or(none),
            play.map_or(none, |target| target.id),
            progress.file.as_deref().unwrap_or("auto"),
            progress.has_cast,
            self.debug.track_picks,
            self.is_opening,
        )
    }
}
