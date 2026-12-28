//! How a time of day is written, in the letters of .NET's patterns: [`Region::time`] reads them.

use super::{Languages, Locale, OwnText, Text};
use crate::calendar_calls::clock::Region;

/// French in Canada writes "13 h 05 min 09 s", which has no separator to find.
const SEPARATED_BY_COLON: &str = "fr-CA";

/// The letters that stand for a part of the time.
const TIME_PARTS: [char; 4] = ['H', 'h', 'm', 's'];

pub fn clock(languages: &dyn Languages, locale: &Locale) -> Region {
    let name = &locale.name;
    if name.is_empty() {
        return Region {
            pattern: "HH:mm".to_owned(),
            separator: ":".to_owned(),
            am: "AM".to_owned(),
            pm: "PM".to_owned(),
        };
    }
    let own = |text| languages.own_text(name, text).unwrap_or_default();
    let icu = |text| languages.text(name, text).unwrap_or_default();
    let (pattern, with_seconds) = if locale.is_own {
        (own(OwnText::ShortTime), escaped(&own(OwnText::LongTime)))
    } else {
        (
            net_pattern(&icu(Text::ShortTime)),
            net_pattern(&icu(Text::LongTime)),
        )
    };
    let (am, pm) = if locale.is_own {
        (own(OwnText::Am), own(OwnText::Pm))
    } else {
        (icu(Text::Am), icu(Text::Pm))
    };
    let separator = match name.as_str() {
        SEPARATED_BY_COLON => ":".to_owned(),
        _ => separator(&with_seconds),
    };
    Region {
        pattern,
        separator,
        am,
        pm,
    }
}

/// ICU's pattern in .NET's letters: one "tt" for every kind of AM and PM, and no other letters than those of hours, minutes and
/// seconds. A backslash quotes in .NET's, and two quotes are one quote in ICU's.
fn net_pattern(icu: &str) -> String {
    let mut pattern = String::new();
    let mut symbols = icu.chars().peekable();
    let mut is_quoted = false;
    let mut has_half = false;
    while let Some(symbol) = symbols.next() {
        match symbol {
            '\\' => pattern.push_str(r"\\"),
            '\'' if symbols.next_if_eq(&'\'').is_some() => pattern.push_str(r"\'"),
            '\'' => {
                is_quoted = !is_quoted;
                pattern.push('\'');
            }
            _ if is_quoted || TIME_PARTS.contains(&symbol) => pattern.push(symbol),
            'a' | 'b' | 'B' if !has_half => {
                has_half = true;
                pattern.push_str("tt");
            }
            _ if symbol.is_ascii_alphabetic() => {}
            _ => pattern.push(symbol),
        }
    }
    pattern
}

/// Windows' pattern in .NET's: a quote in a quoted text is written twice there, and a backslash is an ordinary letter.
fn escaped(windows: &str) -> String {
    let mut pattern = String::new();
    let mut symbols = windows.chars().peekable();
    let mut is_quoted = false;
    while let Some(symbol) = symbols.next() {
        match symbol {
            '\'' if is_quoted && symbols.next_if_eq(&'\'').is_some() => pattern.push_str(r"\'"),
            '\'' => {
                is_quoted = !is_quoted;
                pattern.push('\'');
            }
            '\\' => pattern.push_str(r"\\"),
            _ => pattern.push(symbol),
        }
    }
    pattern
}

/// What stands between the first two parts of the time.
fn separator(pattern: &str) -> String {
    let pattern: Vec<char> = pattern.chars().collect();
    let Some(first) = time_part(&pattern, 0) else {
        return String::new();
    };
    let repeats = pattern[first..]
        .iter()
        .take_while(|symbol| **symbol == pattern[first]);
    let start = first + repeats.count();
    time_part(&pattern, start).map_or_else(String::new, |end| unquoted(&pattern[start..end]))
}

/// Where the next part of the time is, outside quoted texts.
fn time_part(pattern: &[char], from: usize) -> Option<usize> {
    let mut is_quoted = false;
    let mut at = from;
    while let Some(symbol) = pattern.get(at) {
        match symbol {
            _ if !is_quoted && TIME_PARTS.contains(symbol) => return Some(at),
            '\\' if matches!(pattern.get(at + 1), Some('\'' | '\\')) => at += 1,
            '\'' => is_quoted = !is_quoted,
            _ => {}
        }
        at += 1;
    }
    None
}

fn unquoted(text: &[char]) -> String {
    let mut plain = String::new();
    let mut symbols = text.iter();
    while let Some(symbol) = symbols.next() {
        match symbol {
            '\'' => {}
            '\\' => plain.extend(symbols.next()),
            _ => plain.push(*symbol),
        }
    }
    plain
}
