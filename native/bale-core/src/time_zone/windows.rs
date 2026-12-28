//! Windows' rules for time zones: what it says of the one it is set to, and what its registry has of each
//! (`SOFTWARE\Microsoft\Windows NT\CurrentVersion\Time Zones`).

use super::rules::{On, Rule, Switch};
use super::{MINUTE, SECOND, TimeZone};

/// Windows' `SYSTEMTIME` where it says when the clock changes. A year means that one alone, and otherwise `day` is a week.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SwitchDate {
    pub year: u16,
    /// 0: the clock never changes.
    pub month: u16,
    /// 0: Sunday.
    pub weekday: u16,
    pub day: u16,
    pub hour: u16,
    pub minute: u16,
    pub second: u16,
    pub milliseconds: u16,
}

/// The registry's `TZI`. The biases are minutes that UTC is ahead of the zone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ZoneRule {
    pub bias: i32,
    pub standard_bias: i32,
    pub daylight_bias: i32,
    /// When standard time begins, and daylight saving time.
    pub standard: SwitchDate,
    pub daylight: SwitchDate,
}

impl ZoneRule {
    const SIZE: usize = 44;

    /// None: it has another size.
    pub fn read(bytes: &[u8]) -> Option<Self> {
        let bytes: &[u8; Self::SIZE] = bytes.try_into().ok()?;
        let number = |at: usize| {
            i32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
        };
        let date = |at: usize| {
            let part = |index: usize| {
                u16::from_le_bytes([bytes[at + index * 2], bytes[at + index * 2 + 1]])
            };
            SwitchDate {
                year: part(0),
                month: part(1),
                weekday: part(2),
                day: part(3),
                hour: part(4),
                minute: part(5),
                second: part(6),
                milliseconds: part(7),
            }
        };
        Some(Self {
            bias: number(0),
            standard_bias: number(4),
            daylight_bias: number(8),
            standard: date(12),
            daylight: date(28),
        })
    }
}

/// What the registry has of a time zone.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ZoneEntry {
    /// None: there is none, or it can't be read.
    pub rule: Option<ZoneRule>,
    /// Its English name (`Std`).
    pub standard_name: String,
    /// The key `Dynamic DST`: the rules of single years. None: there is no such key.
    pub years: Option<YearRules>,
}

/// None: such a value isn't there, or can't be read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct YearRules {
    /// `FirstEntry` and `LastEntry`. The first one's rule counts for all years before it too, the last one's for all after it.
    pub first: Option<i32>,
    pub last: Option<i32>,
    /// One for each of the years from the first to the last.
    pub rules: Vec<Option<ZoneRule>>,
}

/// The time zone that Windows is set to (`GetDynamicTimeZoneInformation`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LocalZone {
    /// Its name in the registry; empty when Windows doesn't know it.
    pub key: String,
    /// "Adjust for daylight saving time automatically" is off.
    pub is_fixed: bool,
    pub standard_name: String,
    pub rule: ZoneRule,
}

pub trait Registry {
    /// The names of all time zones.
    fn zones(&self) -> Vec<String>;
    fn zone(&self, name: &str) -> Option<ZoneEntry>;
}

const FIRST_YEAR: i64 = 1;
const LAST_YEAR: i64 = 9999;

/// What a zone is called that nothing is known of.
const NAMELESS: &str = "Local";

impl TimeZone {
    /// The time zone that Windows is set to. None: it can't say, which makes it UTC.
    pub fn local(zone: Option<&LocalZone>, registry: &dyn Registry) -> Self {
        let Some(zone) = zone else {
            return Self::nameless();
        };
        let is_named = !zone.key.is_empty();
        let named = is_named.then(|| Self::find(&zone.key, registry)).flatten();
        if let Some(mut named) = named {
            if zone.is_fixed {
                named.rules.clear();
            }
            return named;
        }
        let names = registry.zones();
        let same = names.iter().find(|name| zone.is(name, registry));
        same.and_then(|name| Self::find(name, registry))
            .or_else(|| Self::of_rule(zone))
            .unwrap_or_else(Self::nameless)
    }

    fn nameless() -> Self {
        Self {
            id: NAMELESS.to_owned(),
            base: 0,
            rules: Vec::new(),
        }
    }

    /// One that is in the registry. None: it isn't, or what is there makes no sense.
    pub fn find(name: &str, registry: &dyn Registry) -> Option<Self> {
        let entry = registry.zone(name)?;
        let usual = entry.rule?;
        let base = -i64::from(usual.bias);
        let rules = match &entry.years {
            None => vec![rule(&usual, base, FIRST_YEAR, LAST_YEAR)],
            Some(years) => years.read(base)?,
        };
        Self::checked(name.to_owned(), base, rules.into_iter().collect())
    }

    /// Err: a rule makes no sense.
    fn checked(id: String, base: i64, rules: Result<Vec<Option<Rule>>, Senseless>) -> Option<Self> {
        let rules: Vec<_> = rules.ok()?.into_iter().flatten().collect();
        let is_real = |offset: i64| offset.abs() <= LARGEST_OFFSET;
        let is_right = |rule: &Rule| is_real(base + rule.full_delta());
        (is_real(base) && rules.iter().all(is_right)).then_some(Self { id, base, rules })
    }

    /// What Windows says of the zone it is set to, without the registry. Daylight saving time that makes no sense is left out.
    fn of_rule(zone: &LocalZone) -> Option<Self> {
        let base = -i64::from(zone.rule.bias);
        let id = match zone.standard_name.as_str() {
            "" => NAMELESS.to_owned(),
            name => name.to_owned(),
        };
        let rules = rule(&zone.rule, base, FIRST_YEAR, LAST_YEAR).map(|rule| vec![rule]);
        Self::checked(id.clone(), base, rules).or_else(|| Self::checked(id, base, Ok(Vec::new())))
    }
}

impl LocalZone {
    /// The registry has this zone under this name. Windows gives the name of daylight saving time in place of the zone's own at
    /// times, so that one doesn't count.
    fn is(&self, name: &str, registry: &dyn Registry) -> bool {
        let Some(entry) = registry.zone(name) else {
            return false;
        };
        let Some(rule) = entry.rule else {
            return false;
        };
        let (own, never_changes) = (&self.rule, self.rule.daylight == self.rule.standard);
        let is_same = (own.bias, own.standard_bias, own.standard)
            == (rule.bias, rule.standard_bias, rule.standard);
        let is_same_in_summer =
            (own.daylight_bias, own.daylight) == (rule.daylight_bias, rule.daylight);
        is_same && (never_changes || is_same_in_summer) && entry.standard_name == self.standard_name
    }
}

/// Something in a rule is no date, or no offset.
struct Senseless;

/// The farthest from UTC, in minutes.
const LARGEST_OFFSET: i64 = 14 * 60;

impl YearRules {
    /// None: a year is missing.
    fn read(&self, base: i64) -> Option<Vec<Result<Option<Rule>, Senseless>>> {
        let (first, last) = (self.first?, self.last?);
        if first == -1 || last == -1 || first > last {
            return None;
        }
        let of_year = |year: i32| {
            let at = usize::try_from(year.checked_sub(first)?).ok()?;
            let from = if year == first {
                FIRST_YEAR
            } else {
                year.into()
            };
            let to = if year == last { LAST_YEAR } else { year.into() };
            let found = self.rules.get(at)?.as_ref()?;
            Some(rule(found, base, from, to))
        };
        (first..=last).map(of_year).collect()
    }
}

/// Of the years from one to another. None: the zone's own offset is all there is to say.
fn rule(
    of: &ZoneRule,
    base: i64,
    first_year: i64,
    last_year: i64,
) -> Result<Option<Rule>, Senseless> {
    let base_delta = -i64::from(of.bias) - base;
    if !(FIRST_YEAR..=LAST_YEAR).contains(&first_year) || first_year > last_year {
        return Err(Senseless);
    }
    if of.standard.month == 0 {
        // A year without daylight saving time, from its first moment to its last.
        let new_year = |time| Switch {
            month: 1,
            on: On::Day(1),
            time,
        };
        return Ok((base_delta != 0).then(|| Rule {
            first_year,
            last_year,
            base_delta,
            daylight_delta: 0,
            start: new_year(0),
            end: new_year(1),
        }));
    }
    let (start, end) = (of.daylight.switch()?, of.standard.switch()?);
    if start == end {
        return Ok(None);
    }
    let (base_delta, daylight_delta) = in_range(base_delta, -i64::from(of.daylight_bias));
    if !(-23 * 60..=LARGEST_OFFSET).contains(&daylight_delta) {
        return Err(Senseless);
    }
    Ok(Some(Rule {
        first_year,
        last_year,
        base_delta,
        daylight_delta,
        start,
        end,
    }))
}

/// Where a country moved across the date line, a day of the daylight saving time belongs to the zone's own offset.
fn in_range(base_delta: i64, daylight_delta: i64) -> (i64, i64) {
    const DAY: i64 = 24 * 60;
    match daylight_delta {
        delta if delta > DAY / 2 => (base_delta + DAY, delta - DAY),
        delta if delta < -DAY / 2 => (base_delta - DAY, delta + DAY),
        delta => (base_delta, delta),
    }
}

impl SwitchDate {
    fn switch(&self) -> Result<Switch, Senseless> {
        let is_time =
            self.hour < 24 && self.minute < 60 && self.second < 60 && self.milliseconds < 1000;
        let is_day = if self.year == 0 {
            (1..=5).contains(&self.day) && self.weekday <= 6
        } else {
            (1..=31).contains(&self.day)
        };
        if !is_time || !is_day || !(1..=12).contains(&self.month) {
            return Err(Senseless);
        }
        // Each is far below 256 now.
        let (month, day) = (self.month as u8, self.day as u8);
        let on = match self.year {
            0 => On::Weekday {
                week: day,
                day: self.weekday as u8,
            },
            _ => On::Day(day),
        };
        let minutes = i64::from(self.hour) * 60 + i64::from(self.minute);
        let time =
            minutes * MINUTE + i64::from(self.second) * SECOND + i64::from(self.milliseconds);
        Ok(Switch { month, on, time })
    }
}
