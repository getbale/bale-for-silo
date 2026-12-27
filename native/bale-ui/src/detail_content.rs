//! What a title's page shows and tells its host, without a call of Windows: `win/detail.rs` draws it, and the page's logic
//! (native/bale-app) makes it. Its actions and sections are in `detail_page.rs`.

use crate::card::BadgeStyle;
use crate::card_press::CardPress;
use crate::detail_event::Subject;
use crate::detail_loading::LoadingShape;
use crate::detail_page::{ActionItem, Section};
use crate::landing_content::Hero;

/// Everything the page shows of a title.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Page {
    pub hero: Hero,
    pub actions: Vec<ActionItem>,
    pub sections: Vec<Section>,
    pub badges: Option<BadgeStyle>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    /// The skeleton, in the shape the host expects.
    Loading(LoadingShape),
    Content,
    Error {
        message: String,
        button: String,
    },
}

/// What the page tells its host.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// An action was chosen (its index and kind).
    Action { index: usize, kind: &'static str },
    /// A card was chosen.
    Card(Subject),
    /// Select on the synopsis: the host opens its reader (PM-Movie-2).
    Synopsis,
    /// The pictures wanted now, nearest first.
    WantPictures(Vec<String>),
    /// Focus moved.
    Focus(Subject),
    /// The error's button.
    Button,
    /// Select on a season tab.
    Tab(Subject),
    /// A new press Left (-1) or Right (1) at that end of a row with season tabs.
    Edge(i32),
    /// Select or Menu on a card, as it is pressed: only for a page that times them itself.
    Press(CardPress),
}
