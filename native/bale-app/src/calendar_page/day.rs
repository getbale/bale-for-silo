//! Which day is selected, and how its releases and their art come.

use bale_core::api::ApiError;
use bale_core::artwork_settings::ArtworkSettings;
use bale_core::calendar_calls::{ArtArguments, ArtCard, CardArt, Month, MonthFacts};
use bale_core::calendar_locale::Label;
use bale_core::calendar_view as view;
use ui::calendar::At;

use super::calls::{Call, MonthId, error_text};
use super::{CalendarPage, DWELL, DayState, SELECTION_RESTS};
use crate::host::Request;
use crate::page::Step;

/// The selected day on its way, until another load takes its place.
pub struct DayLoad {
    month: MonthId,
    day: i32,
    /// Focus goes to the day's first card once it shows.
    enters_grid: bool,
    /// The other months the strip reaches into.
    neighbours: Vec<MonthId>,
    /// The day shows, or its error.
    is_settled: bool,
}

impl CalendarPage {
    /// `dwell`: the day is read once it stays selected for a moment.
    pub(super) fn select_day(&mut self, day: i32, dwell: bool) {
        if !view::contains(day) {
            return;
        }
        if day != self.selected {
            let slide = day - self.selected;
            self.return_to = None;
            self.selected = day;
            self.show(slide);
            if dwell {
                self.begin_dwell();
            } else {
                self.load_day(&[], false);
            }
        } else if !dwell && self.dwell.is_some() {
            self.load_day(&[], false);
        }
        self.focus(At::Strip, 0);
    }

    /// The cards before stay on screen meanwhile, but nothing more is read for them.
    fn begin_dwell(&mut self) {
        self.end_load();
        let ticket = self.tickets.issue();
        self.dwell = Some(ticket);
        self.steps.push(Step::Wait {
            timer: SELECTION_RESTS,
            ticket,
            after: DWELL,
        });
    }

    pub(super) fn end_load(&mut self) {
        self.dwell = None;
        self.showing += 1;
        self.loading = None;
        self.art.end();
    }

    /// Reads the selected day, and the months around it. `again`: months to read too when they are near enough.
    pub(super) fn load_day(&mut self, again: &[i32], enters_grid: bool) {
        self.end_load();
        self.can_pass = false;
        let day = self.selected;
        let Some(terms) = &self.terms else {
            let message = self.words.label(Label::SignedOut).to_owned();
            self.show_state(DayState::Error(message));
            return;
        };
        let near = view::cache_months(day).unwrap_or_default();
        let picker = self.picker.as_ref().and_then(|open| open.asked());
        self.months.keep_only(&near, picker);
        let mut starts = view::request_months(day).unwrap_or_default();
        for start in again.iter().filter(|start| near.contains(start)) {
            if !starts.contains(start) {
                starts.push(*start);
            }
        }
        let mut ids = Vec::new();
        for start in starts {
            let (id, call) = self.months.of_page(start, terms);
            self.calls.extend(call);
            ids.push(id);
        }
        self.forget_gone_day();
        let Some((month, neighbours)) = ids.split_first() else {
            return;
        };
        self.loading = Some(DayLoad {
            month: *month,
            day,
            enters_grid,
            neighbours: neighbours.to_vec(),
            is_settled: false,
        });
        if self.months.loaded(*month).is_some() {
            self.settle_day(None);
        } else {
            self.show_state(DayState::Loading);
        }
    }

    /// Focus leaves the button, which goes.
    pub(super) fn retry(&mut self) {
        self.focus(At::Strip, 0);
        self.load_day(&[], false);
    }

    /// The server answers again: the months that couldn't be read are read once more. A day that waits does it by itself.
    pub(super) fn retry_lost(&mut self) {
        if self.dwell.is_some() || !self.can_pass {
            return;
        }
        let is_on_button = self.has_host_focus && self.at == At::Grid;
        if is_on_button && matches!(self.state, DayState::Error(_)) {
            self.retry();
        } else {
            self.load_day(&[], false);
        }
    }

    /// The day on screen goes with its month. Whoever calls this shows the next state in the same step.
    pub(super) fn forget_gone_day(&mut self) {
        let is_gone = |(month, _): (MonthId, i32)| !self.months.is_of_page(month);
        if self.shown.is_some_and(is_gone) {
            self.shown = None;
            if matches!(self.state, DayState::Cards) {
                self.state = DayState::Loading;
            }
        }
    }

    pub(super) fn on_month(
        &mut self,
        id: MonthId,
        given: Option<ArtworkSettings>,
        answer: Result<(MonthFacts, Month), ApiError>,
    ) {
        let Some(terms) = &mut self.terms else {
            return;
        };
        self.can_pass |= answer.as_ref().is_err_and(ApiError::can_pass);
        let error = answer.as_ref().err().map(error_text);
        let arrival = self.months.answered(id, given, answer.ok(), terms);
        self.calls.extend(arrival.calls);
        if let Some(artwork) = arrival.read {
            self.ask(Request::KeepArtwork { artwork });
        }
        let load = self.loading.as_ref();
        if load.is_some_and(|load| load.month == id && !load.is_settled) {
            self.settle_day(error);
        } else if load.is_some_and(|load| load.is_settled && load.neighbours.contains(&id)) {
            self.show(0);
        }
        self.mark_picker();
    }

    /// The month of the selected day is here, or can't be read.
    fn settle_day(&mut self, error: Option<String>) {
        let Some(load) = &mut self.loading else {
            return;
        };
        load.is_settled = true;
        let (month, day, enters_grid) = (load.month, load.day, load.enters_grid);
        if let Some(message) = error {
            self.state = DayState::Error(message);
            self.show(0);
            return;
        }
        self.show_releases(month, day);
        if enters_grid && self.is_on_strip() {
            self.focus(At::Grid, 0);
        }
        self.begin_art(month, day);
    }

    fn show_releases(&mut self, month: MonthId, day: i32) {
        // A month that was read again has what the card menu changed.
        if self.shown != Some((month, day)) {
            self.flags.clear();
        }
        self.shown = Some((month, day));
        self.state = match self.shown_cards() {
            [] => DayState::Empty,
            _ => DayState::Cards,
        };
        self.show(0);
        self.return_to_release();
    }

    /// Back from a title's page: focus goes to its card, or to what took its place.
    pub(super) fn return_to_release(&mut self) {
        let Some((month, day)) = self.shown else {
            return;
        };
        let Some((id, index)) = self.return_to.take() else {
            return;
        };
        let month = self.months.loaded(month);
        let found = month.and_then(|month| month.month.find(month.place(day)?, &id, index));
        match found {
            Some(index) => self.focus(At::Grid, index),
            None => self.focus(At::Strip, 0),
        }
    }

    pub(super) fn has_release(&self, day: i32) -> bool {
        let month = self.months.with_day(day);
        month.is_some_and(|month| month.releases(day) > 0)
    }

    pub(super) fn show_state(&mut self, state: DayState) {
        self.state = state;
        self.show_day();
    }

    // ---- The art of its cards

    fn begin_art(&mut self, month: MonthId, day: i32) {
        let Some(loaded) = self.months.loaded(month) else {
            return;
        };
        let Some(place) = loaded.place(day) else {
            return;
        };
        let wanted = loaded.month.wanted(place, self.now).into_iter();
        let cards = self
            .art
            .begin(self.showing, (month, day), wanted.cloned().collect());
        for card in cards {
            self.read_art(self.showing, month, day, card);
        }
    }

    fn read_art(&mut self, showing: u64, month: MonthId, day: i32, card: ArtCard) {
        let (Some(loaded), Some(terms)) = (self.months.loaded(month), &self.terms) else {
            return;
        };
        let arguments = ArtArguments {
            card,
            widths: terms.widths,
            settings: loaded.settings,
        };
        self.calls.push(Call::Art {
            month,
            day,
            showing,
            arguments: Box::new(arguments),
        });
    }

    /// Without its art a card stays as it is, and the next showing of the day asks again.
    pub(super) fn on_art(
        &mut self,
        (showing, month, day): (u64, MonthId, i32),
        id: &str,
        art: Option<&CardArt>,
    ) {
        let is_taken = art.is_some_and(|art| self.months.take_art(month, day, id, art));
        if is_taken && self.shown == Some((month, day)) {
            self.show_day();
        }
        if let Some(card) = self.art.done(showing, month, day, id) {
            self.read_art(showing, month, day, card);
        }
    }
}
