//! What a page of rows with a hero shows and tells its host, without a call of Windows: `win/landing.rs` draws it, and the
//! page's logic (native/bale-app) makes it.

use crate::access::InRow;
use crate::card::{BadgeStyle, Face};
use crate::card_art::CardArt;
use crate::card_press::CardPress;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shape {
    #[default]
    Poster,
    Wide,
}

/// A score box on the metadata line (ui-pages.md B.1 "Ratings on the metadata line").
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rating {
    pub text: String,
    /// The source's longest score: the box is never narrower than it with its padding.
    pub sample: Option<String>,
    pub fill: u32,
    pub ink: u32,
    /// The ink at the score's right end (a two-tone score); `ink` when plain.
    pub ink_to: u32,
    pub outline: u32,
}

/// What the hero shows for a card.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hero {
    /// In the logo slot when there is no logo, or it could not be had.
    pub title: String,
    /// The title's second part, on a smaller line under it; empty if none.
    pub subtitle: String,
    /// The host's keys for the logo and the backdrop.
    pub logo: Option<String>,
    pub backdrop: Option<String>,
    /// The metadata line's text, then with one genre fewer each, down to the first: the line drops the second score,
    /// then genres, before it cuts its text.
    pub metadata: Vec<String>,
    pub ratings: Vec<Rating>,
    pub synopsis: String,
    pub details: String,
    /// The details line's credit ("Starring …"), its first part when not empty: it gives way to the playback parts.
    pub credit: String,
    /// A failed action's message, the details line's last part in Destructive (Request Detail, ui-pages B.2 item 11);
    /// empty if none.
    pub alert: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Card {
    /// The host's id, given back when the card is activated.
    pub id: String,
    /// What a screen reader says.
    pub name: String,
    pub face: Face,
    pub art: CardArt,
    /// The row's Explore all end card.
    pub explore: bool,
    pub hero: Hero,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub column: usize,
    pub slot: usize,
    pub title: String,
    pub shape: Shape,
    pub cards: Vec<Card>,
    /// The badges' look on this row's cards when it differs from the page's (wide cards measure their own).
    pub badges: Option<BadgeStyle>,
}

impl Row {
    /// For a screen reader: which card of the row it is.
    pub fn in_row(&self, column: usize) -> InRow {
        InRow {
            row: self.title.clone(),
            index: column,
            count: self.cards.len(),
        }
    }
}

/// What the page shows besides rows.
#[derive(Clone, Debug, PartialEq)]
pub enum State {
    /// The first load is on its way: the skeleton.
    Loading,
    Content,
    /// No rows: a heading, its hint and a button (Refresh) centred on the screen.
    Empty {
        heading: String,
        hint: String,
        button: Option<String>,
    },
    /// The rows could not be loaded: the message and its button (Retry).
    Error {
        message: String,
        button: String,
    },
}

/// What the page tells its host.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Activate {
        row: usize,
        column: usize,
        id: String,
    },
    /// The pictures wanted now, nearest first; any other the host holds for this page can go.
    WantPictures(Vec<String>),
    /// Focus moved to a card, or (`row` none) to the state's button.
    Focus {
        row: Option<usize>,
        column: usize,
        name: String,
        /// Of a card, for a screen reader.
        in_row: Option<InRow>,
    },
    /// The hero settled on a card: the host may add what it knows more of it (ratings, the credit).
    Hero {
        row: usize,
        column: usize,
        id: String,
    },
    /// The empty or error state's button.
    Button,
    /// Select or Menu on the card with focus, for a page that times them itself. It has no [`Activate`](Self::Activate).
    Press(CardPress),
}
