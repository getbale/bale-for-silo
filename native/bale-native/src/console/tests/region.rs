//! A viewer in Austria whose Windows speaks French, and what Bale knows of them.

use std::sync::atomic::{AtomicI64, Ordering};

use bale_core::region_formats::{Languages, Months, OwnText, Text};
use bale_core::time_zone::{LocalZone, Registry, SwitchDate, ZoneEntry, ZoneRule};

use super::super::lock;
use super::super::system::Region;
use super::fake::{console, series_x};

const ZONE: &str = "W. Europe Standard Time";
/// 2026-07-15 21:59:59 UTC, in milliseconds: one second before midnight in Vienna.
const BEFORE_MIDNIGHT: i64 = 1_784_152_799_000;

pub struct Austria {
    pub now_ms: AtomicI64,
    /// How often Windows was asked who the viewer is.
    asked: std::sync::Mutex<Vec<&'static str>>,
}

impl Default for Austria {
    fn default() -> Self {
        Self {
            now_ms: AtomicI64::new(BEFORE_MIDNIGHT),
            asked: std::sync::Mutex::default(),
        }
    }
}

fn rule() -> ZoneRule {
    // The last Sunday of a month.
    let sunday = |month, hour| SwitchDate {
        month,
        day: 5,
        hour,
        ..SwitchDate::default()
    };
    ZoneRule {
        bias: -60,
        standard_bias: 0,
        daylight_bias: -60,
        standard: sunday(10, 3),
        daylight: sunday(3, 2),
    }
}

impl Region for Austria {
    fn name(&self) -> Option<String> {
        lock(&self.asked).push("region");
        Some("de-AT".to_owned())
    }

    fn preferred_languages(&self) -> Option<String> {
        lock(&self.asked).push("languages");
        Some("fr-FR\0de-AT\0\0".to_owned())
    }

    fn unix_ms(&self) -> i64 {
        self.now_ms.load(Ordering::Relaxed)
    }

    fn time_zone(&self) -> Option<LocalZone> {
        lock(&self.asked).push("zone");
        Some(LocalZone {
            key: ZONE.to_owned(),
            is_fixed: false,
            standard_name: ZONE.to_owned(),
            rule: rule(),
        })
    }

    fn iana_zone(&self, windows: &str) -> Option<String> {
        (windows == ZONE).then(|| "Europe/Berlin".to_owned())
    }
}

impl Registry for Austria {
    fn zones(&self) -> Vec<String> {
        vec![ZONE.to_owned()]
    }

    fn zone(&self, name: &str) -> Option<ZoneEntry> {
        (name == ZONE).then(|| ZoneEntry {
            rule: Some(rule()),
            standard_name: ZONE.to_owned(),
            years: None,
        })
    }
}

impl Languages for Austria {
    fn canonical(&self, name: &str) -> Option<String> {
        Some(name.to_owned())
    }

    fn parent(&self, locale: &str) -> Option<String> {
        Some(
            locale
                .split_once('-')
                .map_or("", |(parent, _)| parent)
                .to_owned(),
        )
    }

    fn text(&self, locale: &str, text: Text) -> Option<String> {
        assert_eq!(locale, "fr-FR", "the region's own come from Windows");
        let text = match text {
            Text::ThousandsSeparator => "\u{202f}",
            Text::Am => "AM",
            Text::Pm => "PM",
            Text::ShortTime => "HH:mm",
            Text::LongTime => "HH:mm:ss",
        };
        Some(text.to_owned())
    }

    fn group_sizes(&self, _: &str) -> Option<(i32, i32)> {
        Some((3, 0))
    }

    fn calendars(&self, _: &str) -> Vec<String> {
        vec!["gregorian".to_owned()]
    }

    fn short_months(&self, locale: &str, _: &str, _: Months) -> Option<Vec<String>> {
        assert_eq!(locale, "de-AT");
        Some((1..=12).map(|month| format!("{month}. Monat")).collect())
    }

    fn month_and_day(&self, _: &str, _: i64) -> Option<(u32, u32)> {
        None
    }

    fn own_text(&self, locale: &str, text: OwnText) -> Option<String> {
        assert_eq!(locale, "de-AT");
        let text = match text {
            OwnText::ThousandsSeparator => "'",
            OwnText::GroupSizes => "3;0",
            _ => return None,
        };
        Some(text.to_owned())
    }

    fn own_calendar(&self, _: &str) -> Option<u32> {
        Some(1)
    }
}

/// Numbers and days go by the region, the clock and the Calendar's words by the language.
#[test]
fn a_page_gets_the_viewers_region() {
    let (console, _, _) = console(series_x());
    assert_eq!(console.thousands().count(1_234), "1'234");
    let times = console.times();
    assert_eq!(times.zone, "Europe/Berlin");
    let clock = &times.clock;
    let clock = [&clock.pattern, &clock.separator, &clock.am, &clock.pm];
    assert_eq!(clock, ["HH:mm", ":", "AM", "PM"]);
    assert_eq!(console.languages(), ["fr-FR", "fr"]);
    assert_eq!(
        console.short_day("2026-07-15T21:59:59Z").as_deref(),
        Some("7. Monat 15")
    );
    assert_eq!(
        console.short_day("2026-07-15T22:00:00Z").as_deref(),
        Some("7. Monat 16")
    );
    assert_eq!(console.short_day("soon"), None);
    assert_eq!(console.month_and_day(1_784_152_799), Some((7, 15)));
    assert_eq!(console.month_and_day(1_784_152_800), Some((7, 16)));
}

#[test]
fn the_day_changes_at_the_viewers_midnight() {
    let (console, fake, _) = console(series_x());
    let today = console.today();
    let tomorrow = console.day_begins(today + 1);
    assert_eq!(tomorrow * 1000, BEFORE_MIDNIGHT + 1000);
    fake.region.now_ms.store(tomorrow * 1000, Ordering::Relaxed);
    assert_eq!(console.today(), today + 1);
}

/// As long as Bale runs, it goes by what counted when it was first needed.
#[test]
fn windows_is_asked_once_and_only_when_needed() {
    let (console, fake, _) = console(series_x());
    let asked = || lock(&fake.region.asked).clone();
    assert!(asked().is_empty());
    for _ in 0..2 {
        console.thousands();
        console.today();
    }
    assert_eq!(asked(), ["region", "zone"]);
    for _ in 0..2 {
        console.times();
        console.languages();
        console.short_day("2026-07-15");
    }
    assert_eq!(asked(), ["region", "zone", "languages"]);
}
