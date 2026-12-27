//! The three views of the calendar, and their menu (TvCalendarScreen's FilterBar).

use bale_core::calendar_locale::Label;

use super::words::Words;
use crate::host::{Menu, MenuRow};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    Following,
    Trending,
    All,
}

impl Filter {
    /// In the menu's order.
    pub const EVERY: [Self; 3] = [Self::Following, Self::Trending, Self::All];

    /// What was kept of the last choice; "everything" is what it was called once.
    pub fn from_setting(value: Option<&str>) -> Self {
        match value.map(|value| value.trim().to_lowercase()).as_deref() {
            Some("trending") => Self::Trending,
            Some("all" | "everything") => Self::All,
            _ => Self::Following,
        }
    }

    /// The server's name of it, which is also what is kept.
    pub fn name(self) -> &'static str {
        match self {
            Self::Following => "following",
            Self::Trending => "trending",
            Self::All => "all",
        }
    }

    pub fn label(self, words: &Words) -> &'static str {
        words.label(match self {
            Self::Following => Label::Following,
            Self::Trending => Label::Trending,
            Self::All => Label::All,
        })
    }

    /// The menu under the filter button, with focus on this one.
    pub fn menu(self, words: &Words, button: [f32; 4]) -> Menu {
        let rows = Self::EVERY.into_iter().map(|filter| MenuRow {
            title: filter.label(words).to_owned(),
            selected: filter == self,
            ..MenuRow::default()
        });
        Menu {
            title: None,
            rows: rows.collect(),
            focus: Self::EVERY
                .iter()
                .position(|filter| *filter == self)
                .unwrap_or_default(),
            drill_in: false,
            anchor: Some(button),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kept_choice_is_one_of_the_three() {
        for (kept, filter) in [
            (None, Filter::Following),
            (Some("following"), Filter::Following),
            (Some("everything"), Filter::All),
            (Some("all"), Filter::All),
            (Some(" Trending "), Filter::Trending),
            (Some("unknown"), Filter::Following),
        ] {
            assert_eq!(Filter::from_setting(kept), filter, "{kept:?}");
            assert_eq!(Filter::from_setting(Some(filter.name())), filter);
        }
    }
}
