//! A time of day in the viewer's language and region.

use std::fmt::Write;

use serde::Deserialize;

use crate::calendar_locale::{self, CalendarCopy};

/// How the viewer's language and region write a time.
#[derive(Clone, Debug, Deserialize)]
pub struct Clock {
    /// The language's place in the table (`calendar_locale::find`).
    pub locale: usize,
    #[serde(flatten)]
    pub region: Region,
}

/// A region's own clock, from C#'s `CultureInfo`: its `ShortTimePattern`, `TimeSeparator`, `AMDesignator` and
/// `PMDesignator`.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Region {
    pub pattern: String,
    pub separator: String,
    pub am: String,
    pub pm: String,
}

impl Clock {
    pub fn copy(&self) -> &'static CalendarCopy {
        calendar_locale::copy(self.locale).unwrap_or_else(calendar_locale::english)
    }

    /// The language's own format, unless the region uses the other clock (12 or 24 hours): then the region's.
    pub fn time(&self, hour: u32, minute: u32) -> String {
        let utf16 = |text: &str| text.encode_utf16().collect::<Vec<_>>();
        // As C# decided it: also an "h" in the pattern's quoted text counts (French in Canada).
        let twelve_hour = self.region.pattern.contains('h');
        let (am, pm) = (utf16(&self.region.am), utf16(&self.region.pm));
        calendar_locale::time(self.copy(), hour, minute, twelve_hour, &am, &pm).map_or_else(
            || self.region.time(hour, minute),
            |text| String::from_utf16_lossy(&text),
        )
    }
}

impl Region {
    /// .NET's `ToString("t")`, for what a short time pattern has: hours, minutes, AM/PM, the separator and text.
    pub fn time(&self, hour: u32, minute: u32) -> String {
        let designator = if hour < 12 { &self.am } else { &self.pm };
        let mut text = String::new();
        let mut pattern = self.pattern.chars().peekable();
        while let Some(symbol) = pattern.next() {
            match symbol {
                'h' | 'H' | 'm' | 't' => {
                    let mut count = 1;
                    while pattern.next_if_eq(&symbol).is_some() {
                        count += 1;
                    }
                    let number = match symbol {
                        't' if count == 1 => {
                            text.extend(designator.chars().next());
                            continue;
                        }
                        't' => {
                            text.push_str(designator);
                            continue;
                        }
                        'h' => (hour + 11) % 12 + 1,
                        'H' => hour,
                        _ => minute,
                    };
                    let _ = write!(text, "{number:0width$}", width = count.min(2));
                }
                ':' => text.push_str(&self.separator),
                '\\' => text.extend(pattern.next()),
                quote @ ('\'' | '"') => {
                    while let Some(quoted) = pattern.next().filter(|quoted| *quoted != quote) {
                        let escaped = quoted == '\\';
                        text.extend(if escaped {
                            pattern.next()
                        } else {
                            Some(quoted)
                        });
                    }
                }
                _ => text.push(symbol),
            }
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A region whose clock no language's format is, so that its own pattern always counts.
    fn regional(pattern: &str, hour: u32, minute: u32) -> String {
        let region = Region {
            pattern: pattern.into(),
            separator: ".".into(),
            am: "vorm.".into(),
            pm: "nachm.".into(),
        };
        region.time(hour, minute)
    }

    #[test]
    fn a_region_writes_its_own_pattern() {
        for (pattern, expected) in [
            ("H:mm", "7.05|0.00|19.30"),
            ("HH:m", "07.5|00.0|19.30"),
            ("h:mm tt", "7.05 vorm.|12.00 vorm.|7.30 nachm."),
            ("hhh t", "07 v|12 v|07 n"),
            ("HH 'h' mm", "07 h 05|00 h 00|19 h 30"),
            (r#"H\h"m\"m""#, r#"7hm"m|0hm"m|19hm"m"#),
            (
                "tt\u{202f}h",
                "vorm.\u{202f}7|vorm.\u{202f}12|nachm.\u{202f}7",
            ),
        ] {
            let times = [(7, 5), (0, 0), (19, 30)].map(|(h, m)| regional(pattern, h, m));
            assert_eq!(times.join("|"), expected, "{pattern}");
        }
    }

    #[test]
    fn the_language_writes_its_own_clock_when_the_region_uses_the_same() {
        let clock = |pattern: &str, language: &str| Clock {
            locale: calendar_locale::find([language]),
            region: Region {
                pattern: pattern.into(),
                separator: ":".into(),
                am: "AM".into(),
                pm: "PM".into(),
            },
        };
        assert_eq!(clock("h:mm tt", "en").time(20, 5), "8:05 PM");
        assert_eq!(clock("HH:mm", "en").time(20, 5), "20:05");
        assert_eq!(clock("HH:mm", "de").time(8, 5), "08:05");
        // A place outside the table shows English.
        let mut unknown = clock("h:mm tt", "en");
        unknown.locale = usize::MAX;
        assert_eq!(unknown.time(8, 5), "8:05 AM");
    }
}
