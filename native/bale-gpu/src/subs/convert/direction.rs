//! Which way a subtitle line runs. The converted script's style lets libass find each line's
//! direction from its first strong letter (`ConvertOptions::encoding` -1), so that the question
//! mark of a Hebrew line ends up on its left.
//!
//! Many Arabic and Hebrew files were written for players that lay every line out left to right,
//! though: their authors moved the punctuation to the other end of the text so that it looked right
//! there. [`mark_ltr_authored`] recognises such a file by its misplaced punctuation and puts a
//! left-to-right mark in front of its right-to-left lines, which keeps them as their author saw
//! them. The server does the same to the WebVTT it serves and silo-apple to embedded tracks
//! (silo-server `subtitles/ltr_authored.go`), but Bale asks for the original SubRip, which has no
//! marks. A marked line no longer counts as right to left, so marking twice changes nothing.

use super::ass_writer::{BACKSLASH_GUARD, Cue};

/// U+200E: the first strong character of a line that starts with it, never drawn.
const LEFT_TO_RIGHT_MARK: char = '\u{200E}';

/// A file was written for left-to-right players when at least this many of its right-to-left lines
/// have their punctuation at the wrong end...
const MISPLACED_MINIMUM: usize = 3;
/// ...and more than this many times as many as have it at the right end.
const MISPLACED_RATIO: usize = 3;

/// Puts a left-to-right mark in front of every right-to-left line when the file was written for
/// left-to-right players.
pub(super) fn mark_ltr_authored(cues: &mut [Cue]) {
    let (mut misplaced, mut in_place) = (0, 0);
    for line in cues.iter().flat_map(|cue| cue.text.split("\\N")) {
        let shown = shown_text(line);
        let shown = shown.trim();
        if runs_right_to_left(shown) {
            misplaced += usize::from(has_misplaced_punctuation(shown));
            in_place += usize::from(has_punctuation_in_place(shown));
        }
    }
    if misplaced < MISPLACED_MINIMUM || misplaced <= MISPLACED_RATIO * in_place {
        return;
    }
    for cue in cues {
        let lines: Vec<String> = cue.text.split("\\N").map(marked).collect();
        cue.text = lines.join("\\N");
    }
}

/// `line` with the mark after its leading override blocks when it runs right to left.
fn marked(line: &str) -> String {
    if !runs_right_to_left(&shown_text(line)) {
        return line.to_owned();
    }
    let mut start = 0;
    while line[start..].starts_with('{') {
        let Some(end) = line[start..].find('}') else {
            break;
        };
        start += end + 1;
    }
    format!("{}{LEFT_TO_RIGHT_MARK}{}", &line[..start], &line[start..])
}

/// What an event line shows: no override blocks, and the converters' escapes read back.
fn shown_text(line: &str) -> String {
    let mut shown = String::with_capacity(line.len());
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '{' => while chars.next().is_some_and(|c| c != '}') {},
            '\\' => match chars.next_if(|next| matches!(*next, '{' | '}' | BACKSLASH_GUARD)) {
                Some(brace @ ('{' | '}')) => shown.push(brace),
                _ => shown.push('\\'),
            },
            c => shown.push(c),
        }
    }
    shown
}

/// The first strong letter is an Arabic, Hebrew or other right-to-left one (Unicode's rules P2 and
/// P3).
fn runs_right_to_left(text: &str) -> bool {
    text.chars().find_map(strong_direction) == Some(Direction::RightToLeft)
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Direction {
    LeftToRight,
    RightToLeft,
}

/// The direction `c` gives a line; `None` for digits, punctuation and marks, which take the line's.
fn strong_direction(c: char) -> Option<Direction> {
    match c {
        LEFT_TO_RIGHT_MARK => Some(Direction::LeftToRight),
        // The right-to-left marks and the Arabic semicolon, question mark and full stop are strong
        // without being letters.
        '\u{200F}' | '\u{061B}'..='\u{061F}' | '\u{06D4}' => Some(Direction::RightToLeft),
        c if !c.is_alphabetic() => None,
        '\u{0590}'..='\u{08FF}'
        | '\u{FB1D}'..='\u{FDFF}'
        | '\u{FE70}'..='\u{FEFF}'
        | '\u{10800}'..='\u{10FFF}'
        | '\u{1E800}'..='\u{1EFFF}' => Some(Direction::RightToLeft),
        _ => Some(Direction::LeftToRight),
    }
}

/// Punctuation whose side depends on the line's direction. The Arabic question mark and full stop
/// are strong themselves and stand right in either layout, so nobody moved them.
fn is_sentence_mark(c: char) -> bool {
    matches!(c, '.' | '…' | '!' | '?' | ',' | '\u{060C}')
}

/// Something is left of `line` once the characters `skip` matches are trimmed from it.
fn has_words_besides(line: &str, skip: impl Fn(char) -> bool) -> bool {
    !line
        .trim_matches(|c: char| c.is_whitespace() || skip(c))
        .is_empty()
}

/// A sentence's end stands before it, or a dialogue dash after its line.
fn has_misplaced_punctuation(line: &str) -> bool {
    (line.starts_with(is_sentence_mark) && has_words_besides(line, is_sentence_mark))
        || (line.ends_with('-') && has_words_besides(line, |c| c == '-'))
}

/// A sentence's end stands after it, or a dialogue dash before its line.
fn has_punctuation_in_place(line: &str) -> bool {
    (line.ends_with(is_sentence_mark) && has_words_besides(line, is_sentence_mark))
        || (line.starts_with('-') && has_words_besides(line, |c| c == '-'))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cue(text: &str) -> Cue {
        Cue {
            start_ms: 0,
            end_ms: 1000,
            layer: 0,
            text: text.to_owned(),
        }
    }

    fn after_marking(texts: &[&str]) -> Vec<String> {
        let mut cues: Vec<Cue> = texts.iter().map(|text| cue(text)).collect();
        mark_ltr_authored(&mut cues);
        cues.into_iter().map(|cue| cue.text).collect()
    }

    #[test]
    fn a_line_runs_the_way_of_its_first_strong_letter() {
        for text in [
            "שלום",
            "- مرحبا",
            "123 שלום",
            "...لأنه",
            "؟",
            "\u{200F}abc",
            "\u{FEEB}",
        ] {
            assert!(runs_right_to_left(text), "{text:?}");
        }
        for text in [
            "",
            "123",
            "?!",
            "He said שלום",
            "\u{200E}שלום",
            "你好",
            "Привет",
            "٣٠",
            "، ab",
        ] {
            assert!(!runs_right_to_left(text), "{text:?}");
        }
    }

    #[test]
    fn a_file_for_left_to_right_players_keeps_its_layout() {
        let texts = [
            "...لأنه كان هنا",
            "{\\i1}ماذا حدث؟ -\\N!لا شيء",
            "{\\an8}{\\b1}?מה שלומך",
            "English line.",
            "سلام",
        ];
        assert_eq!(
            after_marking(&texts),
            [
                "\u{200E}...لأنه كان هنا",
                "{\\i1}\u{200E}ماذا حدث؟ -\\N\u{200E}!لا شيء",
                "{\\an8}{\\b1}\u{200E}?מה שלומך",
                "English line.",
                "\u{200E}سلام"
            ]
        );
    }

    #[test]
    fn marking_twice_changes_nothing() {
        let once = after_marking(&["...واحد", "...اثنان", "...ثلاثة"]);
        let again: Vec<&str> = once.iter().map(String::as_str).collect();
        assert_eq!(after_marking(&again), once);
        assert_eq!(once[0], "\u{200E}...واحد");
    }

    #[test]
    fn a_file_in_reading_order_is_left_alone() {
        for texts in [
            // In reading order throughout.
            &["שלום עולם!", "- מה שלומך?", "- טוב, תודה."][..],
            // Two misplaced ends are not enough.
            &["...واحد", "!اثنان", "ثلاثة"],
            // Three against one in place is a file that opens lines with an ellipsis.
            &["...واحد", "...اثنان", "...ثلاثة", "أربعة."],
            // Left-to-right text says nothing.
            &["...one", "...two", "...three", "four -"],
            // Marks alone, and an empty line.
            &["...", "-", "", "!?", "- -"],
        ] {
            assert_eq!(after_marking(texts), texts);
        }
        // Four against one tip it.
        let texts = ["...واحد", "...اثنان", "...ثلاثة", "...خمسة", "أربعة."];
        assert!(
            after_marking(&texts)
                .iter()
                .all(|text| text.starts_with(LEFT_TO_RIGHT_MARK))
        );
    }

    #[test]
    fn overrides_and_escapes_are_not_text() {
        assert_eq!(
            shown_text("{\\an8}a\\{b\\}c\\\u{2060}N{\\i1}d"),
            "a{b}c\\Nd"
        );
        assert_eq!(shown_text("a{never closed"), "a");
        assert_eq!(shown_text("end\\"), "end\\");
        assert_eq!(marked("{\\i1"), "{\\i1");
        assert_eq!(marked("{\\i1}{שלום"), "{\\i1}{שלום");
    }
}
