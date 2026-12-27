//! The menu of a title's card (ui-components.md B.3; TvMediaCardActions.kt): its rows, and what they change. The host
//! draws it, and tells which row was chosen.

use bale_core::catalog::card::Card;
use bale_core::catalog::edits::Flags;
use bale_core::catalog::title::Flag;
use bale_core::dotnet::{is_blank, trim_lower};
use bale_core::landing_calls::DismissArguments;
use serde::{Deserialize, Serialize};
use serde_json::json;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardAction {
    /// Plays what the card stands for, without its page.
    Play,
    Watched,
    Favorite,
    Watchlist,
    /// Reads the whole synopsis.
    Details,
    /// Takes the card out of Home's progress rows.
    RemoveFromHome,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Entry {
    pub action: CardAction,
    pub label: &'static str,
}

/// The menu of the card with focus.
#[derive(Debug, PartialEq, Serialize)]
pub struct CardMenu {
    pub content_id: String,
    /// None while a change of this card is on its way: the key does nothing then.
    pub entries: Vec<Entry>,
}

const fn entry(action: CardAction, label: &'static str) -> Entry {
    Entry { action, label }
}

/// The rows that every title's card has.
pub fn flag_entries(card: &Card) -> [Entry; 3] {
    let label = |is_on, on, off| if is_on { on } else { off };
    [
        entry(
            CardAction::Watched,
            label(card.played, "Mark as Unwatched", "Mark as Watched"),
        ),
        entry(
            CardAction::Favorite,
            label(card.favorite, "Remove from Favorites", "Add to Favorites"),
        ),
        entry(
            CardAction::Watchlist,
            label(
                card.in_watchlist,
                "Remove from Watchlist",
                "Add to Watchlist",
            ),
        ),
    ]
}

/// Play on a card of Continue Watching. An audiobook has none: its playback isn't built yet (decisions #41).
pub fn play_entry(card: &Card) -> Option<Entry> {
    let kind = trim_lower(Some(&card.kind));
    let is_audiobook = matches!(kind.as_deref(), Some("audiobook" | "audiobooks"));
    let label = if card.position_seconds.is_some() {
        "Resume"
    } else {
        "Play"
    };
    (!is_audiobook).then_some(entry(CardAction::Play, label))
}

/// What Play starts: the server's own target (the episode that a series' card resumes), else the title itself.
pub fn play_target(card: &Card) -> &str {
    let target = card.play_content_id.as_deref();
    target
        .filter(|id| !is_blank(Some(id)))
        .unwrap_or(&card.content_id)
}

/// How a card leaves Home's progress rows (HomeDismissal.kt): by the progress the viewer saw, else by its series. None:
/// it can't.
pub fn dismissal(card: &Card) -> Option<(Entry, DismissArguments)> {
    if is_blank(Some(&card.content_id)) {
        return None;
    }
    let series = card.series_id.as_ref().filter(|id| !is_blank(Some(id)));
    let (surface, label, body) = match (&card.progress_updated_at, series) {
        (Some(stamp), _) => (
            "continue_watching",
            "Remove from Continue Watching",
            json!({ "progress_updated_at": stamp.text }),
        ),
        (None, Some(series)) => (
            "next_up",
            "Remove from Next Up",
            json!({ "series_id": series }),
        ),
        (None, None) => return None,
    };
    let arguments = DismissArguments {
        surface: surface.to_owned(),
        id: card.content_id.clone(),
        body,
    };
    Some((entry(CardAction::RemoveFromHome, label), arguments))
}

/// A card's flags with this one changed, and whether it is on then.
pub fn toggled(card: &Card, flag: Flag) -> (Flags, bool) {
    let mut flags = Flags {
        content_id: card.content_id.clone(),
        in_watchlist: card.in_watchlist,
        favorite: card.favorite,
        played: card.played,
        // Watched and unwatched both clear the resume progress.
        clear_progress: flag == Flag::Watched,
    };
    let changed = match flag {
        Flag::Watchlist => &mut flags.in_watchlist,
        Flag::Favorite => &mut flags.favorite,
        Flag::Watched => &mut flags.played,
    };
    *changed = !*changed;
    let is_on = *changed;
    (flags, is_on)
}

#[cfg(test)]
mod tests;
