//! A day as .NET writes "MMM d": its month's short name and its number, on the calendar that the viewer's region goes by.

use super::{Languages, Locale, Months};
use crate::calendar_view::{Civil, civil};

const ENGLISH_MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// 1970-01-01 as a day number of `calendar_view`.
const UNIX_DAY: i64 = 719_162;

const GREGORIAN: &str = "gregorian";

/// The calendars that .NET has, by ICU's names.
struct Calendar {
    /// Windows' numbers (`CALID`).
    numbers: &'static [u32],
    /// ICU's name of the calendar whose months it names.
    names: &'static str,
    /// The same of the one that counts its months and days; None: they are the Gregorian ones.
    counts: Option<&'static str>,
}

const CALENDARS: [Calendar; 8] = [
    Calendar {
        numbers: &[1, 2, 9, 10, 11, 12],
        names: GREGORIAN,
        counts: None,
    },
    Calendar {
        numbers: &[3],
        names: "japanese",
        counts: None,
    },
    Calendar {
        numbers: &[4],
        names: "roc",
        counts: None,
    },
    Calendar {
        numbers: &[5],
        names: "dangi",
        counts: None,
    },
    Calendar {
        numbers: &[7],
        names: "buddhist",
        counts: None,
    },
    // .NET goes by its rule with fixed leap years.
    Calendar {
        numbers: &[6],
        names: "islamic",
        counts: Some("islamic-tbla"),
    },
    Calendar {
        numbers: &[22],
        names: "persian",
        counts: Some("persian"),
    },
    Calendar {
        numbers: &[23],
        names: "islamic-umalqura",
        counts: Some("islamic-umalqura"),
    },
];

/// `day`: counted from 1970-01-01, where the viewer is.
pub fn short_day(languages: &dyn Languages, locale: &Locale, day: i64) -> Option<String> {
    let calendar = calendar(languages, locale);
    let (month, of_month) = match calendar.counts {
        Some(counts) => languages.month_and_day(counts, day)?,
        None => {
            let Civil { month, day, .. } = civil(i32::try_from(day + UNIX_DAY).ok()?);
            (u32::try_from(month).ok()?, u32::try_from(day).ok()?)
        }
    };
    let at = usize::try_from(month.checked_sub(1)?).ok()?;
    let name = if locale.name.is_empty() {
        (*ENGLISH_MONTHS.get(at)?).to_owned()
    } else {
        month_name(languages, &locale.name, calendar.names, at)?
    };
    Some(format!("{name} {of_month}"))
}

/// The calendar that the viewer chose for the region that Windows is set to, or the usual one there.
fn calendar(languages: &dyn Languages, locale: &Locale) -> &'static Calendar {
    let known = |found: &dyn Fn(&Calendar) -> bool| CALENDARS.iter().find(|known| found(known));
    let own = || {
        let number = languages.own_calendar(&locale.name)?;
        known(&|calendar| calendar.numbers.contains(&number))
    };
    let usual = || {
        let names = languages.calendars(&locale.name);
        let mut found = names
            .iter()
            .filter_map(|name| known(&|calendar| calendar.names == name));
        found.next()
    };
    let own = if locale.is_own { own() } else { None };
    own.or_else(usual).unwrap_or(&CALENDARS[0])
}

fn month_name(
    languages: &dyn Languages,
    locale: &str,
    calendar: &str,
    at: usize,
) -> Option<String> {
    let names = |months| {
        let names = languages.short_months(locale, calendar, months)?;
        names
            .first()
            .is_some_and(|first| !first.is_empty())
            .then_some(names)
    };
    match names(Months::WithDay).or_else(|| names(Months::Alone)) {
        Some(names) => names.get(at).cloned(),
        None => ENGLISH_MONTHS.get(at).map(|name| (*name).to_owned()),
    }
}
