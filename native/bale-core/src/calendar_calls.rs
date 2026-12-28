//! The Calendar's reads as calls of `abi_api.rs` (docs/rust-port.md, "Page data"; in C#: `CalendarFeedReference`).

mod air_time;
mod art;
pub mod clock;
mod memory;
mod month;

use std::panic::resume_unwind;

use serde::{Deserialize, Serialize};

use crate::api::{Api, ApiError};
use crate::artwork_settings::{self, ArtworkSettings, KnownContract};
use crate::calendar_view::civil;
use crate::catalog::address::Resolver;
use crate::catalog::wire::Date;
use crate::page_calls::{Query, Widths, read_answer};

use art::ArtRules;

pub use air_time::Offsets;
pub use art::{ArtArguments, ArtCard, CardArt, art};
pub use memory::ArtMemory;
pub use month::{Card, Month, SeriesEntry};

#[derive(Deserialize)]
pub struct MonthArguments {
    /// .NET day numbers, as everywhere in the Calendar (calendar_view.rs); both days belong to it.
    pub start: i32,
    pub end: i32,
    pub filter: String,
    pub timezone: String,
    pub offsets: Offsets,
    pub widths: Widths,
    /// What this visit to the Calendar has read already.
    pub settings: Option<ArtworkSettings>,
    /// What the app last knew of the settings, for when they can't be read now.
    pub known: ArtworkSettings,
}

#[derive(Serialize)]
pub struct MonthFacts {
    /// How many releases each day has.
    pub releases: Vec<usize>,
    /// As they were read, for the app to remember.
    #[serde(flatten)]
    pub settings: ArtworkSettings,
}

/// One month, and at the same time the settings its cards' art depends on. The art `memory` knows is in the month from
/// the start.
pub fn month(
    api: Api,
    contract: &KnownContract,
    memory: &ArtMemory,
    arguments: &MonthArguments,
) -> Result<(MonthFacts, Month), ApiError> {
    let (month, settings) = std::thread::scope(|scope| {
        let settings = arguments.settings.map_or_else(
            || Err(scope.spawn(|| artwork_settings::read(api, contract))),
            Ok,
        );
        let month = releases(api, arguments);
        let settings =
            settings.or_else(|read| read.join().unwrap_or_else(|panic| resume_unwind(panic)));
        (month, settings)
    });
    let (month, settings) = (month?, settings?);
    let rules = ArtRules::new(&arguments.widths, settings.or(arguments.known));
    let month = month.with_known_art(|card| {
        art::choose(card, &rules, |lookup| {
            memory.known(api, &lookup).map(Some).ok_or(())
        })
        .ok()
    });
    let facts = MonthFacts {
        releases: month.releases(),
        settings,
    };
    Ok((facts, month))
}

fn releases(api: Api, arguments: &MonthArguments) -> Result<Month, ApiError> {
    let (start, end) = (date(arguments.start), date(arguments.end));
    let query = Query(vec![
        ("end", end.to_string()),
        ("start", start.to_string()),
        ("filter", arguments.filter.clone()),
        ("timezone", arguments.timezone.clone()),
    ]);
    let answer = read_answer(&query.get(api, "/api/v2/calendar")?)?;
    let days = (arguments.start..=arguments.end).map(date);
    let resolver = Resolver::new(api.server);
    Month::of(answer, days, &arguments.offsets, &resolver).ok_or(ApiError::Invalid(
        "The server returned an incomplete calendar response.",
    ))
}

fn date(day: i32) -> Date {
    let date = civil(day);
    Date {
        year: date.year.into(),
        month: date.month as u8,
        day: date.day as u8,
    }
}

#[cfg(test)]
pub(crate) mod tests;
