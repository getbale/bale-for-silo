//! A single-line text field's editing model. Positions are UTF-16 units, as the system's text services count; they
//! never fall inside a surrogate pair, and the keys move by what a reader sees as one character.

use std::ops::Range;

use unicode_segmentation::UnicodeSegmentation;

/// The longest text a field takes, in UTF-16 units.
pub const LONGEST: usize = 256;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Edit {
    text: String,
    /// Where the selection began, and its moving end.
    anchor: usize,
    caret: usize,
    /// What an input method is still composing.
    composition: Option<Range<usize>>,
    /// The field's own longest text in UTF-16 units, when it is not [`LONGEST`].
    limit: Option<usize>,
}

/// What a text change did, as the text services want it: the old range and its new length.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub range: Range<usize>,
    pub length: usize,
}

impl Edit {
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The text's length in UTF-16 units.
    pub fn len(&self) -> usize {
        self.text.encode_utf16().count()
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// The longest text this field takes, in UTF-16 units.
    pub fn limit(&self) -> usize {
        self.limit.unwrap_or(LONGEST)
    }

    /// Sets the longest text this field takes from now on (XAML's `MaxLength`); text already longer stays.
    pub fn set_limit(&mut self, limit: usize) {
        self.limit = (limit != LONGEST).then_some(limit.max(1));
    }

    pub fn caret(&self) -> usize {
        self.caret
    }

    pub fn selection(&self) -> Range<usize> {
        self.anchor.min(self.caret)..self.anchor.max(self.caret)
    }

    pub fn composition(&self) -> Option<Range<usize>> {
        self.composition.clone()
    }

    /// The text of a range, cut to what there is.
    pub fn slice(&self, range: Range<usize>) -> &str {
        let range = self.whole(range);
        &self.text[self.byte(range.start)..self.byte(range.end)]
    }

    pub fn select(&mut self, range: Range<usize>) {
        let range = self.whole(range);
        (self.anchor, self.caret) = (range.start, range.end);
    }

    /// Puts `text` in place of `range`, with the caret after it. `None`, and nothing changed, when the result would
    /// be too long. Control characters (a pasted line end) are left out.
    pub fn replace(&mut self, range: Range<usize>, text: &str) -> Option<Change> {
        let range = self.whole(range);
        let text: String = text.chars().filter(|c| !c.is_control()).collect();
        let length = text.encode_utf16().count();
        if length > range.len() && self.len() - range.len() + length > self.limit() {
            return None;
        }
        let bytes = self.byte(range.start)..self.byte(range.end);
        self.text.replace_range(bytes, &text);
        if let Some(composition) = &mut self.composition {
            // The composition covers the new text as well, and shifts or shrinks with the old.
            let moved = |at: usize| {
                if at >= range.end {
                    at - range.len() + length
                } else {
                    at.min(range.start)
                }
            };
            let (start, end) = (moved(composition.start), moved(composition.end));
            *composition = start.min(range.start)..end.max(range.start + length);
        }
        self.caret = range.start + length;
        self.anchor = self.caret;
        Some(Change { range, length })
    }

    /// Types `text` over the selection.
    pub fn insert(&mut self, text: &str) -> Option<Change> {
        self.replace(self.selection(), text)
    }

    pub fn begin_composition(&mut self) {
        self.composition = Some(self.selection());
    }

    pub fn end_composition(&mut self) {
        self.composition = None;
    }

    /// Moves the caret one character. Without `extend`, a selection collapses to that side instead.
    pub fn step(&mut self, forward: bool, extend: bool) -> bool {
        let before = (self.anchor, self.caret);
        let selection = self.selection();
        if !extend && !selection.is_empty() {
            self.caret = if forward {
                selection.end
            } else {
                selection.start
            };
        } else {
            self.caret = self.beside(self.caret, forward);
        }
        if !extend {
            self.anchor = self.caret;
        }
        before != (self.anchor, self.caret)
    }

    /// Moves the caret to the start or the end.
    pub fn jump(&mut self, to_end: bool, extend: bool) -> bool {
        let before = (self.anchor, self.caret);
        self.caret = if to_end { self.len() } else { 0 };
        if !extend {
            self.anchor = self.caret;
        }
        before != (self.anchor, self.caret)
    }

    /// Deletes the selection, or the character after (`forward`) or before the caret.
    pub fn delete(&mut self, forward: bool) -> Option<Change> {
        let mut range = self.selection();
        if range.is_empty() {
            let beside = self.beside(self.caret, forward);
            range = self.caret.min(beside)..self.caret.max(beside);
        }
        if range.is_empty() {
            return None;
        }
        self.replace(range, "")
    }

    /// The character boundary after or before `at`.
    fn beside(&self, at: usize, forward: bool) -> usize {
        let mut start = 0;
        for character in self.text.graphemes(true) {
            let end = start + character.encode_utf16().count();
            if forward && end > at {
                return end;
            }
            if !forward && end >= at {
                return start;
            }
            start = end;
        }
        start
    }

    /// `range` within the text, and widened to whole code points.
    fn whole(&self, range: Range<usize>) -> Range<usize> {
        let (mut start, mut end) = (0, None);
        let mut at = 0;
        for c in self.text.chars() {
            if at <= range.start {
                start = at;
            }
            if end.is_none() && at >= range.end {
                end = Some(at);
            }
            at += c.len_utf16();
        }
        if at <= range.start {
            start = at;
        }
        start..end.unwrap_or(at).max(start)
    }

    /// The byte of a position that is on a code point.
    fn byte(&self, at: usize) -> usize {
        let mut units = 0;
        for (byte, c) in self.text.char_indices() {
            if units >= at {
                return byte;
            }
            units += c.len_utf16();
        }
        self.text.len()
    }
}

/// How far a field's text is scrolled so its caret shows: as little as possible from where it was.
pub fn scroll(before: f32, caret: f32, text: f32, room: f32) -> f32 {
    before
        .clamp((caret - room).max(0.0), caret.max(0.0))
        .min((text - room).max(0.0))
}

/// Whether text starts with a letter that is read from the right: Hebrew, Arabic or a related script's.
pub fn right_to_left(text: &str) -> bool {
    text.chars()
        .find(|c| c.is_alphabetic())
        .is_some_and(|c| matches!(c as u32, 0x590..=0x8FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFC))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edit(text: &str) -> Edit {
        let mut edit = Edit::default();
        edit.insert(text).unwrap();
        edit
    }

    #[test]
    fn types_and_replaces_the_selection() {
        let mut e = edit("hello");
        e.select(1..3);
        assert_eq!(
            e.insert("EY"),
            Some(Change {
                range: 1..3,
                length: 2
            })
        );
        assert_eq!((e.text(), e.selection()), ("hEYlo", 3..3));
    }

    #[test]
    fn steps_over_what_a_reader_sees_as_one_character() {
        // A family emoji of several code points, a letter with a combining accent, a flag.
        let mut e = edit("a👨‍👩‍👧e\u{301}🇯🇵");
        let end = e.len();
        let mut stops = vec![];
        while e.step(false, false) {
            stops.push(e.caret());
        }
        assert_eq!((end, stops), (15, vec![11, 9, 1, 0]));
        assert!(e.step(true, false) && e.step(true, false));
        assert_eq!(e.caret(), 9);
    }

    #[test]
    fn deletes_whole_characters_either_way() {
        let mut e = edit("x👍🏽y");
        assert!(e.step(false, false));
        assert_eq!(
            e.delete(false),
            Some(Change {
                range: 1..5,
                length: 0
            })
        );
        assert_eq!(e.text(), "xy");
        assert!(e.delete(true).is_some());
        assert_eq!(e.delete(true), None);
        assert_eq!(e.text(), "x");
        e.jump(false, false);
        assert_eq!(e.delete(false), None);
    }

    #[test]
    fn a_range_inside_a_surrogate_pair_widens() {
        let mut e = edit("a👍b");
        assert_eq!(e.slice(2..3), "👍");
        assert_eq!(e.slice(0..99), "a👍b");
        assert_eq!(e.slice(99..99), "");
        e.select(2..2);
        assert_eq!(e.selection(), 1..3);
        e.replace(2..3, "!");
        assert_eq!(e.text(), "a!b");
    }

    #[test]
    fn shift_extends_and_a_plain_step_collapses() {
        let mut e = edit("abcd");
        assert!(e.step(false, true) && e.step(false, true));
        assert_eq!(e.selection(), 2..4);
        assert!(e.step(false, false));
        assert_eq!(e.selection(), 2..2);
        assert!(e.jump(true, true));
        assert_eq!(e.selection(), 2..4);
        assert!(e.step(true, false));
        assert_eq!(e.selection(), 4..4);
        assert!(!e.step(true, false));
    }

    #[test]
    fn a_composition_follows_its_text() {
        // As a Japanese input method does it: k, か, かn, かん, 漢字.
        let mut e = edit("x ");
        e.begin_composition();
        for (range, text, composed) in [
            (2..2, "k", 2..3),
            (2..3, "か", 2..3),
            (2..3, "かn", 2..4),
            (2..4, "かん", 2..4),
            (2..4, "漢字", 2..4),
        ] {
            e.replace(range, text).unwrap();
            assert_eq!(e.composition(), Some(composed));
        }
        // Text put before it shifts it.
        e.end_composition();
        assert_eq!((e.text(), e.composition()), ("x 漢字", None));
        e.select(2..4);
        e.begin_composition();
        e.replace(2..4, "").unwrap();
        assert_eq!(e.composition(), Some(2..2));
    }

    #[test]
    fn refuses_what_is_too_long_and_drops_line_ends() {
        let mut e = edit("a\r\nb");
        assert_eq!(e.text(), "ab");
        assert_eq!(e.insert(&"x".repeat(LONGEST)), None);
        assert_eq!(e.text(), "ab");
        assert!(e.insert(&"x".repeat(LONGEST - 2)).is_some());
    }

    #[test]
    fn a_field_can_take_less_or_more_than_the_default() {
        let mut e = Edit::default();
        e.set_limit(3);
        assert!(e.insert("abcd").is_none());
        assert!(e.insert("abc").is_some());
        assert!(e.insert("d").is_none());
        e.set_limit(1000);
        assert!(e.insert(&"x".repeat(LONGEST)).is_some());
        assert_eq!(e.limit(), 1000);
        e.select(0..2);
        assert!(e.insert("yz").is_some());
    }

    #[test]
    fn the_caret_stays_in_view() {
        // Short text never scrolls.
        assert_eq!(scroll(0.0, 80.0, 80.0, 100.0), 0.0);
        // The end shows while typing, then scrolls back only when the caret passes the left edge.
        assert_eq!(scroll(0.0, 250.0, 250.0, 100.0), 150.0);
        assert_eq!(scroll(150.0, 200.0, 250.0, 100.0), 150.0);
        assert_eq!(scroll(150.0, 120.0, 250.0, 100.0), 120.0);
        // Deleting leaves no empty space on the right.
        assert_eq!(scroll(150.0, 120.0, 220.0, 100.0), 120.0);
        assert_eq!(scroll(150.0, 180.0, 180.0, 100.0), 80.0);
    }

    #[test]
    fn the_first_letter_sets_the_direction() {
        assert!(right_to_left("  123 مرحبا abc"));
        assert!(right_to_left("שלום"));
        assert!(!right_to_left("abc مرحبا"));
        assert!(!right_to_left("123"));
    }
}
