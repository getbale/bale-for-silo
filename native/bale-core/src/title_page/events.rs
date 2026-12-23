//! What a title's page is told, and the steps it answers with. Both are JSON.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::focus::{CardSpot, Spot};
use crate::catalog::title_json::SectionKind;
use crate::dotnet::trim_lower;

/// Cards, buttons and seasons are named by what they are: a place would be one of the drawing on screen, which may be older
/// than what the page has now.
#[derive(Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Event {
    /// The page is shown for the first time, or the viewer chose Retry.
    Open {
        id: String,
        /// The type of the card that opened it.
        kind: Option<String>,
    },
    /// A read has its answer. What it brings besides its page is in `facts`.
    Answer {
        ask: u32,
        #[serde(default)]
        facts: Value,
    },
    Failed {
        ask: u32,
        not_found: bool,
        /// What the page can say about it.
        message: String,
    },
    Focus(FocusMoved),
    /// Focus has rested on a season's tab for TM-10's time. A tab is its season's number.
    Rested {
        tab: i64,
    },
    /// Select on a season's tab.
    Chosen {
        tab: i64,
    },
    /// A press at an end of the loaded episodes.
    Edge {
        side: Side,
    },
    /// "Show Series Info".
    Info,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Left,
    Right,
}

/// Where focus is now: on a card, a button, a tab or the synopsis. On none of them while the page shows its error.
#[derive(Deserialize)]
pub struct FocusMoved {
    row: Option<SectionKind>,
    #[serde(default)]
    item: String,
    #[serde(default)]
    column: usize,
    #[serde(default)]
    slot: usize,
    action: Option<String>,
    tab: Option<i64>,
    #[serde(default)]
    synopsis: bool,
}

impl From<FocusMoved> for Option<Spot> {
    fn from(moved: FocusMoved) -> Self {
        let FocusMoved {
            row,
            item,
            column,
            slot,
            action,
            tab,
            synopsis,
        } = moved;
        let card = row.map(|row| {
            Spot::Card(CardSpot {
                row,
                item,
                column,
                slot,
            })
        });
        card.or(action.map(Spot::Action))
            .or(tab.map(Spot::Tab))
            .or(synopsis.then_some(Spot::Synopsis))
    }
}

/// What C# does, in this order.
#[derive(Debug, Serialize)]
#[serde(tag = "step", rename_all = "snake_case")]
pub enum Step {
    Read {
        ask: u32,
        #[serde(flatten)]
        read: Read,
    },
    /// The title just brought is in use. C# keeps its own record of these titles and of no others.
    Keep { titles: Vec<String> },
    /// The page's shape while it loads, or its error with Retry.
    State {
        #[serde(skip_serializing_if = "Option::is_none")]
        loading: Option<Loading>,
        #[serde(skip_serializing_if = "Option::is_none")]
        error: Option<String>,
    },
    /// At most one, and the last step.
    Draw { what: Extent },
}

/// A part of the page, and how it is read.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "what", rename_all = "snake_case")]
pub enum Read {
    /// The title that was opened, or the series that takes its place.
    Title {
        id: String,
    },
    /// The own title of the episode Play plays.
    Episode {
        id: String,
    },
    Seasons {
        id: String,
    },
    Episodes {
        id: String,
        season: i64,
    },
    Similar {
        id: String,
    },
    Collections {
        id: String,
        #[serde(rename = "type")]
        kind: String,
    },
    /// The settings that say what an episode's card may show.
    Art,
}

/// How much of the page is drawn. `Top` is the hero and the buttons: a full drawing ends a running slide.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Extent {
    Top,
    All,
}

/// The shape of the page while its title isn't here.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Loading {
    Series,
    Movie,
    /// Nothing says what the title is.
    #[default]
    None,
}

impl Loading {
    pub fn of(kind: Option<&str>) -> Self {
        match trim_lower(kind).as_deref() {
            None => Self::None,
            Some("series" | "season" | "episode") => Self::Series,
            Some(_) => Self::Movie,
        }
    }
}
