//! How the viewer's language and region write numbers, times and days. Bale took these from .NET until its pages asked
//! Windows themselves, and everybody is to read the same as before, so these are .NET's rules: Windows' ICU says it, but
//! for the region that the viewer has set up in Windows, whose own choices count.
//!
//! What ICU and Windows answer comes through [`Languages`].

mod clock;
mod day_text;
mod numbers;
#[cfg(test)]
mod tests;

pub use self::clock::clock;
pub use self::day_text::short_day;
pub use self::numbers::{Grouping, grouping};
use crate::dotnet::eq_ignore_case;

/// What Windows knows of languages and regions. A locale is named as in [`Locale::name`]. None: it doesn't know.
pub trait Languages {
    // ICU's

    /// Its own name for a locale.
    fn canonical(&self, name: &str) -> Option<String>;
    /// The locale that this one is a special case of; empty for a language without one.
    fn parent(&self, locale: &str) -> Option<String>;
    fn text(&self, locale: &str, text: Text) -> Option<String>;
    /// The digits in the last group of a number, and in those before it; 0: as in the last one.
    fn group_sizes(&self, locale: &str) -> Option<(i32, i32)>;
    /// ICU's names of the calendars that are in use there, the usual one first.
    fn calendars(&self, locale: &str) -> Vec<String>;
    /// The short names of a calendar's months.
    fn short_months(&self, locale: &str, calendar: &str, months: Months) -> Option<Vec<String>>;
    /// The month and the day of the month that a calendar has for a day, which is counted from 1970-01-01.
    fn month_and_day(&self, calendar: &str, day: i64) -> Option<(u32, u32)>;

    // The viewer's own, for the region that Windows is set to

    fn own_text(&self, locale: &str, text: OwnText) -> Option<String>;
    /// Windows' number (`CALID`) of the calendar.
    fn own_calendar(&self, locale: &str) -> Option<u32>;
}

/// What ICU has as a text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Text {
    ThousandsSeparator,
    Am,
    Pm,
    /// The patterns of a time without and with seconds, in ICU's letters.
    ShortTime,
    LongTime,
}

/// The same as Windows says it (`LOCALE_...` in the comments), which also has the sizes of the groups as a text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OwnText {
    /// `STHOUSAND`
    ThousandsSeparator,
    /// `SGROUPING`
    GroupSizes,
    /// `SAM`
    Am,
    /// `SPM`
    Pm,
    /// `SSHORTTIME`
    ShortTime,
    /// `STIMEFORMAT`
    LongTime,
}

/// Which of a month's names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Months {
    /// As it is written with a day.
    WithDay,
    Alone,
}

/// A language, in a region or not.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Locale {
    /// "de-AT"; empty: none that is known, and everything is written as in .NET's invariant culture.
    pub name: String,
    /// It is the region that Windows is set to, where the viewer's own choices count.
    pub is_own: bool,
}

/// The longest name of a locale that Windows has (`LOCALE_NAME_MAX_LENGTH`).
const LONGEST_NAME: usize = 85;

impl Locale {
    /// The region that Windows is set to, by the name it gives.
    pub fn of_region(languages: &dyn Languages, region: Option<&str>) -> Self {
        region.map_or_else(Self::default, |name| Self::find(languages, name, region))
    }

    /// The language that Windows' own texts are in. `preferred`: the viewer's languages as Windows gives them, each with a
    /// NUL behind it, and one more at the end. Without them the region's counts.
    pub fn of_language(
        languages: &dyn Languages,
        preferred: Option<&str>,
        region: Option<&str>,
    ) -> Self {
        let Some(preferred) = preferred else {
            return Self::of_region(languages, region);
        };
        // .NET takes the whole list for one name. ICU stops at the first NUL, but a long list is no name at all.
        if preferred.encode_utf16().count() > LONGEST_NAME {
            return Self::default();
        }
        let first = preferred.split('\0').next().unwrap_or_default();
        Self::find(languages, first, region)
    }

    fn find(languages: &dyn Languages, name: &str, region: Option<&str>) -> Self {
        let is_name = !name.is_empty() && !eq_ignore_case(Some(name), "und");
        let name = Some(name).filter(|_| is_name);
        let name = name.and_then(|name| languages.canonical(name));
        let name = name.unwrap_or_default();
        let is_own = !name.is_empty() && region == Some(&name);
        Self { name, is_own }
    }

    /// Its name, then that of each language it is a special case of: for [`calendar_locale::find`](crate::calendar_locale::find).
    pub fn chain(&self, languages: &dyn Languages) -> Vec<String> {
        let mut chain = Vec::new();
        let mut name = self.name.clone();
        while !name.is_empty() && !chain.contains(&name) {
            let parent = parent(languages, &name);
            chain.push(name);
            name = parent;
        }
        chain
    }
}

/// ICU leads from every Chinese to "zh". .NET keeps the script in between, which is what tells the two apart.
fn parent(languages: &dyn Languages, name: &str) -> String {
    let parent = languages.parent(name).unwrap_or_default();
    let script = match name {
        _ if parent != "zh" => None,
        "zh-CN" | "zh-SG" => Some("zh-Hans"),
        "zh-HK" | "zh-MO" | "zh-TW" => Some("zh-Hant"),
        _ if name.starts_with("zh-Hans-") => Some("zh-Hans"),
        _ if name.starts_with("zh-Hant-") => Some("zh-Hant"),
        _ => None,
    };
    script.map_or(parent, str::to_owned)
}
