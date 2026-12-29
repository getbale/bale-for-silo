//! What a grid page shows and tells its host, without a call of Windows: `win/grid.rs` draws it, and the page's logic
//! (native/bale-app) makes it.

use crate::card::Face;
use crate::card_press::CardPress;
use crate::icon::Glyph;

/// The heading over Search's round photos.
pub const PEOPLE: &str = "People";

/// The heading over Search's titles that aren't on the server.
pub const TO_REQUEST: &str = "Available to request";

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
    /// Search (ui-pages.md B.2 item 5): the title line is the search line, under the top bar, and starts with a text field;
    /// no title, the count after the field when it fits.
    pub field: Option<SearchField>,
}

/// The gap that Search's line leaves for the page's text field, which is drawn over it, and the button after it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SearchField {
    /// In epx.
    pub width: f32,
    pub clear: Clear,
}

/// The round button that empties Search's field.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Clear {
    /// There is nothing to clear.
    #[default]
    Hidden,
    Shown,
    Focused,
}

/// The A–Z column of a header: the "Jump to letter" control that opens it, and the chosen entry (0 All, 1 #, then
/// A–Z).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Letters {
    pub jump: Option<usize>,
    pub chosen: usize,
}

/// A person's page (ui-pages.md B.2 item 7): the info box over the first row, whose heading line is the page title and
/// the filter pills. An empty `name`: the profile is still on its way (the skeleton's circle and name).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Person {
    pub name: String,
    /// Up to two initials, shown in the round slot when there is no photo.
    pub initials: String,
    /// The host's key for the round photo.
    pub photo: Option<String>,
    /// "Born …" and the like, one line.
    pub birth: String,
    /// Two lines here; Select on them opens the whole bio (the host's reader). Empty: no focus stop.
    pub bio: String,
    /// "Actor · 12 titles in your library".
    pub details: String,
}

/// One person of Search's People rail (ui-pages.md B.2 item 5).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PersonItem {
    pub name: String,
    /// The host's key for the photo, if there is one.
    pub picture: Option<String>,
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
    /// A title of Search's rail of titles to request was activated.
    Request { index: usize, id: String },
    /// Focus moved to a title of that rail.
    RequestFocus { index: usize, name: String },
    /// Select or Menu on a card, as it is pressed: only for a page that times them itself.
    Press(CardPress),
}
