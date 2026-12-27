//! What the host and the pages tell each other, as JSON. One vocabulary for all pages: each uses its part of it.

use bale_core::card_overlay::CardOverlayPreferencesData;
use bale_core::catalog::edits::{Flags, Restore};
use bale_core::catalog::wire::Date;
use bale_core::grid_calls::Filter;
use serde::{Deserialize, Serialize};

use crate::grid_page::source::Source;
use crate::number::Grouping;
use crate::{grid_page, person_page};

/// Which page to make, and what it starts with.
#[derive(Debug, Deserialize)]
#[serde(tag = "page", rename_all = "snake_case")]
pub enum Start {
    Grid(grid_page::Start),
    Person(person_page::Start),
    Search,
}

/// How a page goes on screen.
#[derive(Clone, Debug, Deserialize)]
pub struct Attach {
    /// False: the page belongs to a viewer who has left, and shows nothing.
    pub current: bool,
    #[serde(flatten)]
    pub look: Look,
    #[serde(default)]
    pub thousands: Grouping,
    /// The day it is where the viewer is.
    pub today: Date,
    /// Settings › General › Show Audiobooks.
    pub audiobooks: bool,
}

/// What is drawn and offered besides the server's answers. It can change while the page is open.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Look {
    /// The profile's card badges; None: not known yet.
    pub badges: Option<CardOverlayPreferencesData>,
    /// The rating sources the server shows, which are the ones to sort by.
    #[serde(default)]
    pub ratings: Vec<String>,
}

/// What happened at the host while the page is on screen.
#[derive(Debug, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Told {
    Look(Box<Look>),
    /// A row of the menu was chosen.
    MenuChosen {
        row: usize,
    },
    MenuBack,
    /// Left in a menu whose title leads back.
    MenuLeft,
    /// The menu can't be shown.
    MenuFailed,
    /// The card menu set a title's flags, before the server has answered.
    Flags(Flags),
    /// The server refused the last flags of a title.
    Restore(Restore),
    /// The text of the page's field is this now.
    Query {
        text: String,
    },
    /// The page's field got focus.
    Field,
    /// Focus is to be where it was on the page.
    RestoreFocus,
    /// For You's saved list was picked again while it is on screen.
    Reenter {
        fallback: bool,
    },
}

/// What the host does for a page.
#[derive(Debug, PartialEq, Serialize)]
#[serde(tag = "request", rename_all = "snake_case")]
pub enum Request {
    /// The page's name for a screen reader.
    Page { title: String },
    /// Open a title's page.
    Title {
        content_id: String,
        kind: String,
        /// The library it opens in.
        library: Option<String>,
    },
    /// Open a person's page.
    Person { person_id: String },
    /// Open a grid page.
    Grid { source: Source },
    /// Show a menu, or another one in its place.
    ShowMenu(Menu),
    /// The open menu's rows have changed; focus stays.
    UpdateMenu { rows: Vec<MenuRow> },
    /// Hide the menu and take focus back.
    CloseMenu,
    /// Keep the library's choices.
    SaveFilter { filter: Filter },
    /// Keep the library's choices from now on, or forget them.
    Preserve { on: bool, filter: Filter },
    /// The cards' names for a screen reader.
    Names { names: Vec<String>, append: bool },
    /// What has focus: a card, or something else by its name.
    Focused { index: Option<usize>, name: String },
    /// What is in the page's field, and its hint while it is empty.
    Field { text: String, placeholder: String },
    /// Focus on the field. That alone doesn't open the keyboard.
    FocusField,
    /// Focus on what the page draws.
    FocusPage,
    /// Show a long text over the page. The host closes it on Back, and focus comes back.
    Reader {
        title: String,
        facts: Option<String>,
        text: String,
    },
}

/// A menu as the host shows it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Menu {
    pub title: &'static str,
    pub rows: Vec<MenuRow>,
    /// The row that takes focus.
    pub focus: usize,
    /// It was reached from another menu: its title leads back.
    pub drill_in: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct MenuRow {
    pub title: String,
    pub value: Option<String>,
    pub selected: bool,
    /// There is nothing for it to do.
    pub muted: bool,
    /// It opens another menu.
    pub drill_in: bool,
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;

    /// The .NET tests hold the host to the same samples (AppPageTests).
    #[test]
    fn what_the_host_says_is_understood() {
        #[derive(Deserialize)]
        struct Samples {
            attach: Attach,
            starts: Vec<Start>,
            told: Vec<Value>,
        }
        let samples = include_str!("../tests/data/host.json");
        let Samples {
            attach,
            starts,
            told,
        } = serde_json::from_str(samples).unwrap();

        assert!(attach.current && attach.look.badges.is_none());
        assert_eq!(attach.look.ratings, ["imdb", "rt_critic"]);
        assert_eq!(attach.thousands.count(12_345_678), "1,23,45,678");
        assert_eq!(
            attach.today,
            serde_json::from_str("\"2026-12-26\"").unwrap()
        );
        assert!(attach.audiobooks);

        let [
            Start::Grid(library),
            Start::Grid(history),
            Start::Person(person),
            Start::Search,
        ] = &starts[..]
        else {
            panic!("other pages");
        };
        assert_eq!(
            (library.viewer.as_str(), library.preserve),
            ("profile", true)
        );
        assert_eq!(library.filter.as_deref(), Some(r#"{"sort":"title"}"#));
        assert_eq!((history.viewer.as_str(), history.preserve), ("", false));
        assert_eq!(history.filter, None);
        assert_eq!(person.person_id, "9");

        let told = told.into_iter().map(serde_json::from_value);
        let [
            Ok(Told::Flags(flags)),
            Ok(Told::Restore(restore)),
            Ok(Told::MenuBack),
            Ok(Told::Query { text }),
            Ok(Told::Field),
            Ok(Told::RestoreFocus),
        ] = &told.collect::<Vec<_>>()[..]
        else {
            panic!("other events");
        };
        assert_eq!(flags.content_id, "title");
        assert!(flags.in_watchlist && !flags.favorite && flags.played && !flags.clear_progress);
        assert_eq!(restore.content_id, "title");
        assert_eq!(text, "a film ");
    }
}
