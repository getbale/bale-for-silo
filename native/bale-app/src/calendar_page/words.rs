//! The Calendar's texts in the viewer's language.

use bale_core::calendar_calls::clock::{Clock, Region};
use bale_core::calendar_locale::{self as locale, CalendarCopy, DateText, Label};
use bale_core::calendar_view::civil;

pub struct Words {
    /// The language, and how its region writes a time.
    pub clock: Clock,
}

impl Words {
    /// `languages`: the viewer's own, then what it falls back to.
    pub fn new(languages: &[String]) -> Self {
        Self {
            clock: Clock {
                locale: locale::find(languages.iter().map(String::as_str)),
                region: Region::default(),
            },
        }
    }

    fn copy(&self) -> &'static CalendarCopy {
        self.clock.copy()
    }

    pub fn label(&self, label: Label) -> &'static str {
        locale::label(self.copy(), label)
    }

    /// `day` is a day number (bale-core's calendar_view.rs).
    pub fn date(&self, text: DateText, day: i32) -> String {
        String::from_utf16_lossy(&locale::date_text(self.copy(), text, day))
    }

    /// The language writes the year before the month.
    pub fn is_year_first(&self) -> bool {
        locale::year_first(self.copy())
    }

    /// "Nothing scheduled for {date}.": the text before the date, the date, the text after it.
    pub fn empty_day(&self, day: i32) -> (String, String, String) {
        let text = self.label(Label::Empty);
        let (before, after) = text.split_once("{date}").unwrap_or((text, ""));
        let date = self.date(DateText::FullDate, day);
        (before.to_owned(), date, after.to_owned())
    }

    /// The years the month picker shows on its last level.
    pub fn decade(&self, day: i32) -> String {
        let first = civil(day).year / 10 * 10;
        format!("{first} – {}", first + 9)
    }
}
