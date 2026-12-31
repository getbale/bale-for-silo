//! A script as ass-rs reads it, with the text that it borrows.

use std::ptr::NonNull;

use ass_core::parser::ast::EventType;
use ass_core::parser::{Event as Line, Script, Section};

use crate::subs::schedule::{Event, Schedule, motion};

/// A parsed script and its text.
pub struct ParsedScript {
    /// Borrows `text`, so it goes first.
    script: Script<'static>,
    text: Text,
}

/// A text that stays where it is until it is dropped, wherever this goes.
struct Text(NonNull<str>);

impl Text {
    fn new(text: String) -> Self {
        Text(NonNull::from(Box::leak(text.into_boxed_str())))
    }

    fn get(&self) -> &str {
        // SAFETY: a leaked box that only Drop frees; nothing changes it.
        unsafe { self.0.as_ref() }
    }
}

impl Drop for Text {
    fn drop(&mut self) {
        // SAFETY: it was a box, and this is the only place that takes it back.
        drop(unsafe { Box::from_raw(self.0.as_ptr()) });
    }
}

impl ParsedScript {
    /// `None` for what libass doesn't take for a script: a file without a section of styles. ass-rs would show it in a default style.
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        let text = Text::new(String::from_utf8_lossy(bytes).into_owned());
        // SAFETY: the text stays in its place until `ParsedScript` drops it, after the script, and only `script` hands the script
        // out, with the borrow's real length.
        let borrowed: &'static str = unsafe { text.0.as_ref() };
        let script = Script::parse(borrowed).ok()?;
        let is_styles = |section: &Section<'_>| matches!(section, Section::Styles(_));
        let has_styles = script.sections().iter().any(is_styles);
        has_styles.then_some(ParsedScript { script, text })
    }

    pub fn script(&self) -> &Script<'_> {
        &self.script
    }

    /// What it was parsed from, for another renderer. Bytes that are not UTF-8 have been replaced.
    pub fn text(&self) -> &str {
        self.text.get()
    }

    /// The lines that can be shown: as libass, ass-rs shows no other kind of event.
    fn dialogue(&self) -> impl Iterator<Item = &Line<'_>> {
        let sections = self.script().sections().iter();
        let events = sections.filter_map(|section| match section {
            Section::Events(events) => Some(events),
            _ => None,
        });
        events
            .flatten()
            .filter(|event| event.event_type == EventType::Dialogue)
    }

    /// Number of events (dialogue lines).
    pub fn events(&self) -> u32 {
        u32::try_from(self.dialogue().count()).unwrap_or(u32::MAX)
    }

    /// When the picture changes, by the same rule as for libass.
    pub fn schedule(&self) -> Schedule {
        Schedule::new(self.dialogue().map(|line| {
            let start_ms = time_ms(line.start);
            Event {
                start_ms,
                duration_ms: time_ms(line.end) - start_ms,
                motion: motion(line.text.as_bytes(), line.effect.as_bytes()),
            }
        }))
    }
}

/// The milliseconds of `h:mm:ss.cc`, as libass and ass-rs read it to decide what is shown: four whole numbers of any size, and 0 when
/// one is missing. ass-rs's own `Event::start_time_cs` is stricter, and what decides is not public.
fn time_ms(text: &str) -> i64 {
    fn centiseconds(text: &str) -> Option<i64> {
        let (hours, rest) = whole_number(text)?;
        let (minutes, rest) = whole_number(rest.strip_prefix(':')?)?;
        let (seconds, rest) = whole_number(rest.strip_prefix(':')?)?;
        let (centiseconds, _) = whole_number(rest.strip_prefix('.')?)?;
        Some(((hours * 60 + minutes) * 60 + seconds) * 100 + centiseconds)
    }
    centiseconds(text).unwrap_or(0) * 10
}

/// The number that `text` starts with, as C reads an `int`, and what follows it.
fn whole_number(text: &str) -> Option<(i64, &str)> {
    let text = text.trim_start();
    let unsigned = text.strip_prefix(['-', '+']).unwrap_or(text);
    let rest = unsigned.trim_start_matches(|each: char| each.is_ascii_digit());
    let digits = &unsigned[..unsigned.len() - rest.len()];
    if digits.is_empty() {
        return None;
    }
    let size = digits.bytes().fold(0i64, |size, digit| {
        size.saturating_mul(10)
            .saturating_add((digit - b'0').into())
    });
    let number = if text.starts_with('-') { -size } else { size };
    Some((number.clamp(i32::MIN.into(), i32::MAX.into()), rest))
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::subs::Clock;
    use crate::subs::schedule::{Motion, Next};

    const EVENTS: &str = "[Events]
Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text
";
    const LINE: &str = "Dialogue: 0,0:00:01.00,0:00:02.00,Default,,0,0,0,,Line\n";

    fn script(events: &str) -> String {
        format!("[Script Info]\n\n[V4+ Styles]\n\n{EVENTS}{events}")
    }

    fn parsed(events: &str) -> ParsedScript {
        ParsedScript::parse(script(events).as_bytes()).expect("a script")
    }

    #[test]
    fn a_file_without_styles_is_no_script() {
        let without = format!("[Script Info]\n\n{EVENTS}{LINE}");
        for refused in ["", "not a script", &without] {
            let parsed = ParsedScript::parse(refused.as_bytes());
            assert!(parsed.is_none(), "{refused}");
        }
        for name in ["V4 Styles", "V4+ Styles"] {
            let text = format!("[{name}]\n\n{EVENTS}{LINE}");
            let parsed = ParsedScript::parse(text.as_bytes()).expect(name);
            assert_eq!(parsed.events(), 1, "{name}");
        }
    }

    #[test]
    fn it_can_move_with_its_text() {
        let moved = Box::new(parsed(LINE));
        assert_eq!(moved.text(), script(LINE));
        let shown = moved.dialogue().next().expect("a line");
        assert_eq!((shown.start, shown.text), ("0:00:01.00", "Line"));
    }

    #[test]
    fn a_mark_at_the_start_and_what_follows_a_null_dont_matter() {
        let text = format!("\u{FEFF}{}\0{LINE}", script(LINE));
        let parsed = ParsedScript::parse(text.as_bytes()).expect("a script");
        assert_eq!(parsed.events(), 1);
    }

    #[test]
    fn bytes_that_are_no_text_are_replaced() {
        let mut bytes = script("Dialogue: 0,0:00:01.00,0:00:02.00,Default,,0,0,0,,a").into_bytes();
        bytes.extend(b"\xFFb\n");
        let parsed = ParsedScript::parse(&bytes).expect("a script");
        assert!(parsed.text().ends_with("a\u{FFFD}b\n"));
        assert_eq!(parsed.events(), 1);
    }

    #[test]
    fn comments_are_no_events() {
        let parsed = parsed(&format!(
            "Comment: 0,0:00:05.00,0:00:06.00,Default,,0,0,0,,Note\n{LINE}"
        ));
        assert_eq!(parsed.events(), 1);
        let line = Event {
            start_ms: 1000,
            duration_ms: 1000,
            motion: Motion::Still,
        };
        assert_eq!(parsed.schedule(), Schedule::new([line]));
    }

    #[test]
    fn the_schedule_knows_what_moves() {
        let events = "Dialogue: 0,0:00:01.00,0:00:02.00,Default,,0,0,0,,Still
Dialogue: 0,0:00:05.00,0:00:06.00,Default,,0,0,0,,{\\fad(200,200)}Fades
Dialogue: 0,0:00:08.00,0:00:09.00,Default,,0,0,0,Banner;10,Scrolls
";
        let schedule = parsed(events).schedule();
        let next = |position_ms| {
            let clock = Clock {
                position_ms,
                rate: 1.0,
                playing: true,
            };
            schedule.next_with(position_ms, &clock, None)
        };
        let boundary = |at_ms, wall| Next::Boundary {
            at_ms,
            wall: Duration::from_millis(wall),
        };
        assert_eq!(next(0), boundary(1000, 1000));
        assert_eq!(next(1500), boundary(2000, 500));
        assert_eq!(next(5500), Next::EveryFrame);
        assert_eq!(next(8500), Next::EveryFrame);
        assert_eq!(next(9000), Next::Never);
    }

    /// The same cases as ass-rs's own test of what decides.
    #[test]
    fn times_are_read_as_ass_rs_reads_them() {
        for (text, centiseconds) in [
            ("1:02:03.45", 372_345),
            ("0:00:60.00", 6_000),
            ("99:99:99.99", 36_243_999),
            (" 0: 0: 1. 5x", 105),
            ("+0:+0:+9.+0", 900),
            ("0:00:00.6000", 6_000),
            ("0:-1:69.00", 900),
            ("-0:00:03.00", 300),
            ("0:00:-3.00", -300),
            ("2147483647:0:0.0", 773_094_112_920_000),
            ("99999999999999999999:0:0.0", 773_094_112_920_000),
            ("", 0),
            ("x", 0),
            ("0:00:09", 0),
            ("0:00:09.", 0),
            ("0:00 :09.00", 0),
            ("0:0:9:0", 0),
        ] {
            assert_eq!(time_ms(text), centiseconds * 10, "{text}");
        }
    }
}
