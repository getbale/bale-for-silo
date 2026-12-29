//! What the Calendar looks like.

use bale_core::calendar_calls::Card;
use bale_core::calendar_locale::{DateText, Label};
use bale_core::calendar_view::{self as view, DIM_OPACITY, PickerCell, civil};
use bale_core::catalog::artwork::ArtKind;
use ui::calendar::{PickerFocus, PickerLevel};
use ui::calendar_content::{Body, Content, Day, DayContent, Picker, Release};
use ui::card_art::CardArt;

use super::month_picker::MonthPicker;
use super::picker::Title;
use super::words::Words;
use super::{CalendarPage, DayState, Draw, places};

impl CalendarPage {
    /// The header, the day and the open picker. `slide`: how many days the selection moved since the last time.
    pub(super) fn show(&mut self, slide: i32) {
        let content = self.header();
        self.draw(Draw::Header { content, slide });
        self.show_day();
        self.show_picker();
    }

    fn header(&self) -> Content {
        let words = &self.words;
        let strip = view::strip(self.selected).unwrap_or_default();
        let days = strip.iter().map(|cell| Day {
            weekday: words.date(DateText::Weekday, cell.day),
            number: words.date(DateText::Day, cell.day),
            release: self.has_release(cell.day),
            today: cell.day == self.today,
            opacity: match view::contains(cell.day) {
                true => cell.opacity as f32,
                false => 0.0,
            },
            name: words.date(DateText::FullDate, cell.day),
        });
        Content {
            month: words.date(DateText::MonthYear, self.selected),
            filter: self.filter.label(words).to_owned(),
            days: days.collect(),
            release_ink: self.release_ink,
            places: places::header(),
        }
    }

    pub(super) fn show_day(&mut self) {
        let words = &self.words;
        let body = match &self.state {
            DayState::Loading => Body::Loading,
            DayState::Empty => {
                let (before, date, after) = words.empty_day(self.selected);
                Body::Empty(before, date, after)
            }
            DayState::Error(message) => {
                Body::Error(message.clone(), words.label(Label::Retry).to_owned())
            }
            DayState::Cards => {
                let cards = self.shown_cards().iter();
                Body::Cards(cards.map(|card| release(card, words)).collect())
            }
        };
        // Another day or another filter starts at its first card. The cards on screen stay those of their day while the
        // selection moves on (PM-Cal-2): as another day's they would be made anew, and their pictures flash.
        let day = match (&self.state, self.shown) {
            (DayState::Cards, Some((_, day))) => day,
            _ => self.selected,
        };
        let key = format!("{day}|{}", self.filter.name());
        self.draw(Draw::Day(DayContent {
            key,
            body,
            places: places::day(),
        }));
    }

    pub(super) fn show_picker(&mut self) {
        if let Some(open) = &self.picker {
            let picker = self.drawn_picker(open);
            self.draw(Draw::Picker(Some(Box::new(picker))));
        }
    }

    fn drawn_picker(&self, open: &MonthPicker) -> Picker {
        let words = &self.words;
        let picker = &open.picker;
        let shows_days = picker.level == PickerLevel::Days;
        let titles = picker.titles.iter();
        let weekdays = picker.cells.iter().take(view::STRIP_COUNT);
        let cells = picker.cells.iter().map(|cell| {
            let is_dim = cell.dim;
            let has_release = || self.has_release(cell.day) || open.has_release(cell.day);
            ui::calendar_content::PickerCell {
                label: cell_label(picker.level, cell, words),
                opacity: if is_dim { DIM_OPACITY as f32 } else { 1.0 },
                today: cell.today,
                origin: picker.is_origin(cell),
                release: shows_days && !is_dim && has_release(),
            }
        });
        let look = places::picker();
        Picker {
            level: picker.level,
            focus: picker.focus,
            titles: titles
                .map(|title| title_label(*title, picker.shown, words))
                .collect(),
            decade: words.decade(picker.shown),
            today: words.label(Label::Today).to_owned(),
            weekdays: match shows_days {
                true => weekdays
                    .map(|cell| words.date(DateText::Weekday, cell.day))
                    .collect(),
                false => Vec::new(),
            },
            cells: cells.collect(),
            release_ink: self.release_ink,
            metrics: look.metrics,
            left: look.left,
            top: look.top,
            radius: look.radius,
            divider: look.divider,
            shadow: look.shadow,
            scrim: look.scrim,
            origin_opacity: look.origin_opacity,
        }
    }

    /// What a screen reader says of the picker's focus.
    pub(super) fn picker_focus_name(&self, open: &MonthPicker) -> String {
        let (picker, words) = (&open.picker, &self.words);
        match picker.focus {
            PickerFocus::Title(index) => title_label(picker.titles[index], picker.shown, words),
            PickerFocus::Cell(index) => {
                let cell = picker.cells.get(index);
                cell.map(|cell| cell_label(picker.level, cell, words))
                    .unwrap_or_default()
            }
            PickerFocus::Today => words.label(Label::Today).to_owned(),
        }
    }
}

fn title_label(title: Title, shown: i32, words: &Words) -> String {
    match title {
        Title::Month => words.date(DateText::FullMonth, shown),
        Title::Year => civil(shown).year.to_string(),
    }
}

fn cell_label(level: PickerLevel, cell: &PickerCell, words: &Words) -> String {
    match level {
        PickerLevel::Days => civil(cell.day).day.to_string(),
        PickerLevel::Months => words.date(DateText::ShortMonth, cell.day),
        PickerLevel::Years => civil(cell.day).year.to_string(),
    }
}

fn release(card: &Card, words: &Words) -> Release {
    let caption = card.caption(&words.clock);
    Release {
        id: card.id().to_owned(),
        title: card.title().to_owned(),
        name: card.name(&caption),
        caption,
        art: art(card),
    }
}

/// The pictures go by their addresses.
fn art(card: &Card) -> CardArt {
    let Some(art) = card.chosen() else {
        return CardArt::None;
    };
    let key = art.address.url().to_owned();
    match art.kind {
        ArtKind::Still | ArtKind::Wide => CardArt::Cover(key),
        ArtKind::Poster => CardArt::Poster(key),
        ArtKind::Logo => CardArt::Title {
            logo: Some(key),
            background: art.poster.as_ref().map(|poster| poster.url().to_owned()),
        },
    }
}
