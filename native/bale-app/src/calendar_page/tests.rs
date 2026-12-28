//! The page against a server.

mod art;
mod day;
mod filter;
mod focus;
mod months;
mod picker;

use std::collections::HashSet;

use bale_core::calendar_calls::Offsets;
use bale_core::calendar_calls::clock::Region;
use bale_core::catalog::wire::Date;
use bale_core::test_http::Reply;
use serde_json::{Value, json};
use ui::calendar_content::Body;

use super::*;
use crate::host::LocalTime;
use crate::test_visit::calendar::CalendarScreen;
use crate::test_visit::{self, attach};

type Visit = test_visit::Visit<CalendarPage, CalendarScreen, Library>;

/// What the server has.
#[derive(Default)]
struct Library {
    /// Releases by their day; each one's id is its title. In every view of the calendar.
    releases: Vec<(&'static str, Value)>,
    /// The months that can't be read, as "2026-12".
    broken: HashSet<&'static str>,
    /// The profile's settings: title art, and whether the pictures of unwatched episodes are hidden.
    settings: Option<(bool, bool)>,
    /// The details have a wide picture.
    has_details: bool,
    /// The flags on every title's own page.
    title_state: Option<Value>,
}

fn movie(id: &str) -> Value {
    json!({ "content_id": id, "type": "movie", "title": id })
}

fn episode(id: &str, series: &str, season: i64) -> Value {
    json!({ "content_id": id, "type": "episode", "title": id, "series_id": series,
        "season_number": season, "episode_number": 5, "air_time": "21:00" })
}

impl test_visit::Library for Library {
    fn answer(&self, target: &str, _: &[u8]) -> Reply {
        let ok = |body: Value| Reply::Full {
            status: 200,
            headers: Vec::new(),
            body: body.to_string().into_bytes(),
        };
        let path = target.split('?').next().unwrap();
        match (path.rsplit('/').next().unwrap(), self.settings) {
            ("calendar", _) => {
                let (start, end) = (query(target, "start"), query(target, "end"));
                if self.broken.contains(&start[..7]) {
                    return Reply::status(500);
                }
                let releases = self.releases.iter();
                let releases = releases.filter(|(day, _)| (&*start..=&*end).contains(day));
                let mut days: Vec<(&str, Vec<&Value>)> = Vec::new();
                for (day, release) in releases {
                    match days.iter_mut().find(|(known, _)| known == day) {
                        Some((_, releases)) => releases.push(release),
                        None => days.push((day, vec![release])),
                    }
                }
                let events = days.into_iter();
                let events = events.map(|(day, items)| json!({ "date": day, "items": items }));
                ok(json!({ "events": events.collect::<Vec<_>>() }))
            }
            ("capabilities", Some(_)) => ok(
                json!({ "api_version": 1, "manifest_revision": 17, "supports_batched_effective": true }),
            ),
            ("effective", Some((title_art, hides))) => ok(json!({ "items": [
                { "key": "ui.title_art", "value": title_art },
                { "key": "catalog.hide_unwatched_episode_images", "value": hides },
            ] })),
            (id, _) if self.has_details && path.contains("/items/") => {
                ok(json!({ "type": "movie", "backdrop_url": format!("/wide/{id}.jpg") }))
            }
            (id, _) if path.contains("/items/") && self.title_state.is_some() => ok(
                json!({ "content_id": id, "type": "movie", "title": id, "user_state": self.title_state }),
            ),
            _ if path.contains("/watched/") => Reply::status(204),
            _ => Reply::status(404),
        }
    }
}

fn query(target: &str, name: &str) -> String {
    let mut parts = target.split(['?', '&']);
    let value = parts.find_map(|part| part.strip_prefix(name)?.strip_prefix('='));
    value.unwrap().to_owned()
}

fn day(date: &str) -> i32 {
    let date: Date = serde_json::from_value(json!(date)).unwrap();
    view::day_number(date).unwrap()
}

/// 26 December 2026, a Saturday, for a viewer in Berlin with American English.
fn at_home(today: &str) -> Attach {
    Attach {
        today: serde_json::from_value(json!(today)).unwrap(),
        local_time: Some(LocalTime {
            zone: "Europe/Berlin".into(),
            offsets: Offsets::new(vec![(0, 60)]),
            clock: Region {
                pattern: "h:mm tt".into(),
                separator: ":".into(),
                am: "AM".into(),
                pm: "PM".into(),
            },
        }),
        ..attach()
    }
}

impl Visit {
    /// The page before it is on screen, in this language, with this filter kept.
    fn made(filter: Option<&str>, language: &str, library: Library) -> Self {
        let start = Start {
            filter: filter.map(Into::into),
            languages: vec![language.into()],
        };
        Self::of(CalendarPage::new(&start), library)
    }

    /// The page before it is on screen, and a server with these releases.
    fn new(releases: &[(&'static str, Value)]) -> Self {
        let library = Library {
            releases: releases.to_vec(),
            ..Library::default()
        };
        Self::made(None, "en", library)
    }

    /// On screen, with focus on the strip.
    fn open(releases: &[(&'static str, Value)]) -> Self {
        let mut visit = Self::new(releases);
        visit.enter_on("2026-12-26");
        visit
    }

    fn enter_on(&mut self, today: &str) {
        self.enter_as(at_home(today));
        self.told(Told::Entered);
    }

    /// The months the server was asked for: "2026-12 following".
    fn months(&self) -> Vec<String> {
        let requests = self.requests().into_iter();
        let months = requests.filter(|target| target.contains("/calendar?"));
        let name = |target: String| {
            let start = query(&target, "start");
            format!("{} {}", &start[..7], query(&target, "filter"))
        };
        months.map(name).collect()
    }

    /// The months whose answer the page waits for, by their first day.
    fn awaited(&self) -> Vec<String> {
        let calls = self.waiting.iter().filter_map(|call| match call {
            Call::Month { arguments, .. } => Some(view::civil(arguments.start)),
            Call::Art { .. } | Call::Card(_) => None,
        });
        calls
            .map(|day| format!("{:04}-{:02}", day.year, day.month))
            .collect()
    }

    fn state(&self) -> &'static str {
        match &self.screen.day.body {
            Body::Loading => "loading",
            Body::Empty(..) => "empty",
            Body::Error(..) => "error",
            Body::Cards(_) => "cards",
        }
    }

    fn error(&self) -> &str {
        match &self.screen.day.body {
            Body::Error(message, _) => message,
            body => panic!("{body:?}"),
        }
    }

    /// The newly selected day has been selected for a moment.
    fn dwelt(&mut self) {
        self.time_up_of(SELECTION_RESTS);
    }

    fn is_dwelling(&self) -> bool {
        self.waits
            .iter()
            .any(|(timer, _)| *timer == SELECTION_RESTS)
    }

    /// What a screen reader was told last.
    fn last_said(&self) -> &str {
        &self.said.last().expect("something was said").1
    }
}
