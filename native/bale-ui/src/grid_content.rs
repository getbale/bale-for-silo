//! What a grid page shows and tells its host, without a call of Windows: `win/grid.rs` draws it, and the page's logic
//! (native/bale-app) makes it.

use crate::card::Face;
use crate::icon::Glyph;

/// One card of the grid.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Item {
    /// The host's id, given back when the card is activated.
    pub id: String,
    pub face: Face,
    /// The host's key for the card's picture, if it has one.
    pub picture: Option<String>,
    /// What a screen reader says for the card.
    pub name: String,
    /// The card's shelf, an index into the page's sections (0 when it has none).
    pub section: usize,
}

/// A control on the title line (ui-pages.md B.2 item 1): a B.4 selector pill.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Control {
    pub label: String,
    /// A second, quieter part of the label (a sort's direction).
    pub detail: Option<String>,
    pub glyph: Option<Glyph>,
    /// A count in a dark badge after the label (active filters).
    pub badge: Option<String>,
    /// Selected (a chosen media kind, active filters): the brighter fill and label.
    pub active: bool,
    /// What a screen reader says.
    pub name: String,
}

/// What the page shows around its title.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Header {
    /// After the title ("24 items").
    pub count: Option<String>,
    /// A note in the gap over the title line (a saved list shown in place of recommendations).
    pub caption: Option<String>,
    pub controls: Vec<Control>,
    /// Library Browse's A–Z column (PM-Grid-3), when the page has one.
    pub letters: Option<Letters>,
    /// Search (ui-pages.md B.2 item 5): the title line is the search line, under the top bar, and its left part, this
    /// wide in epx, is the host's field; no title, the count after the field when it fits.
    pub field: Option<f32>,
}

/// The A–Z column of a header: the "Jump to letter" control that opens it, and the chosen entry (0 All, 1 #, then
/// A–Z).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Letters {
    pub jump: Option<usize>,
    pub chosen: usize,
}

/// What the page shows besides cards.
#[derive(Clone, Debug, PartialEq)]
pub enum State {
    /// The first page is on its way: the skeleton.
    Loading,
    /// The items.
    Content,
    /// No items: a heading and its hint centred on the screen.
    Empty { heading: String, hint: String },
    /// The items could not be loaded: the message, and Retry.
    Error { message: String },
}

/// The next page's state, under the last row.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum More {
    #[default]
    Idle,
    Loading,
    /// It failed: "Couldn't load more" and Retry under the last row.
    Failed,
}

/// What the page tells its host.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// A card was activated.
    Activate { index: usize, id: String },
    /// The pictures wanted now, nearest first; any other the host holds for this page can go.
    WantPictures(Vec<String>),
    /// Focus moved: a card (`index`), or a Retry button (`None`); `last_visible` is the last card on screen at rest.
    Focus {
        index: Option<usize>,
        last_visible: Option<usize>,
        name: String,
    },
    /// Focus is near the last loaded row: time for the next page.
    NearEnd {
        index: usize,
        last_visible: Option<usize>,
    },
    /// Retry the first page.
    Retry,
    /// Retry the next page.
    RetryMore,
    /// A header control was activated.
    Control { index: usize },
    /// Focus moved to a header control.
    ControlFocus { index: usize, name: String },
    /// The button under the message other than Retry (Clear filters) was activated.
    Action,
    /// An A–Z entry was picked (0 All, 1 #, then A–Z); `from_card`: the column was opened from a card.
    Letter { entry: usize, from_card: bool },
    /// A person's bio was activated: the host opens it in full.
    Above,
    /// Focus moved to a person's bio.
    AboveFocus { name: String },
    /// A person of Search's People rail was activated.
    Person { index: usize },
    /// Focus moved to a person of Search's People rail.
    PersonFocus { index: usize, name: String },
}
