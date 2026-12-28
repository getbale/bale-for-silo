//! ICU, which Windows has as icu.dll: what it knows of languages and regions ([`Languages`]), and of time zones. .NET, which
//! the C# side of the app runs on, takes it from there too, and asks it in the same way. It is looked up as the app runs, and
//! all functions are there or none.

use std::ffi::{CStr, CString, c_char, c_void};
use std::ptr::{null, null_mut};

use bale_core::region_formats::{Months, Text};

type Code = i32;
type Object = *mut c_void;

/// `UDateFormatStyle`, `UDateFormatSymbolType`, `UNumberFormatStyle` and the others that a call here needs.
const NO_DATE: i32 = -1;
const MEDIUM: i32 = 2;
const SHORT: i32 = 3;
const SHORT_MONTHS: i32 = 2;
const HALVES_OF_THE_DAY: i32 = 5;
const STANDALONE_SHORT_MONTHS: i32 = 11;
const DECIMAL: i32 = 1;
const GROUPING_SEPARATOR: i32 = 1;
const GROUPING_SIZE: i32 = 10;
const SECONDARY_GROUPING_SIZE: i32 = 15;
const DEFAULT_CALENDAR: i32 = 0;
const MONTH: i32 = 2;
const DAY_OF_MONTH: i32 = 5;

const MILLISECONDS_A_DAY: f64 = 86_400_000.0;

/// The longest text here, in UTF-16.
const TEXT: usize = 256;
/// The longest name of a locale (`ULOC_FULLNAME_CAPACITY`).
const NAME: usize = 157;

macro_rules! functions {
    ($($name:ident: fn($($argument:ty),*) $(-> $result:ty)?;)*) => {
        /// By ICU's own names.
        #[derive(Clone, Copy)]
        #[allow(non_snake_case)]
        pub struct Icu {
            $($name: unsafe extern "C" fn($($argument),*) $(-> $result)?,)*
        }

        impl Icu {
            /// # Safety
            /// `find` gives ICU's function of a name, which stays callable until the process ends, or null.
            pub unsafe fn load(find: impl Fn(&CStr) -> *const c_void) -> Option<Self> {
                Some(Self {
                    $($name: {
                        let name = CString::new(stringify!($name)).ok()?;
                        let found = find(&name);
                        if found.is_null() {
                            return None;
                        }
                        // SAFETY: the function of this name has these arguments (ICU's headers; its C functions stay as they
                        // are from version to version).
                        unsafe {
                            std::mem::transmute::<
                                *const c_void,
                                unsafe extern "C" fn($($argument),*) $(-> $result)?,
                            >(found)
                        }
                    },)*
                })
            }
        }
    };
}

functions! {
    uloc_canonicalize: fn(*const c_char, *mut c_char, i32, *mut Code) -> i32;
    uloc_getName: fn(*const c_char, *mut c_char, i32, *mut Code) -> i32;
    uloc_getParent: fn(*const c_char, *mut c_char, i32, *mut Code) -> i32;
    uloc_setKeywordValue: fn(*const c_char, *const c_char, *mut c_char, i32, *mut Code) -> i32;
    unum_open: fn(i32, *const u16, i32, *const c_char, *mut c_void, *mut Code) -> Object;
    unum_getSymbol: fn(Object, i32, *mut u16, i32, *mut Code) -> i32;
    unum_getAttribute: fn(Object, i32) -> i32;
    unum_close: fn(Object);
    udat_open: fn(i32, i32, *const c_char, *const u16, i32, *const u16, i32, *mut Code) -> Object;
    udat_toPattern: fn(Object, i8, *mut u16, i32, *mut Code) -> i32;
    udat_setCalendar: fn(Object, Object);
    udat_countSymbols: fn(Object, i32) -> i32;
    udat_getSymbols: fn(Object, i32, i32, *mut u16, i32, *mut Code) -> i32;
    udat_close: fn(Object);
    ucal_open: fn(*const u16, i32, *const c_char, i32, *mut Code) -> Object;
    ucal_setMillis: fn(Object, f64, *mut Code);
    ucal_get: fn(Object, i32, *mut Code) -> i32;
    ucal_close: fn(Object);
    ucal_getKeywordValuesForLocale: fn(*const c_char, *const c_char, i8, *mut Code) -> Object;
    ucal_getTimeZoneIDForWindowsID: fn(*const u16, i32, *const c_char, *mut u16, i32, *mut Code) -> i32;
    uenum_next: fn(Object, *mut i32, *mut Code) -> *const c_char;
    uenum_close: fn(Object);
}

/// Something that ICU made, and closes.
struct Open {
    object: Object,
    close: unsafe extern "C" fn(Object),
}

impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: it is open, and closed only here.
        unsafe { (self.close)(self.object) };
    }
}

impl Open {
    fn new(code: Code, object: Object, close: unsafe extern "C" fn(Object)) -> Option<Self> {
        if object.is_null() {
            return None;
        }
        let open = Self { object, close };
        is_done(code).then_some(open)
    }
}

/// A warning is a negative code.
fn is_done(code: Code) -> bool {
    code <= 0
}

/// What `write` put into the buffer it was given, unless it says that this went wrong.
fn text(write: impl FnOnce(*mut u16, i32, *mut Code) -> i32) -> Option<String> {
    let mut buffer = [0_u16; TEXT];
    let mut code = 0;
    write(buffer.as_mut_ptr(), TEXT as i32, &mut code);
    let length = buffer.iter().position(|unit| *unit == 0)?;
    is_done(code).then(|| String::from_utf16_lossy(&buffer[..length]))
}

/// The same for the name of a locale.
fn name(write: impl FnOnce(*mut c_char, i32, *mut Code) -> i32) -> Option<CString> {
    let mut buffer = [0_u8; NAME];
    let mut code = 0;
    write(buffer.as_mut_ptr().cast(), NAME as i32, &mut code);
    let name = CStr::from_bytes_until_nul(&buffer).ok()?;
    is_done(code).then(|| name.to_owned())
}

/// As Windows writes it.
fn with_hyphens(name: &CStr) -> Option<String> {
    Some(name.to_str().ok()?.replace('_', "-"))
}

impl Icu {
    /// ICU's own form of a name, which its other functions get.
    fn locale(&self, locale: &str) -> Option<CString> {
        let locale = CString::new(locale).ok()?;
        // SAFETY: a text with its end, and a buffer with its length; so in every call below.
        name(|to, size, code| unsafe { (self.uloc_getName)(locale.as_ptr(), to, size, code) })
    }

    pub fn canonical(&self, locale: &str) -> Option<String> {
        let locale = CString::new(locale).ok()?;
        // SAFETY: as above.
        let found = name(|to, size, code| unsafe {
            (self.uloc_canonicalize)(locale.as_ptr(), to, size, code)
        });
        with_hyphens(&found?)
    }

    pub fn parent(&self, locale: &str) -> Option<String> {
        let locale = self.locale(locale)?;
        // SAFETY: as above.
        let found = name(|to, size, code| unsafe {
            (self.uloc_getParent)(locale.as_ptr(), to, size, code)
        });
        with_hyphens(&found?)
    }

    pub fn text(&self, locale: &str, which: Text) -> Option<String> {
        match which {
            Text::ThousandsSeparator => {
                let numbers = self.numbers(locale)?;
                // SAFETY: `numbers` is open.
                text(|to, size, code| unsafe {
                    (self.unum_getSymbol)(numbers.object, GROUPING_SEPARATOR, to, size, code)
                })
            }
            Text::ShortTime => self.pattern(locale, SHORT),
            Text::LongTime => self.pattern(locale, MEDIUM),
            Text::Am => self.symbol(&self.dates(locale, MEDIUM, MEDIUM)?, HALVES_OF_THE_DAY, 0),
            Text::Pm => self.symbol(&self.dates(locale, MEDIUM, MEDIUM)?, HALVES_OF_THE_DAY, 1),
        }
    }

    pub fn group_sizes(&self, locale: &str) -> Option<(i32, i32)> {
        let numbers = self.numbers(locale)?;
        // SAFETY: `numbers` is open.
        let size = |which| unsafe { (self.unum_getAttribute)(numbers.object, which) };
        Some((size(GROUPING_SIZE), size(SECONDARY_GROUPING_SIZE)))
    }

    pub fn calendars(&self, locale: &str) -> Vec<String> {
        let found = || {
            let locale = self.locale(locale)?;
            let mut code = 0;
            // SAFETY: two texts with their ends.
            let names = unsafe {
                (self.ucal_getKeywordValuesForLocale)(
                    c"calendar".as_ptr(),
                    locale.as_ptr(),
                    1,
                    &mut code,
                )
            };
            Open::new(code, names, self.uenum_close)
        };
        let Some(names) = found() else {
            return Vec::new();
        };
        let next = || {
            let mut code = 0;
            // SAFETY: `names` is open. The text it gives is there until the next call.
            unsafe {
                let next = (self.uenum_next)(names.object, null_mut(), &mut code);
                (is_done(code) && !next.is_null())
                    .then(|| CStr::from_ptr(next).to_string_lossy().into_owned())
            }
        };
        std::iter::from_fn(next).collect()
    }

    pub fn short_months(
        &self,
        locale: &str,
        calendar: &str,
        months: Months,
    ) -> Option<Vec<String>> {
        let dates = self.dates(locale, MEDIUM, MEDIUM)?;
        let calendar = self.calendar(locale, calendar)?;
        let which = match months {
            Months::WithDay => SHORT_MONTHS,
            Months::Alone => STANDALONE_SHORT_MONTHS,
        };
        // SAFETY: both are open; `dates` takes a copy of the calendar.
        let count = unsafe {
            (self.udat_setCalendar)(dates.object, calendar.object);
            (self.udat_countSymbols)(dates.object, which)
        };
        (0..count)
            .map(|index| self.symbol(&dates, which, index))
            .collect()
    }

    pub fn month_and_day(&self, calendar: &str, day: i64) -> Option<(u32, u32)> {
        let calendar = self.calendar("en", calendar)?;
        let mut code = 0;
        // SAFETY: `calendar` is open; so below.
        unsafe {
            (self.ucal_setMillis)(calendar.object, day as f64 * MILLISECONDS_A_DAY, &mut code);
        }
        // SAFETY: as above.
        let mut get = |field| unsafe { (self.ucal_get)(calendar.object, field, &mut code) };
        let (month, day) = (get(MONTH) + 1, get(DAY_OF_MONTH));
        is_done(code).then_some((month.try_into().ok()?, day.try_into().ok()?))
    }

    /// The name that the internet has for a time zone of Windows'.
    pub fn iana_zone(&self, windows: &str) -> Option<String> {
        let id: Vec<u16> = windows.encode_utf16().collect();
        let length = i32::try_from(id.len()).ok()?;
        // SAFETY: a text with its length. Without a region it is the one that stands for the whole zone.
        let found = text(|to, size, code| unsafe {
            (self.ucal_getTimeZoneIDForWindowsID)(id.as_ptr(), length, null(), to, size, code)
        });
        found.filter(|id| !id.is_empty())
    }

    fn numbers(&self, locale: &str) -> Option<Open> {
        let locale = self.locale(locale)?;
        let mut code = 0;
        // SAFETY: no pattern, and a text with its end.
        let numbers =
            unsafe { (self.unum_open)(DECIMAL, null(), 0, locale.as_ptr(), null_mut(), &mut code) };
        Open::new(code, numbers, self.unum_close)
    }

    fn dates(&self, locale: &str, time: i32, date: i32) -> Option<Open> {
        let locale = self.locale(locale)?;
        let mut code = 0;
        // SAFETY: the usual time zone, no pattern, and a text with its end.
        let dates = unsafe {
            (self.udat_open)(time, date, locale.as_ptr(), null(), 0, null(), 0, &mut code)
        };
        Open::new(code, dates, self.udat_close)
    }

    /// By UTC.
    fn calendar(&self, locale: &str, calendar: &str) -> Option<Open> {
        const UTC: [u16; 3] = [b'U' as u16, b'T' as u16, b'C' as u16];
        let locale = self.locale(locale)?;
        let calendar = CString::new(calendar).ok()?;
        let locale = name(|to, size, code| {
            let bytes = locale.as_bytes_with_nul();
            // SAFETY: `to` has room for `size` bytes, which no name of a locale is longer than.
            unsafe {
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), to.cast(), bytes.len());
                (self.uloc_setKeywordValue)(c"calendar".as_ptr(), calendar.as_ptr(), to, size, code)
            }
        })?;
        let mut code = 0;
        // SAFETY: a text with its length and one with its end.
        let calendar = unsafe {
            (self.ucal_open)(
                UTC.as_ptr(),
                3,
                locale.as_ptr(),
                DEFAULT_CALENDAR,
                &mut code,
            )
        };
        Open::new(code, calendar, self.ucal_close)
    }

    fn pattern(&self, locale: &str, style: i32) -> Option<String> {
        let times = self.dates(locale, style, NO_DATE)?;
        // SAFETY: `times` is open.
        text(|to, size, code| unsafe { (self.udat_toPattern)(times.object, 0, to, size, code) })
    }

    fn symbol(&self, dates: &Open, which: i32, index: i32) -> Option<String> {
        // SAFETY: `dates` is open.
        text(|to, size, code| unsafe {
            (self.udat_getSymbols)(dates.object, which, index, to, size, code)
        })
    }
}
