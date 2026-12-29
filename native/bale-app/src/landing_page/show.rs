//! What a landing looks like: its rows, that it has none, or that they could not be read.

use std::sync::Arc;

use bale_core::api::ApiError;
use bale_core::catalog::landing::Landing;
use ui::landing_content::State;

use super::{Feed, LandingPage, Shown};
use crate::failure_text::failure_text;
use crate::host::Request;
use crate::landing_cards::Draw;
use crate::landing_rows::drawn_rows;

/// TvLibraryDetailScreen.kt: some of a library's rows could not be read to their end.
const INCOMPLETE: &str =
    "Some shelves could not be fully loaded for this media type. Retry or open Browse.";

impl LandingPage {
    /// The rows of an answer or of an edit, or that there are none.
    pub(super) fn show(&mut self, is_incomplete: bool) {
        if !self.has_rows() {
            // TvLibraryDetailScreen.kt.RecommendedTab: that isn't an empty library.
            if is_incomplete && matches!(self.feed, Feed::Library { .. }) {
                self.show_error(INCOMPLETE.to_owned());
            } else {
                self.show_empty();
            }
            return;
        }
        self.show_rows();
    }

    /// A library that is partly filled stays usable, with a warning under its rows.
    pub(super) fn warn_of(&mut self, is_incomplete: bool) {
        if matches!(self.feed, Feed::Library { .. }) {
            let is_warned = is_incomplete && self.has_rows();
            self.warn(is_warned.then(|| INCOMPLETE.to_owned()));
        }
    }

    /// Rows that are there stay, a library's with the warning.
    pub(super) fn show_failure(&mut self, error: &ApiError) {
        let message = failure_text(error, "Couldn't load this page.");
        if !self.has_rows() {
            self.show_error(message);
        } else if matches!(self.feed, Feed::Library { .. }) {
            self.warn(Some(message));
        }
    }

    /// Every row on the card it was left on, and focus on the page's; nothing when they are drawn already.
    pub(super) fn show_rows(&mut self) {
        let Some(landing) = self.landing().cloned() else {
            return;
        };
        self.shown = Shown::Rows;
        let badges = self.look.badges.clone();
        let is_drawn =
            |(drawn, with): &(Arc<Landing>, _)| Arc::ptr_eq(drawn, &landing) && *with == badges;
        if self.drawn.as_ref().is_some_and(is_drawn) {
            return;
        }
        // The drawn page settles its hero and asks for pictures with the rows, so it gets the places with them.
        let (rows, look) = drawn_rows(&landing.rows, badges.as_ref(), &self.places, self.scale);
        let target = self.target.as_ref();
        let focus = target.and_then(|target| landing.focus(target));
        let focus =
            focus.and_then(|at| Some((at.row.try_into().ok()?, at.column.try_into().ok()?)));
        self.draw(Draw::Rows {
            rows,
            badges: look,
            focus,
        });
        self.draw(Draw::State(State::Content));
        self.name_nothing();
        if self.is_home() {
            self.prepare_at_rest(landing.av1_title());
        }
        self.drawn = Some((landing, badges));
    }

    fn show_empty(&mut self) {
        let mut button = None;
        let (heading, hint) = match &self.feed {
            Feed::Home { .. } => {
                button = Some("Refresh".to_owned());
                (
                    "Nothing to watch yet".to_owned(),
                    "Add media to your libraries or start watching to see it here.",
                )
            }
            Feed::Library { title, .. } => (format!("{title} is empty."), ""),
            Feed::ForYou => {
                // TvRecommendationsScreen.kt: only a feed that was read and is empty chooses the Watchlist.
                self.ask(Request::OfferWatchlist);
                (
                    "No recommendations yet".to_owned(),
                    "Watch a few titles and check back.",
                )
            }
        };
        self.shown = Shown::Empty;
        self.show_state(State::Empty {
            heading,
            hint: hint.to_owned(),
            button,
        });
    }

    pub(super) fn show_error(&mut self, message: String) {
        self.shown = Shown::Failure;
        self.show_state(State::Error {
            message,
            button: "Retry".to_owned(),
        });
    }

    /// In place of rows: there is no card to come back to.
    fn show_state(&mut self, state: State) {
        self.target = None;
        self.drawn = None;
        self.draw(Draw::State(state));
        self.name_nothing();
    }

    /// A screen reader hears the focused card alone: the rows have no list of names.
    fn name_nothing(&mut self) {
        self.ask(Request::Names {
            names: Vec::new(),
            append: false,
            total: None,
        });
    }

    // ---- The warning

    pub(super) fn warn(&mut self, warning: Option<String>) {
        self.warning = warning;
        self.tell_warning();
    }

    /// Down reaches the warning's Retry from the last row alone.
    pub(super) fn tell_warning(&mut self) {
        let rows = self.rows().len();
        let is_on_last_row = self.focused.is_some_and(|(row, _)| row + 1 == rows);
        let warning = self.warning.clone().map(|text| (text, is_on_last_row));
        if self.told_warning != warning {
            self.told_warning.clone_from(&warning);
            let (text, can_reach) = warning.unzip();
            self.ask(Request::Warning {
                text,
                can_reach: can_reach.unwrap_or_default(),
            });
        }
    }
}
