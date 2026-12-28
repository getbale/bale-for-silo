//! How the viewer's region writes numbers and times, and which day it is there. Bale goes by the region, the language and the time
//! zone that Windows had when they were first needed: each is asked once.

use std::sync::OnceLock;

use bale_core::calendar_calls::Offsets;
use bale_core::calendar_calls::clock::Region as Clock;
use bale_core::calendar_view::{Civil, civil};
use bale_core::catalog::wire::Date;
use bale_core::region_formats::{self, Grouping, Locale};
use bale_core::time_zone::TimeZone;

use super::Console;

#[derive(Default)]
pub struct Viewers {
    region: OnceLock<(Option<String>, Locale)>,
    language: OnceLock<Locale>,
    thousands: OnceLock<Grouping>,
    zone: OnceLock<TimeZone>,
    times: OnceLock<Times>,
}

/// How the time is told where the viewer is.
#[derive(Clone, Debug, PartialEq)]
pub struct Times {
    /// The time zone's name on the internet, or Windows' own when it has none.
    pub zone: String,
    pub offsets: Offsets,
    pub clock: Clock,
}

/// 1970-01-01 as a day number of `calendar_view`.
const UNIX_DAY: i64 = 719_162;

impl Console {
    /// The region that Windows is set to, by Windows' name and as its formats are known.
    fn region(&self) -> &(Option<String>, Locale) {
        self.viewers.region.get_or_init(|| {
            let windows = self.system.region();
            let name = windows.name();
            let locale = Locale::of_region(windows, name.as_deref());
            (name, locale)
        })
    }

    /// The language that Windows' own texts are in.
    fn language(&self) -> &Locale {
        self.viewers.language.get_or_init(|| {
            let windows = self.system.region();
            let preferred = windows.preferred_languages();
            Locale::of_language(windows, preferred.as_deref(), self.region().0.as_deref())
        })
    }

    fn zone(&self) -> &TimeZone {
        self.viewers.zone.get_or_init(|| {
            let windows = self.system.region();
            TimeZone::local(windows.time_zone().as_ref(), windows)
        })
    }

    pub fn thousands(&self) -> &Grouping {
        let windows = self.system.region();
        let grouping = || region_formats::grouping(windows, &self.region().1);
        self.viewers.thousands.get_or_init(grouping)
    }

    /// The day it is, counted from 1970-01-01.
    pub fn today(&self) -> i64 {
        self.zone().day_at(self.system.region().unix_ms())
    }

    /// The same day by its date.
    pub fn date(&self, day: i64) -> Date {
        let day = i32::try_from(day + UNIX_DAY).unwrap_or_default();
        let Civil { year, month, day } = civil(day);
        Date {
            year: year.into(),
            month: month.try_into().unwrap_or(1),
            day: day.try_into().unwrap_or(1),
        }
    }

    /// When this day begins, in Unix seconds.
    pub fn day_begins(&self, day: i64) -> i64 {
        self.zone().midnight(day).div_euclid(1000)
    }

    /// The first time this takes a while: the offsets are those of two hundred years.
    pub fn times(&self) -> &Times {
        self.viewers.times.get_or_init(|| {
            let (windows, zone) = (self.system.region(), self.zone());
            Times {
                zone: windows
                    .iana_zone(&zone.id)
                    .unwrap_or_else(|| zone.id.clone()),
                offsets: zone.offsets(),
                clock: region_formats::clock(windows, self.language()),
            }
        })
    }

    /// The viewer's language, then what it falls back to.
    pub fn languages(&self) -> Vec<String> {
        self.language().chain(self.system.region())
    }

    /// The month and the day of the month at a moment in Unix seconds.
    pub fn month_and_day(&self, seconds: i64) -> Option<(u32, u32)> {
        let day = self.zone().day_at(seconds.checked_mul(1000)?);
        let Civil { month, day, .. } = civil(i32::try_from(day + UNIX_DAY).ok()?);
        Some((month.try_into().ok()?, day.try_into().ok()?))
    }

    /// The day of a moment, as short as the viewer's region writes it. None: `time` can't be read.
    pub fn short_day(&self, time: &str) -> Option<String> {
        let zone = self.zone();
        let day = zone.day_at(zone.moment(time)?);
        region_formats::short_day(self.system.region(), &self.region().1, day)
    }
}
