//! "…" and its selectors (ui-pages.md B.1): Audio, Subtitles, Edition and Version, each a menu of its own that Back and Left
//! leave for its row of "…", then what the page itself does.

use std::borrow::Cow;

use bale_core::catalog::title::Flag;
use bale_core::formatting::options::{SelectorKind, SelectorOption};
use bale_core::title_page::{self, MoreAction, MoreRow};

use super::TitlePage;
use crate::host::{Menu, MenuRow, Request};

/// The menu on screen, with what its rows do.
pub enum OpenMenu {
    More(Vec<MoreRow>),
    Selector(SelectorKind, Vec<SelectorOption>),
}

impl TitlePage {
    /// `from`: the selector the viewer comes back from, whose row gets focus.
    pub(super) fn show_more(&mut self, from: Option<SelectorKind>) {
        let more = self.title.more();
        if more.rows.is_empty() {
            if self.menu.is_some() {
                self.close_menu();
            }
            return;
        }
        let opens = |row: &MoreRow| match row.action {
            MoreAction::Open { selector } => Some(selector),
            _ => None,
        };
        let came_from = |row: &MoreRow| from.is_some() && opens(row) == from;
        let rows = more.rows.iter().map(|row| MenuRow {
            title: row.label.clone(),
            value: row.value.clone(),
            drill_in: opens(row).is_some(),
            ..MenuRow::default()
        });
        self.ask(Request::ShowMenu(Menu {
            title: Some(Cow::Borrowed("More")),
            rows: rows.collect(),
            focus: more.rows.iter().position(came_from).unwrap_or(0),
            divider_before: more.divider_before,
            button: self.more_button,
            ..Menu::default()
        }));
        self.menu = Some(OpenMenu::More(more.rows));
    }

    /// Only one with something to choose opens; else back to "…" on its row.
    fn open_selector(&mut self, kind: SelectorKind, label: String) {
        let Some(options) = self.title.menu(kind) else {
            return self.show_more(Some(kind));
        };
        let rows = options.iter().map(|option| MenuRow {
            title: option.title.clone(),
            value: Some(option.detail.clone()),
            selected: option.is_selected,
            disabled: !option.is_enabled,
            ..MenuRow::default()
        });
        self.ask(Request::ShowMenu(Menu {
            title: Some(Cow::Owned(label)),
            rows: rows.collect(),
            focus: first_focus(&options),
            drill_in: true,
            button: self.more_button,
            ..Menu::default()
        }));
        self.menu = Some(OpenMenu::Selector(kind, options));
    }

    pub(super) fn choose_row(&mut self, index: usize) {
        match self.menu.take() {
            Some(OpenMenu::More(mut rows)) if index < rows.len() => {
                let MoreRow { action, label, .. } = rows.swap_remove(index);
                if let MoreAction::Open { selector } = action {
                    self.open_selector(selector, label);
                } else {
                    self.close_menu();
                    self.run(action);
                }
            }
            // The pick applies at once; audio and subtitles are saved.
            Some(OpenMenu::Selector(kind, options)) if index < options.len() => {
                self.close_menu();
                #[cfg(any(test, feature = "debug-probes"))]
                if matches!(kind, SelectorKind::Audio | SelectorKind::Subtitles) {
                    self.debug.track_picks += 1;
                }
                self.tell(title_page::Event::Pick(options[index].pick(kind)));
            }
            menu => self.menu = menu,
        }
    }

    fn run(&mut self, action: MoreAction) {
        use title_page::Event;
        match action {
            MoreAction::ShowSeriesInfo => self.tell(Event::Info),
            MoreAction::ToggleFavorite => self.tell(Event::Toggle {
                flag: Flag::Favorite,
            }),
            MoreAction::ToggleWatched => self.tell(Event::Toggle {
                flag: Flag::Watched,
            }),
            MoreAction::ToggleSeasonWatched => self.tell(Event::ToggleSeason),
            MoreAction::GoToSeason { series_id, season } => self.ask(Request::Episode {
                series_id,
                season,
                episode_id: None,
                library: self.start.library.clone(),
            }),
            MoreAction::GoToSeries { series_id } => self.ask(Request::Title {
                content_id: series_id,
                kind: Some("series".to_owned()),
                library: self.start.library.clone(),
            }),
            // `choose_row` opens it.
            MoreAction::Open { .. } => {}
        }
    }

    /// Back: from a selector to its row of "…", from there to the page.
    pub(super) fn leave_menu(&mut self) {
        match self.menu {
            Some(OpenMenu::Selector(kind, _)) => self.show_more(Some(kind)),
            Some(OpenMenu::More(_)) => self.close_menu(),
            None => {}
        }
    }

    /// Left goes back a level like Back, and does nothing on the first one (OV-4).
    pub(super) fn leave_selector(&mut self) {
        if let Some(OpenMenu::Selector(kind, _)) = self.menu {
            self.show_more(Some(kind));
        }
    }

    /// Focus is on "…" again.
    pub(super) fn close_menu(&mut self) {
        self.menu = None;
        self.ask(Request::CloseMenu);
    }
}

/// The selected row, else the first one that can be chosen.
pub(super) fn first_focus(options: &[SelectorOption]) -> usize {
    let mut rows = options.iter();
    let selected = rows.position(|option| option.is_selected && option.is_enabled);
    let first = || options.iter().position(|option| option.is_enabled);
    selected.or_else(first).unwrap_or(0)
}
