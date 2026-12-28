//! `where`, `focus`, `targets` and `wait`: what is on screen.

use super::Around;
use super::answer::{Answer, NOT_FOUND, TIMEOUT, UNAVAILABLE};
use super::request::Query;
use super::screen::{Screen, contains};

const USUAL_WAIT_MS: u64 = 8000;
const LONGEST_WAIT_MS: u64 = 15_000;
/// Between two looks while something is waited for.
const PAUSE_MS: u64 = 100;

pub fn describe(around: &impl Around) -> Answer {
    answer(around.screen(true), Screen::describe)
}

pub fn focus(around: &impl Around) -> Answer {
    answer(around.screen(false), |screen| {
        format!("{}\n", screen.focus.describe())
    })
}

pub fn targets(around: &impl Around) -> Answer {
    answer(around.screen(false), Screen::targets)
}

fn answer(screen: Result<Screen, Answer>, says: impl FnOnce(&Screen) -> String) -> Answer {
    screen.map_or_else(|refused| refused, |screen| Answer::ok(says(&screen)))
}

/// What there was before `targets`, when the pages were XAML's.
pub fn is_gone(command: &str) -> Answer {
    Answer::text(
        NOT_FOUND,
        format!(
            "{command} is gone: targets lists what the page has, and which of it has the focus\n"
        ),
    )
}

pub fn wait(query: &Query, around: &impl Around) -> Answer {
    let wait = match Wait::read(query.get("for"), query.get("timeout")) {
        Ok(wait) => wait,
        Err(error) => return Answer::bad(format!("{error}\n")),
    };
    let since = around.now_ms();
    let waited = || around.now_ms().saturating_sub(since);
    loop {
        let begun = waited();
        let is_there = match around.screen(false) {
            Ok(screen) => wait.condition.is_met(&screen),
            // The window is busy, as while a film opens: a later look may find what is waited for.
            Err(refused) if refused.status == UNAVAILABLE && waited() < wait.limit_ms => false,
            Err(refused) => return refused,
        };
        if is_there {
            return describe(around);
        }
        if begun >= wait.limit_ms {
            let mut answer = describe(around);
            if answer.is_ok() {
                answer.status = TIMEOUT.into();
            }
            return answer;
        }
        around.sleep((wait.limit_ms - begun).min(PAUSE_MS));
    }
}

#[derive(Debug, PartialEq)]
struct Wait {
    condition: Condition,
    limit_ms: u64,
}

#[derive(Debug, PartialEq)]
enum Condition {
    /// No page fades into another.
    Loaded,
    Page(String),
    Text(String),
    Focus(String),
}

impl Wait {
    fn read(condition: Option<&str>, limit: Option<&str>) -> Result<Self, String> {
        let condition = Condition::read(condition.unwrap_or_default()).ok_or(
            "for must be loaded, page <substring>, text <substring>, or focus <substring>",
        )?;
        let limit_ms = match limit {
            None => USUAL_WAIT_MS,
            Some(limit) => Some(limit)
                .filter(|limit| limit.bytes().all(|b| b.is_ascii_digit()))
                .and_then(|limit| limit.parse().ok())
                .filter(|limit| *limit <= LONGEST_WAIT_MS)
                .ok_or_else(|| {
                    format!("timeout must be an integer from 0 to {LONGEST_WAIT_MS} ms")
                })?,
        };
        Ok(Self {
            condition,
            limit_ms,
        })
    }
}

impl Condition {
    fn read(text: &str) -> Option<Self> {
        let text = text.trim();
        let (kind, value) = text.split_once(char::is_whitespace).unwrap_or((text, ""));
        let value = value.trim();
        match (kind.to_ascii_lowercase().as_str(), value) {
            ("loaded", "") => Some(Self::Loaded),
            (_, "") => None,
            ("page", value) => Some(Self::Page(value.to_owned())),
            ("text", value) => Some(Self::Text(value.to_owned())),
            ("focus", value) => Some(Self::Focus(value.to_owned())),
            _ => None,
        }
    }

    fn is_met(&self, screen: &Screen) -> bool {
        match self {
            Self::Loaded => !screen.is_fading,
            Self::Page(name) => contains(screen.page_name(), name),
            Self::Text(text) => screen.has_text(text),
            Self::Focus(text) => contains(&screen.focus.describe(), text),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::screen::{Focus, Place};
    use super::*;

    #[test]
    fn a_condition_has_a_kind_and_a_text() {
        let text = str::to_owned;
        for (asked, condition) in [
            ("page Detail", Condition::Page(text("Detail"))),
            (" PAGE\tGrid ", Condition::Page(text("Grid"))),
            ("loaded", Condition::Loaded),
            ("text Clear filters", Condition::Text(text("Clear filters"))),
            ("focus PlayButton", Condition::Focus(text("PlayButton"))),
        ] {
            let wait = Wait::read(Some(asked), None).unwrap();
            assert_eq!(wait.condition, condition);
            assert_eq!(wait.limit_ms, 8000);
        }
        for asked in [
            "",
            "   ",
            "page",
            "text ",
            "focus\t",
            "loaded extra",
            "tree Detail",
        ] {
            let error = Wait::read(Some(asked), None).unwrap_err();
            assert!(error.contains("for must be"), "{asked}");
        }
        assert!(Wait::read(None, None).is_err());
    }

    #[test]
    fn a_wait_may_be_none_and_has_a_limit() {
        for (asked, limit) in [
            ("0", 0),
            ("12000", 12000),
            ("15000", 15000),
            ("08000", 8000),
        ] {
            let wait = Wait::read(Some("loaded"), Some(asked)).unwrap();
            assert_eq!(wait.limit_ms, limit);
        }
        for asked in [
            "",
            "-1",
            "+1",
            "15001",
            "999999999999999999999",
            "1.5",
            "no",
        ] {
            let error = Wait::read(Some("loaded"), Some(asked)).unwrap_err();
            assert_eq!(error, "timeout must be an integer from 0 to 15000 ms");
        }
    }

    #[test]
    fn each_condition_looks_at_its_own() {
        let screen = Screen {
            place: Place::Page,
            page: "state=loading".into(),
            is_fading: true,
            focus: Focus::Drawn("One".into()),
            names: vec!["* Item \"One\"".into()],
            ..Screen::default()
        };
        let is_met = |asked: &str| Condition::read(asked).unwrap().is_met(&screen);
        assert!(!is_met("loaded"));
        let still = Screen::default();
        assert!(Condition::Loaded.is_met(&still));
        assert!(is_met("page apppage") && !is_met("page loading"));
        assert!(!Condition::Page("none".into()).is_met(&still));
        assert!(is_met("text LOADING") && is_met("text one"));
        assert!(is_met("focus rustgridhost") && !is_met("focus one"));
    }
}
