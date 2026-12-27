//! Which cards of the shown day have their art read, eight at a time.

use std::collections::{HashSet, VecDeque};

use bale_core::calendar_calls::ArtCard;

use super::calls::MonthId;

/// How many cards' art a day reads at the same time.
const AT_ONCE: usize = 8;

#[derive(Default)]
pub struct ArtReads {
    /// The cards of this showing that are still to be read, in the day's order.
    queue: VecDeque<ArtCard>,
    showing: u64,
    month: MonthId,
    day: i32,
    /// On their way, for whatever showing.
    reading: HashSet<(MonthId, i32, String)>,
}

impl ArtReads {
    /// Begins a showing of a day: the cards to read now.
    pub fn begin(
        &mut self,
        showing: u64,
        (month, day): (MonthId, i32),
        cards: Vec<ArtCard>,
    ) -> Vec<ArtCard> {
        self.queue = cards.into();
        (self.showing, self.month, self.day) = (showing, month, day);
        std::iter::from_fn(|| self.next()).take(AT_ONCE).collect()
    }

    /// The showing is over. What is being read is read to its end.
    pub fn end(&mut self) {
        self.queue.clear();
    }

    /// The months are gone, and what is still being read is for none of the next ones.
    pub fn forget(&mut self) {
        self.end();
        self.reading.clear();
    }

    /// A read is done: the card to read in its place.
    pub fn done(&mut self, showing: u64, month: MonthId, day: i32, id: &str) -> Option<ArtCard> {
        self.reading.remove(&(month, day, id.to_owned()));
        if showing == self.showing {
            self.next()
        } else {
            None
        }
    }

    /// The next card that isn't being read already.
    fn next(&mut self) -> Option<ArtCard> {
        loop {
            let card = self.queue.pop_front()?;
            let key = (self.month, self.day, card.id.clone());
            if self.reading.insert(key) {
                return Some(card);
            }
        }
    }
}
