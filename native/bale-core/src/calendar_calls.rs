//! The Calendar's reads as calls of `abi_api.rs` (docs/rust-port.md, "Page data"; in C#: `CalendarFeed`).

mod air_time;
mod clock;
mod month;

use std::panic::resume_unwind;

use serde::{Deserialize, Serialize};

use crate::api::{Api, ApiError};
use crate::artwork_settings::{self, ArtworkSettings, KnownContract};
use crate::calendar_view::civil;
use crate::catalog::wire::Date;
use crate::page_calls::{Query, read_answer};

use air_time::Offsets;

pub use month::Month;

#[derive(Deserialize)]
pub struct MonthArguments {
    /// .NET day numbers, as everywhere in the Calendar (calendar_view.rs); both days belong to it.
    start: i32,
    end: i32,
    filter: String,
    timezone: String,
    offsets: Offsets,
    /// What this visit to the Calendar has read already.
    settings: Option<ArtworkSettings>,
}

#[derive(Serialize)]
pub struct MonthFacts {
    /// How many releases each day has.
    releases: Vec<usize>,
    /// As they were read, for C# to remember.
    #[serde(flatten)]
    settings: ArtworkSettings,
}

/// One month, and at the same time the settings its cards' art depends on.
pub fn month(
    api: Api,
    contract: &KnownContract,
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
    let month = month?;
    let facts = MonthFacts {
        releases: month.releases(),
        settings: settings?,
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
    Month::of(answer, days, &arguments.offsets).ok_or(ApiError::Invalid(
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
mod tests;
