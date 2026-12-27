//! The month picker over the page: opening and closing it, and the months its days are marked from.

use bale_core::calendar_view as view;
use ui::calendar::{At, PickerLevel};
use ui::calendar_content::PickerInput;

use super::calls::MonthId;
use super::picker::{Outcome, Picker};
use super::{CalendarPage, Draw};
use crate::host::Request;

pub struct MonthPicker {
    pub picker: Picker,
    /// The month it asked for last, by its first day: one of the page's, or its own.
    asked: Option<(i32, MonthId)>,
    /// How many releases the days have of the month that came last. They stay when the month goes.
    releases: Option<(i32, Vec<usize>)>,
}

impl MonthPicker {
    pub fn has_release(&self, day: i32) -> bool {
        self.releases.as_ref().is_some_and(|(start, releases)| {
            let place = usize::try_from(day - start).ok();
            place.and_then(|place| releases.get(place)) > Some(&0)
        })
    }

    pub fn asked(&self) -> Option<MonthId> {
        self.asked.map(|(_, id)| id)
    }

    /// The first day of the month whose days it shows; None on another level.
    fn month_on_show(&self) -> Option<i32> {
        let shows_days = self.picker.level == PickerLevel::Days;
        let month = view::month(self.picker.shown).filter(|_| shows_days)?;
        Some(month.start)
    }
}

impl CalendarPage {
    pub(super) fn open_picker(&mut self) {
        if self.picker.is_some() {
            return;
        }
        let is_year_first = self.words.is_year_first();
        self.picker = Some(MonthPicker {
            picker: Picker::new(self.selected, self.today, is_year_first),
            asked: None,
            releases: None,
        });
        self.refresh_picker();
        self.ask(Request::OverShell { shown: true });
        self.want_picker_month();
    }

    pub(super) fn on_picker(&mut self, input: PickerInput) {
        let Some(open) = &mut self.picker else {
            return;
        };
        match open.picker.take(input) {
            Outcome::Nothing => {}
            Outcome::Moved => self.refresh_picker(),
            Outcome::Turned => {
                self.refresh_picker();
                self.want_picker_month();
            }
            Outcome::Day(day) => self.choose_day(day),
            Outcome::Close => self.close_picker(At::Month),
        }
    }

    fn refresh_picker(&mut self) {
        if let Some(open) = &self.picker {
            let name = self.picker_focus_name(open);
            self.ask(Request::Focused { index: None, name });
        }
        self.show_picker();
    }

    /// The picker's month, if it is this day's, becomes the page's: it isn't read twice.
    fn choose_day(&mut self, day: i32) {
        let start = view::month(day).map(|month| month.start);
        let asked = self.picker.as_ref().and_then(|open| open.asked);
        if let Some((month, id)) = asked.filter(|(month, _)| Some(*month) == start) {
            self.months.adopt(month, id);
        }
        self.close_picker(At::Strip);
        self.select_day(day, false);
    }

    /// Focus goes back to the page, at `to`.
    pub(super) fn close_picker(&mut self, to: At) {
        let Some(open) = self.picker.take() else {
            return;
        };
        self.months.let_go_of_picker(open.asked());
        self.focus(to, 0);
        self.draw(Draw::Picker(None));
        self.ask(Request::OverShell { shown: false });
    }

    /// Asks for the month whose days are on show, unless its releases are known.
    fn want_picker_month(&mut self) {
        let (Some(open), Some(terms)) = (&mut self.picker, &self.terms) else {
            return;
        };
        let Some(start) = open.month_on_show() else {
            return;
        };
        let is_known = open.releases.as_ref().is_some_and(|(of, _)| *of == start);
        if is_known || self.months.with_day(start).is_some() {
            return;
        }
        let asked = open.asked;
        if !asked.is_some_and(|(of, id)| of == start && self.months.has(id)) {
            open.asked = None;
            self.months.let_go_of_picker(asked.map(|(_, id)| id));
            let id = self.months.found(start).unwrap_or_else(|| {
                let (id, call) = self.months.load(start, terms);
                self.calls.extend(call);
                id
            });
            if let Some(open) = &mut self.picker {
                open.asked = Some((start, id));
            }
        }
        self.mark_picker();
    }

    /// Marks the days on show, once the month asked for them is here.
    pub(super) fn mark_picker(&mut self) {
        let Some(open) = &mut self.picker else {
            return;
        };
        let on_show = open.month_on_show();
        let asked = open.asked.filter(|(start, _)| Some(*start) == on_show);
        let Some((start, id)) = asked else {
            return;
        };
        if let Some(month) = self.months.loaded(id) {
            open.releases = Some((start, month.releases.clone()));
            self.show_picker();
        }
    }
}
