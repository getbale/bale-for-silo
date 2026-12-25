//! What a title's page is told, and the steps it answers with. Both are JSON.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::focus::{CardSpot, Spot};
use super::returns::Played;
use crate::catalog::title::Flag;
use crate::catalog::title_json::SectionKind;
use crate::dotnet::trim_lower;
use crate::title_choice::{Pick, TrackWrite, Viewer};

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
        /// The season a series opens on, whichever its play target is in.
        season: Option<i64>,
        /// The episode of that season.
        episode: Option<String>,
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
    /// The viewer pressed a direction.
    Key,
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
    /// Select on a card that stands for several missing episodes: they get a card each.
    Unfold {
        item: String,
    },
    /// "Show Series Info".
    Info,
    /// A button or a "…" row of the title's.
    Toggle {
        flag: Flag,
    },
    /// "Mark Season 2 Watched", for the shown season.
    ToggleSeason,
    /// What Auto goes by is known, or is something else now. Told before the page opens too.
    Viewer(Box<Viewer>),
    /// A row of the open selector. With the title's page when that was just read for a file of it (the debug server).
    Pick(Pick),
    /// The player has saved a choice of these kinds for the page's movie or series.
    Saved {
        audio: bool,
        subtitle: bool,
    },
    /// The card menu on an episode or another title: these are its flags now, before the server has answered.
    CardFlags {
        id: String,
        watchlist: bool,
        favorite: bool,
        played: bool,
        /// It was marked watched or unwatched: either clears where it would resume.
        clear_progress: bool,
    },
    /// The server refused the last change of this card.
    CardRestore {
        id: String,
    },
    /// This card was marked watched or unwatched, and the server took it.
    CardWatched {
        id: String,
    },
    /// An action of C#'s failed: it couldn't start the player. Empty: the next one has started.
    Alert {
        text: String,
    },
    /// The viewer left the page, for another one or for the player.
    Left,
    Back {
        /// Playback, or a write elsewhere, may have changed the title.
        changed: bool,
        played: Option<Played>,
    },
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
    Write {
        ask: u32,
        #[serde(flatten)]
        write: Write,
    },
    /// The choice of a track, in the line that all of them take to the server.
    Save {
        ask: u32,
        #[serde(flatten)]
        write: Box<TrackWrite>,
    },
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
    /// A title whose track choice the server has just taken, as it is after that.
    Tracks {
        id: String,
    },
    Seasons {
        id: String,
    },
    Episodes {
        id: String,
        season: i64,
        /// The season's own id; empty when the server gave none.
        season_id: String,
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
    /// The title, its play episode and the loaded seasons, after something about them was watched.
    State {
        id: String,
        series: Option<String>,
        playing: Option<String>,
        seasons: Vec<i64>,
    },
}

/// A flag of the title or of one of its seasons.
#[derive(Clone, Debug, Serialize)]
pub struct Write {
    pub id: String,
    pub flag: Flag,
    pub on: bool,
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
