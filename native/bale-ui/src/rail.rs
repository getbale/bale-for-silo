//! One rail: the focused card and the whole-slot scroll position. The rules are those of native/bale-core's
//! `rail::model` and `rail::layout` (`RailModel::step`, `SlotLayout::scroll_offset`), copied rather than depended on:
//! Left and Right stop at the ends; a step walks across the visible slots without scrolling, and leaving the first
//! or last one scrolls by one pitch. The position is a slot number, so it is always the target of a scroll and never
//! an offset read in the middle of one (behavior-spec SC-3).

use std::collections::BTreeMap;
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rail {
    slots: usize,
    count: usize,
    focus: usize,
    first: usize,
}

impl Rail {
    pub fn new(slots: usize, count: usize) -> Self {
        Self {
            slots: slots.max(1),
            count,
            focus: 0,
            first: 0,
        }
    }

    pub fn count(&self) -> usize {
        self.count
    }

    /// The cards a rail shows at rest.
    pub fn slots(&self) -> usize {
        self.slots
    }

    pub fn focus(&self) -> usize {
        self.focus
    }

    /// The card in the first visible slot once any scroll has ended.
    pub fn first(&self) -> usize {
        self.first
    }

    /// Moves one card left (negative) or right. False at the ends: nothing changes.
    pub fn step(&mut self, direction: i32) -> bool {
        let next = match direction {
            d if d < 0 && self.focus > 0 => self.focus - 1,
            d if d > 0 && self.focus + 1 < self.count => self.focus + 1,
            _ => return false,
        };
        self.focus = next;
        if next < self.first {
            self.first = next;
        } else if next >= self.first + self.slots {
            self.first = next + 1 - self.slots;
        }
        true
    }

    /// Focus on `column`, scrolled so it sits in visible slot `slot` (0 the first), as far as the rail's end allows.
    pub fn place(&mut self, column: usize, slot: usize) {
        if column >= self.count {
            return;
        }
        self.focus = column;
        let last_first = self.count.saturating_sub(self.slots);
        self.first = column.saturating_sub(slot).min(last_first).min(column);
    }

    /// The same rail with `count` cards: its focus and scroll, as far as they go.
    pub fn resized(self, count: usize) -> Self {
        let mut rail = Self::new(self.slots, count);
        rail.place(
            self.focus.min(count.saturating_sub(1)),
            self.focus - self.first,
        );
        rail
    }

    /// Back to the first card, unscrolled.
    pub fn reset(&mut self) {
        (self.focus, self.first) = (0, 0);
    }

    /// The cards on screen at rest: the slots plus one in each margin, under the edge fade.
    pub fn on_screen(&self) -> Range<usize> {
        self.window(1)
    }

    /// The cards that hold visuals: those on screen plus one further on each side, ready for the next step.
    pub fn realised(&self) -> Range<usize> {
        self.window(2)
    }

    /// Once a slide has settled, release cards outside its final window. The caller
    /// detaches their visuals and cancels any work still owned by those cards.
    pub fn evict<T>(&self, cards: &mut BTreeMap<usize, T>) -> Vec<T> {
        let keep = self.realised();
        cards
            .extract_if(.., |column, _| !keep.contains(column))
            .map(|(_, card)| card)
            .collect()
    }

    fn window(&self, beyond: usize) -> Range<usize> {
        let start = self.first.saturating_sub(beyond).min(self.count);
        start..(self.first + self.slots + beyond).min(self.count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn walks_the_slots_then_scrolls_one_at_a_time() {
        let mut rail = Rail::new(4, 20);
        for _ in 0..3 {
            assert!(rail.step(1));
        }
        assert_eq!((rail.focus(), rail.first()), (3, 0));
        rail.step(1);
        assert_eq!((rail.focus(), rail.first()), (4, 1));
        rail.step(-1);
        assert_eq!((rail.focus(), rail.first()), (3, 1));
    }

    #[test]
    fn scrolls_back_at_the_first_slot() {
        let mut rail = Rail::new(4, 20);
        (0..6).for_each(|_| assert!(rail.step(1)));
        assert_eq!(rail.first(), 3);
        (0..4).for_each(|_| assert!(rail.step(-1)));
        assert_eq!((rail.focus(), rail.first()), (2, 2));
    }

    #[test]
    fn stops_at_both_ends() {
        let mut rail = Rail::new(4, 5);
        assert!(!rail.step(-1));
        (0..4).for_each(|_| assert!(rail.step(1)));
        assert!(!rail.step(1));
        assert_eq!((rail.focus(), rail.first()), (4, 1));
        assert!(!Rail::new(4, 0).step(1));
    }

    #[test]
    fn windows_cover_the_margins_and_stay_in_the_row() {
        let mut rail = Rail::new(8, 20);
        assert_eq!((rail.on_screen(), rail.realised()), (0..9, 0..10));
        (0..12).for_each(|_| assert!(rail.step(1)));
        assert_eq!(rail.first(), 5);
        assert_eq!((rail.on_screen(), rail.realised()), (4..14, 3..15));
        (0..7).for_each(|_| assert!(rail.step(1)));
        assert_eq!(rail.realised(), 10..20);
        assert_eq!(Rail::new(8, 3).realised(), 0..3);
        assert_eq!(Rail::new(8, 0).realised(), 0..0);
    }

    #[test]
    fn settling_after_retargeted_slides_keeps_only_the_last_window() {
        let mut rail = Rail::new(4, 100);
        let mut cards = std::collections::BTreeMap::new();
        for column in [0, 20, 22, 99, 40] {
            rail.place(column, 0);
            for i in rail.realised() {
                cards.entry(i).or_insert(i);
            }
        }
        let before = cards.len();
        let evicted = rail.evict(&mut cards);
        assert_eq!(cards.len() + evicted.len(), before);
        assert!(evicted.contains(&0) && evicted.contains(&99));
        assert!(cards.keys().copied().eq(rail.realised()));
        assert!(rail.evict(&mut cards).is_empty());
    }

    #[test]
    fn place_puts_the_card_in_its_slot_unless_the_end_is_near() {
        let mut rail = Rail::new(4, 60);
        rail.place(57, 0);
        assert_eq!((rail.focus(), rail.first()), (57, 56));
        rail.place(20, 0);
        assert_eq!((rail.focus(), rail.first()), (20, 20));
        rail.place(20, 1);
        assert_eq!(rail.first(), 19);
        rail.place(1, 3);
        assert_eq!(rail.first(), 0);
    }
}
