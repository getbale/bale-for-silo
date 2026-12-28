//! What .NET 11 wrote for 58 cultures (in every language that Bale is made for), and under Windows for the viewer's own region with
//! and without choices of their own: with the answers that ICU and Windows gave for them. All 907 cultures of .NET were compared
//! in the same way when these rules were written.

use std::collections::HashMap;

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use super::*;

#[derive(Deserialize)]
struct Samples {
    cultures: Vec<Culture>,
    regions: Vec<Region>,
}

#[derive(Deserialize)]
struct Culture {
    name: String,
    answers: Answers,
    dotnet: Expected,
}

/// The region that Windows is set to.
#[derive(Deserialize)]
struct Region {
    region: String,
    preferred: String,
    answers: Answers,
    dotnet: Expected,
}

#[derive(Deserialize)]
struct Expected {
    thousands: String,
    sizes: Vec<usize>,
    pattern: String,
    separator: String,
    am: String,
    pm: String,
    #[serde(default)]
    languages: Vec<String>,
    /// Counted from 1970-01-01, with their texts.
    days: Vec<(i64, String)>,
}

#[derive(Deserialize)]
struct Answers(HashMap<String, Value>);

impl Answers {
    /// Asking for anything else than what was recorded is wrong as well.
    fn get<T: DeserializeOwned>(&self, question: &str) -> T {
        let answer = self
            .0
            .get(question)
            .unwrap_or_else(|| panic!("asked: {question}"));
        serde_json::from_value(answer.clone()).unwrap()
    }
}

impl Languages for Answers {
    fn canonical(&self, name: &str) -> Option<String> {
        self.get(&format!("canonical {name}"))
    }

    fn parent(&self, locale: &str) -> Option<String> {
        self.get(&format!("parent {locale}"))
    }

    fn text(&self, locale: &str, text: Text) -> Option<String> {
        self.get(&format!("{text:?} {locale}"))
    }

    fn group_sizes(&self, locale: &str) -> Option<(i32, i32)> {
        self.get(&format!("group_sizes {locale}"))
    }

    fn calendars(&self, locale: &str) -> Vec<String> {
        self.get(&format!("calendars {locale}"))
    }

    fn short_months(&self, locale: &str, calendar: &str, months: Months) -> Option<Vec<String>> {
        self.get(&format!("months {months:?} {calendar} {locale}"))
    }

    fn month_and_day(&self, calendar: &str, day: i64) -> Option<(u32, u32)> {
        self.get(&format!("day {day} {calendar}"))
    }

    fn own_text(&self, locale: &str, text: OwnText) -> Option<String> {
        self.get(&format!("own {text:?} {locale}"))
    }

    fn own_calendar(&self, locale: &str) -> Option<u32> {
        self.get(&format!("own calendar {locale}"))
    }
}

/// This Windows has no ICU.
struct Nothing;

impl Languages for Nothing {
    fn canonical(&self, _: &str) -> Option<String> {
        None
    }

    fn parent(&self, _: &str) -> Option<String> {
        None
    }

    fn text(&self, _: &str, _: Text) -> Option<String> {
        None
    }

    fn group_sizes(&self, _: &str) -> Option<(i32, i32)> {
        None
    }

    fn calendars(&self, _: &str) -> Vec<String> {
        Vec::new()
    }

    fn short_months(&self, _: &str, _: &str, _: Months) -> Option<Vec<String>> {
        None
    }

    fn month_and_day(&self, _: &str, _: i64) -> Option<(u32, u32)> {
        None
    }

    fn own_text(&self, _: &str, _: OwnText) -> Option<String> {
        None
    }

    fn own_calendar(&self, _: &str) -> Option<u32> {
        None
    }
}

fn samples() -> Samples {
    let samples = include_str!("../../tests/fixtures/region-formats.json");
    serde_json::from_str(samples).unwrap()
}

fn check(answers: &Answers, region: &Locale, language: &Locale, expected: &Expected) {
    let name = &region.name;
    let numbers = grouping(answers, region);
    assert_eq!(numbers.separator, expected.thousands, "{name}");
    assert_eq!(numbers.sizes, expected.sizes, "{name}");
    let clock = clock(answers, language);
    assert_eq!(clock.pattern, expected.pattern, "{name}");
    assert_eq!(clock.separator, expected.separator, "{name}");
    assert_eq!(
        [clock.am, clock.pm],
        [&*expected.am, &*expected.pm],
        "{name}"
    );
    for (day, text) in &expected.days {
        assert_eq!(
            short_day(answers, region, *day).as_ref(),
            Some(text),
            "{name} {day}"
        );
    }
}

#[test]
fn every_culture_writes_as_it_did() {
    let cultures = samples().cultures;
    assert_eq!(cultures.len(), 58);
    for Culture {
        name,
        answers,
        dotnet,
    } in cultures
    {
        let locale = Locale::of_language(&answers, Some(&name), None);
        assert!(!locale.is_own);
        check(&answers, &locale, &locale, &dotnet);
        assert_eq!(locale.chain(&answers), dotnet.languages, "{name}");
    }
}

#[test]
fn the_viewers_own_choices_count_in_their_region() {
    let regions = samples().regions;
    assert_eq!(regions.len(), 9);
    for sample in regions {
        let answers = &sample.answers;
        let region = Some(sample.region.as_str());
        let locale = Locale::of_region(answers, region);
        assert!(locale.is_own);
        let language = Locale::of_language(answers, Some(&sample.preferred), region);
        assert_eq!(language, locale);
        assert_eq!(Locale::of_language(answers, None, region), locale);
        check(answers, &locale, &language, &sample.dotnet);
    }
}

/// .NET's invariant culture.
#[test]
fn without_a_language_everything_is_written_plainly() {
    let region = Locale::of_region(&Nothing, Some("de-DE"));
    assert_eq!(region, Locale::default());
    assert_eq!(Locale::of_region(&Nothing, None), region);
    assert_eq!(grouping(&Nothing, &region), Grouping::default());
    assert_eq!(clock(&Nothing, &region).pattern, "HH:mm");
    assert_eq!(short_day(&Nothing, &region, 0).as_deref(), Some("Jan 1"));
    assert!(region.chain(&Nothing).is_empty());
}

#[test]
fn a_long_list_of_languages_is_no_name() {
    let cultures = samples().cultures;
    let german = cultures
        .iter()
        .find(|culture| culture.name == "de-DE")
        .unwrap();
    let list = |others: usize| format!("de-DE\0{}\0", "en-US\0".repeat(others));
    let language = |list: &str| Locale::of_language(&german.answers, Some(list), None);
    assert_eq!(language(&list(13)).name, "de-DE");
    assert_eq!(language(&list(14)), Locale::default());
}
