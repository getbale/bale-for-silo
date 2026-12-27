//! The edits of a page. Each makes new rows that share every untouched card with the old ones.

use std::collections::HashSet;
use std::sync::Arc;

use serde::Deserialize;

use super::card::Card;
use super::landing::Position;
use super::rows::Row;
use crate::dotnet::{is_blank, trim_lower};

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Flags {
    pub content_id: String,
    pub in_watchlist: bool,
    pub favorite: bool,
    pub played: bool,
    /// The title was marked watched or unwatched: either clears its resume progress.
    pub clear_progress: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Restore {
    pub content_id: String,
}

/// Sets the flags of a title on every card it has.
pub fn flags(rows: &[Row], edit: &Flags) -> Vec<Row> {
    replace(rows, &edit.content_id, |_, card| {
        let mut card = Card::clone(card);
        if edit.clear_progress {
            card.clear_progress(edit.played);
        }
        card.in_watchlist = edit.in_watchlist;
        card.favorite = edit.favorite;
        card.played = edit.played;
        Arc::new(card)
    })
}

/// Gives every card of a title back as `other` has it: from the row of the same id, which has the row's shape of art,
/// else from the first row that has the title. A title `other` doesn't have stays as it is.
pub fn restore(rows: &[Row], other: &[Row], edit: &Restore) -> Vec<Row> {
    let card_of = |row: &Row| {
        let mut cards = row.cards.iter();
        cards
            .find(|card| card.content_id == edit.content_id)
            .cloned()
    };
    replace(rows, &edit.content_id, |row, card| {
        let same_row = other.iter().filter(|other| other.id == row.id);
        same_row
            .chain(other)
            .find_map(card_of)
            .unwrap_or_else(|| card.clone())
    })
}

fn replace(
    rows: &[Row],
    content_id: &str,
    with: impl Fn(&Row, &Arc<Card>) -> Arc<Card>,
) -> Vec<Row> {
    let mut rows = rows.to_vec();
    for row in &mut rows {
        let cards = row.cards.iter().map(|card| {
            if card.content_id == content_id {
                with(row, card)
            } else {
                card.clone()
            }
        });
        row.cards = cards.collect();
    }
    rows
}

/// Takes a card out of the progress rows after its dismissal (HomeDismissal.kt): an
/// episode or series takes its whole show along, but never from ordinary rows. Nothing changes when the card can't be
/// dismissed or no progress row shows it. `at` is its place in `pressed`, the rows it was dismissed from: others may
/// have come on screen while the server took the dismissal.
pub fn dismiss(rows: &[Row], pressed: &[Row], at: Position) -> Vec<Row> {
    let Some(dismissed) = at.card_in(pressed) else {
        return rows.to_vec();
    };
    let series_id = present(dismissed.series_id.as_deref());
    if dismissed.progress_updated_at.is_none() && series_id.is_none() {
        return rows.to_vec();
    }
    // Progress wins over the series.
    let is_dismissed = |card: &Card| {
        card.content_id == dismissed.content_id
            && match &dismissed.progress_updated_at {
                Some(stamp) => card.progress_updated_at.as_ref() == Some(stamp),
                None => card.series_id == dismissed.series_id,
            }
    };
    let mut progress_rows = rows.iter().filter(|row| row.is_progress());
    if !progress_rows.any(|row| row.cards.iter().any(|card| is_dismissed(card))) {
        return rows.to_vec();
    }

    let show = match trim_lower(Some(&dismissed.kind)).as_deref() {
        Some("series") => present(Some(&dismissed.content_id)),
        Some("episode" | "episodes") => series_id,
        _ => None,
    };
    let of_show = |card: &Card| {
        show.is_some_and(|show| card.content_id == show || card.series_id.as_deref() == Some(show))
    };
    let mut rows = rows.to_vec();
    for row in rows.iter_mut().filter(|row| row.is_progress()) {
        // Android d1c36e7be: only a row that held its whole list lowers its count, so it gains no Explore all before
        // the next answer, and a row cut at 20 does not turn whole at 19.
        let was_whole = row.shows_whole_list();
        row.cards
            .retain(|card| !is_dismissed(card) && !of_show(card));
        if was_whole {
            row.total_count = row.cards.len() as i64;
        }
    }
    rows.retain(|row| !row.cards.is_empty());
    rows
}

/// A grid's row with the cards of its `next` page that it doesn't have yet.
pub fn append(rows: &[Row], next: &[Row]) -> Vec<Row> {
    let Some(more) = next.first() else {
        return rows.to_vec();
    };
    let Some(row) = rows.first() else {
        return next.to_vec();
    };
    let ids: HashSet<&str> = row.cards.iter().map(|card| &*card.content_id).collect();
    let new = |card: &&Arc<Card>| !ids.contains(&*card.content_id);
    let new = more.cards.iter().filter(new);
    vec![Row {
        cards: row.cards.iter().chain(new).cloned().collect(),
        ..Row::clone(row)
    }]
}

fn present(id: Option<&str>) -> Option<&str> {
    id.filter(|id| !is_blank(Some(id)))
}

#[cfg(test)]
mod tests;
