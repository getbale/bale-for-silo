//! What Windows says of the viewer's language, region and time zone.

use std::ffi::{CStr, c_void};
use std::ptr::null;
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

use bale_core::region_formats::{Languages, Months, OwnText, Text};
use bale_core::time_zone::{LocalZone, Registry, SwitchDate, ZoneEntry, ZoneRule};
use windows::Win32::Foundation::SYSTEMTIME;
use windows::Win32::Globalization::{
    GetLocaleInfoEx, GetUserPreferredUILanguages, LOCALE_ICALENDARTYPE, LOCALE_NAME_SYSTEM_DEFAULT,
    LOCALE_RETURN_NUMBER, LOCALE_S1159, LOCALE_S2359, LOCALE_SGROUPING, LOCALE_SNAME,
    LOCALE_SSHORTTIME, LOCALE_STHOUSAND, LOCALE_STIMEFORMAT, MUI_LANGUAGE_NAME,
};
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows::Win32::System::Time::{
    DYNAMIC_TIME_ZONE_INFORMATION, GetDynamicTimeZoneInformation, TIME_ZONE_ID_INVALID,
};
use windows_core::{HSTRING, PCSTR, PCWSTR, PWSTR, w};

use super::Region;
use super::icu::Icu;
use super::registry;

/// `LOCALE_NAME_USER_DEFAULT`
const USERS_LOCALE: PCWSTR = PCWSTR::null();

/// The longest text that Windows has for a locale here, in UTF-16.
const TEXT: usize = 256;

/// Windows' part of the question for the viewer's region. ICU is loaded when it is first asked, and stays.
#[derive(Default)]
pub struct WindowsRegion {
    icu: OnceLock<Option<Icu>>,
}

impl WindowsRegion {
    fn icu(&self) -> Option<&Icu> {
        self.icu.get_or_init(load_icu).as_ref()
    }
}

/// None: this Windows has none, or an older one that lacks something.
fn load_icu() -> Option<Icu> {
    // SAFETY: Windows' own library, which stays loaded until the process ends.
    let library = unsafe { LoadLibraryExW(w!("icu.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) };
    let library = library.ok()?;
    let find = |name: &CStr| {
        // SAFETY: the library is loaded, and the name has its end.
        let found = unsafe { GetProcAddress(library, PCSTR(name.as_ptr().cast())) };
        found.map_or(null(), |found| found as *const c_void)
    };
    // SAFETY: `find` looks in ICU itself.
    unsafe { Icu::load(find) }
}

impl Region for WindowsRegion {
    fn name(&self) -> Option<String> {
        locale_text(USERS_LOCALE, LOCALE_SNAME)
            .or_else(|| locale_text(LOCALE_NAME_SYSTEM_DEFAULT, LOCALE_SNAME))
    }

    fn preferred_languages(&self) -> Option<String> {
        let (mut count, mut length) = (0, 0);
        // SAFETY: without a buffer it only says how long the list is.
        unsafe { GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, None, &mut length) }
            .ok()?;
        let mut list = vec![0_u16; usize::try_from(length).ok()?];
        let to = PWSTR(list.as_mut_ptr());
        // SAFETY: `list` has room for `length` units, and the call says how many it wrote.
        unsafe {
            GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, Some(to), &mut length)
        }
        .ok()?;
        list.truncate(usize::try_from(length).ok()?);
        Some(String::from_utf16_lossy(&list))
    }

    fn unix_ms(&self) -> i64 {
        let since = SystemTime::now().duration_since(UNIX_EPOCH);
        since.map_or(0, |since| since.as_millis() as i64)
    }

    fn time_zone(&self) -> Option<LocalZone> {
        let mut zone = DYNAMIC_TIME_ZONE_INFORMATION::default();
        // SAFETY: it writes into `zone`.
        if unsafe { GetDynamicTimeZoneInformation(&mut zone) } == TIME_ZONE_ID_INVALID {
            return None;
        }
        Some(LocalZone {
            key: until_nul(&zone.TimeZoneKeyName),
            is_fixed: zone.DynamicDaylightTimeDisabled,
            standard_name: until_nul(&zone.StandardName),
            rule: ZoneRule {
                bias: zone.Bias,
                standard_bias: zone.StandardBias,
                daylight_bias: zone.DaylightBias,
                standard: switch_date(&zone.StandardDate),
                daylight: switch_date(&zone.DaylightDate),
            },
        })
    }

    fn iana_zone(&self, windows: &str) -> Option<String> {
        self.icu()?.iana_zone(windows)
    }
}

impl Registry for WindowsRegion {
    fn zones(&self) -> Vec<String> {
        registry::zones()
    }

    fn zone(&self, name: &str) -> Option<ZoneEntry> {
        registry::zone(name)
    }
}

impl Languages for WindowsRegion {
    fn canonical(&self, name: &str) -> Option<String> {
        self.icu()?.canonical(name)
    }

    fn parent(&self, locale: &str) -> Option<String> {
        self.icu()?.parent(locale)
    }

    fn text(&self, locale: &str, text: Text) -> Option<String> {
        self.icu()?.text(locale, text)
    }

    fn group_sizes(&self, locale: &str) -> Option<(i32, i32)> {
        self.icu()?.group_sizes(locale)
    }

    fn calendars(&self, locale: &str) -> Vec<String> {
        self.icu()
            .map_or_else(Vec::new, |icu| icu.calendars(locale))
    }

    fn short_months(&self, locale: &str, calendar: &str, months: Months) -> Option<Vec<String>> {
        self.icu()?.short_months(locale, calendar, months)
    }

    fn month_and_day(&self, calendar: &str, day: i64) -> Option<(u32, u32)> {
        self.icu()?.month_and_day(calendar, day)
    }

    fn own_text(&self, locale: &str, text: OwnText) -> Option<String> {
        let which = match text {
            OwnText::ThousandsSeparator => LOCALE_STHOUSAND,
            OwnText::GroupSizes => LOCALE_SGROUPING,
            OwnText::Am => LOCALE_S1159,
            OwnText::Pm => LOCALE_S2359,
            OwnText::ShortTime => LOCALE_SSHORTTIME,
            OwnText::LongTime => LOCALE_STIMEFORMAT,
        };
        let locale = HSTRING::from(locale);
        locale_text(PCWSTR(locale.as_ptr()), which)
    }

    fn own_calendar(&self, locale: &str) -> Option<u32> {
        const NUMBER_IN_UTF16: usize = 2;
        let locale = HSTRING::from(locale);
        let mut number = [0_u16; NUMBER_IN_UTF16];
        let which = LOCALE_ICALENDARTYPE | LOCALE_RETURN_NUMBER;
        // SAFETY: a name with its end, and room for the 32 bits that it writes.
        let written = unsafe { GetLocaleInfoEx(&locale, which, Some(&mut number)) };
        (written != 0).then(|| u32::from(number[0]) | u32::from(number[1]) << 16)
    }
}

/// `locale` has its end, or is one of Windows' own values. The viewer's own choices count.
fn locale_text(locale: PCWSTR, which: u32) -> Option<String> {
    let mut text = [0_u16; TEXT];
    // SAFETY: the caller's promise for `locale`, and a buffer with its length.
    let written = unsafe { GetLocaleInfoEx(locale, which, Some(&mut text)) };
    (written > 0).then(|| until_nul(&text))
}

pub fn until_nul(text: &[u16]) -> String {
    let end = text.iter().position(|unit| *unit == 0);
    String::from_utf16_lossy(&text[..end.unwrap_or(text.len())])
}

fn switch_date(date: &SYSTEMTIME) -> SwitchDate {
    SwitchDate {
        year: date.wYear,
        month: date.wMonth,
        weekday: date.wDayOfWeek,
        day: date.wDay,
        hour: date.wHour,
        minute: date.wMinute,
        second: date.wSecond,
        milliseconds: date.wMilliseconds,
    }
}
