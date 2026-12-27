//! What Customize Home shows of Home's rows, kept from the last read of Home, whoever read it (TvHomeSectionsEditor.kt shares
//! Home's result the same way).

use std::sync::{Arc, Mutex, PoisonError};

use crate::catalog::address::Address;
use crate::catalog::landing::Landing;
use crate::catalog::rows::Row;

/// How many pictures a row's card has.
const PICTURES: usize = 3;

#[derive(Clone, Debug)]
pub struct RowPreview {
    /// The section's.
    pub id: String,
    /// Home's own name for the row now, such as a season's.
    pub title: String,
    /// The section's own count, else that of its cards.
    pub count: u64,
    pub pictures: Vec<Address>,
}

impl RowPreview {
    pub(crate) fn of(row: &Row) -> Self {
        let pictures = row
            .cards
            .iter()
            .filter_map(|card| card.backdrop.as_ref().or(card.image.as_ref()));
        Self {
            id: row.id.clone(),
            title: row.title.trim().to_owned(),
            count: match row.total_count {
                count @ 1.. => count.unsigned_abs(),
                _ => row.cards.len() as u64,
            },
            pictures: pictures.take(PICTURES).cloned().collect(),
        }
    }
}

/// A session's memory of them, for the viewer who watches: the number is
/// [`ViewerSettings::viewer`](crate::viewer_settings::ViewerSettings::viewer).
#[derive(Debug, Default)]
pub struct HomePreviews(Mutex<Option<(u64, Arc<[RowPreview]>)>>);

impl HomePreviews {
    pub fn keep(&self, viewer: u64, home: &Landing) {
        let rows = home.rows.iter().map(RowPreview::of).collect();
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some((viewer, rows));
    }

    /// None: Home wasn't read for this viewer.
    pub fn of(&self, viewer: u64) -> Option<Arc<[RowPreview]>> {
        let kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let (of, rows) = kept.as_ref()?;
        (*of == viewer).then(|| Arc::clone(rows))
    }
}

#[cfg(test)]
mod tests;
