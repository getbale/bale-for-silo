//! What a grid page is told and what it wants done.

use bale_core::api::ApiError;
use bale_core::card_overlay::CardOverlayPreferencesData;
use bale_core::catalog::address::Address;
use bale_core::catalog::edits::{Flags, Restore};
use bale_core::catalog::grid_list::{Ask, Read};
use bale_core::grid_calls::{Cards, FacetArguments, Facets, Filter};
use serde::{Deserialize, Serialize};
use ui::grid_content::{self, Header, Item, More, State};

use super::cards::Drawn;
use super::menu;
use super::source::Source;
use crate::number::Grouping;

/// What is drawn and offered besides the server's answers. It can change while the page is open.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Look {
    /// The profile's card badges; None: not known yet.
    pub badges: Option<CardOverlayPreferencesData>,
    /// The rating sources the server shows, which are the ones to sort by.
    #[serde(default)]
    pub ratings: Vec<String>,
}

/// How the page goes on screen.
#[derive(Clone, Debug, Deserialize)]
pub struct Attach {
    /// False: the page belongs to a viewer who has left, and shows nothing.
    pub current: bool,
    #[serde(flatten)]
    pub look: Look,
    #[serde(default)]
    pub thousands: Grouping,
}

#[derive(Debug)]
pub enum Event {
    /// The page goes on screen, for the first time or again. `scale`: physical pixels to an epx.
    Open {
        attach: Attach,
        scale: f32,
    },
    /// It left the screen. Its cards stay.
    Close,
    /// From the drawn page. `line`: the resting line of the focused card.
    Drawn {
        event: grid_content::Event,
        line: usize,
    },
    /// The answer to [`Step::Read`].
    Read {
        serial: u64,
        generation: i32,
        answer: Result<Read, ApiError>,
    },
    /// The answer to [`Step::ReadFacets`]; None when it failed.
    Facets {
        ticket: u64,
        facets: Option<Facets>,
    },
    /// The time of [`Step::Rest`] is over.
    Rested {
        ticket: u64,
    },
    /// The host's keyboard focus came to the page or left it.
    HostFocus(bool),
    Told(Told),
}

/// From the host, as JSON.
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
    /// For You's saved list was picked again while it is on screen.
    Reenter {
        fallback: bool,
    },
}

#[derive(Debug)]
pub enum Step {
    Draw(Draw),
    /// Read these cards on a worker, and answer with [`Event::Read`].
    Read {
        serial: u64,
        cards: Cards,
        ask: Ask,
    },
    ReadFacets {
        ticket: u64,
        arguments: FacetArguments,
    },
    /// Get these pictures for the drawn page; None: there is none.
    Pictures(Vec<(String, Option<Address>)>),
    /// Answer with [`Event::Rested`] in 150 ms (behavior-spec TM-5). It replaces the one before.
    Rest {
        ticket: u64,
    },
    Ask(Request),
}

/// A change of the drawn page (`ui::win::grid::GridView`).
#[derive(Debug, PartialEq)]
pub enum Draw {
    Header(Header),
    State(State),
    /// The button under the message, or none.
    Action(Option<&'static str>),
    More(More),
    Items {
        drawn: Drawn,
        /// They follow the ones on screen.
        append: bool,
        /// The card with focus, and its line.
        focus: Option<(usize, usize)>,
    },
    /// One card anew in its place.
    Card {
        index: usize,
        item: Item,
    },
    FocusItem(usize),
    FocusControl(usize),
}

/// What the host does for the page. It gets it as JSON.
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
    /// Open another grid page.
    Grid { source: Source },
    /// Read a title's page ahead (behavior-spec PM-Grid-4).
    Preload {
        content_id: String,
        library: Option<String>,
    },
    /// Show a menu, or another one in its place.
    ShowMenu(menu::Shown),
    /// The open menu's rows have changed; focus stays.
    UpdateMenu { rows: Vec<menu::Row> },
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
}
