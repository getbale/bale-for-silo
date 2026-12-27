//! What the host and the pages tell each other, as JSON. One vocabulary for all pages: each uses its part of it.

use bale_core::card_overlay::CardOverlayPreferencesData;
use bale_core::catalog::edits::{Flags, Restore};
use bale_core::catalog::wire::Date;
use bale_core::grid_calls::Filter;
use serde::{Deserialize, Serialize};

use crate::grid_page::source::Source;
use crate::number::Grouping;
use crate::{grid_page, person_page, request_title_page, requests_page};

/// Which page to make, and what it starts with.
#[derive(Debug, Deserialize)]
#[serde(tag = "page", rename_all = "snake_case")]
pub enum Start {
    Grid(grid_page::Start),
    Person(person_page::Start),
    Requests(requests_page::Start),
    RequestTitle(request_title_page::Start),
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
    /// The answer to [`Request::WaitForWrites`].
    WritesSettled {
        ticket: u64,
    },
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
    /// The page was picked again in the shell while it is on screen, and gets focus with it.
    Reenter {
        /// For You's saved list stands in for another one.
        #[serde(default)]
        fallback: bool,
    },
    /// The answers to [`Request::Question`]. The page has focus again by then.
    Confirmed,
    /// Not confirmed, or left with Back.
    Dismissed,
    /// The answer to [`Request::Logo`]; None: the title has no logo, or it can't be had.
    Logo {
        content_id: String,
        url: Option<String>,
    },
    /// The answer to [`Request::Day`]; None: `time` can't be read.
    Day {
        time: String,
        day: Option<String>,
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
        /// Its type, by which the page is laid out while it loads; None: not known.
        kind: Option<String>,
        /// The library it opens in.
        library: Option<String>,
    },
    /// Open the page of a title that can be requested.
    RequestTitle {
        #[serde(rename = "type")]
        media_type: String,
        tmdb_id: i64,
    },
    /// Open a grid page.
    Grid { source: Source },
    /// Read a title's page ahead (behavior-spec PM-Grid-4).
    Preload {
        content_id: String,
        library: Option<String>,
    },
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
    /// Answer with [`Told::WritesSettled`] once the flags set on a title's page are saved.
    WaitForWrites { ticket: u64 },
    /// The cards' names for a screen reader.
    Names { names: Vec<String>, append: bool },
    /// What has focus: a card, or something else by its name.
    Focused { index: Option<usize>, name: String },
    /// Show a long text over the page. The host closes it on Back, and focus comes back.
    Reader {
        title: String,
        facts: Option<String>,
        text: String,
    },
    /// Say something that needs no answer.
    Toast { text: String, kind: ToastKind },
    /// Ask before something that can't be undone. The host closes the question on an answer, gives focus back, and tells
    /// [`Told::Confirmed`] or [`Told::Dismissed`].
    Question {
        title: String,
        text: String,
        /// The button that does it.
        confirm: &'static str,
        /// The button that doesn't, as Back.
        other: &'static str,
        /// The button that comes first and has focus.
        first: Button,
    },
    /// Give the page focus, wherever it is now.
    TakeFocus,
    /// Nothing on the page takes focus: what is above it does, as after Up from its top.
    FocusAbove,
    /// Answer with [`Told::Day`]: the day of a moment, as the viewer's language and time zone have it.
    Day { time: String },
    /// Answer with [`Told::Logo`]: a library title's, whose facts the host keeps for a while.
    Logo { content_id: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ToastKind {
    Info,
    /// Something the viewer asked for is done.
    Done,
}

/// Of a [`Request::Question`].
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Button {
    Confirm,
    Other,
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
            Start::Requests(requests),
            Start::RequestTitle(title),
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
        assert_eq!((requests.viewer, requests.is_sample), (3, false));
        assert_eq!(
            (title.viewer, title.media_type.as_str(), title.tmdb_id),
            (3, "movie", 7)
        );

        let told = told.into_iter().map(serde_json::from_value);
        let [
            Ok(Told::Flags(flags)),
            Ok(Told::Restore(restore)),
            Ok(Told::MenuBack),
            Ok(Told::Reenter { fallback: true }),
            Ok(Told::Reenter { fallback: false }),
            Ok(Told::Confirmed),
            Ok(Told::Dismissed),
            Ok(Told::Logo {
                content_id,
                url: Some(url),
            }),
            Ok(Told::Logo { url: None, .. }),
            Ok(Told::Day {
                time,
                day: Some(day),
            }),
            Ok(Told::Day { day: None, .. }),
        ] = &told.collect::<Vec<_>>()[..]
        else {
            panic!("other events");
        };
        assert_eq!(flags.content_id, "title");
        assert!(flags.in_watchlist && !flags.favorite && flags.played && !flags.clear_progress);
        assert_eq!(restore.content_id, "title");
        assert_eq!(
            (content_id.as_str(), url.as_str()),
            ("title", "https://art.example/logo.png")
        );
        assert_eq!(
            (time.as_str(), day.as_str()),
            ("2026-11-02T03:00:00Z", "Nov 2")
        );
    }
}
