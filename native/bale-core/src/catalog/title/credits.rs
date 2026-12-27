//! The people of a title and its Details table (TvItemDetailScreen's credit line, TvDetailFactsTable).

use std::collections::HashSet;

use serde::Serialize;

use super::known;
use crate::catalog::address::{Address, Resolver};
use crate::catalog::metadata::long_date;
use crate::catalog::wire::{CastCredit, CatalogItemDetail, CrewCredit};
use crate::dotnet::{eq_ignore_case, non_empty, ordinal_cmp};

#[derive(Clone, Debug, Serialize)]
pub struct CastMember {
    pub name: String,
    /// The first of the parts they play.
    pub role: Option<String>,
    pub photo_url: Option<Address>,
    pub person_id: Option<String>,
}

/// A row of the Details table.
#[derive(Clone, Debug, Serialize)]
pub struct DetailFact {
    pub label: &'static str,
    pub value: String,
}

/// The cast in the server's order.
pub fn cast(cast: &[CastCredit], resolver: &Resolver) -> Vec<CastMember> {
    let members = cast.iter().filter_map(|credit| {
        Some(CastMember {
            name: non_empty(credit.name.as_deref())?.to_owned(),
            role: first_role(credit.character.as_deref()),
            photo_url: resolver.resolve(credit.photo_url.as_deref()),
            person_id: credit.person_id.as_deref().map(|id| id.trim().to_owned()),
        })
    });
    members.collect()
}

/// Servers list every voice a person plays as "Stan Marsh|Eric Cartman".
fn first_role(character: Option<&str>) -> Option<String> {
    let mut roles = character?.split('|');
    roles.find_map(|role| non_empty(Some(role)).map(str::to_owned))
}

/// Up to three names, top-billed first (TvItemDetailScreen.seriesStarringCredit).
pub fn starring(cast: &[CastCredit]) -> Option<String> {
    let names = joined(cast_names(cast).into_iter().take(3))?;
    Some(format!("Starring {names}"))
}

/// Up to two names.
pub fn directed_by(crew: &[CrewCredit]) -> Option<String> {
    let directors = crew
        .iter()
        .filter(|credit| eq_ignore_case(credit.job.as_deref(), "Director"));
    let names = distinct(directors.map(|credit| credit.name.as_deref()));
    let names = joined(names.into_iter().take(2))?;
    Some(format!("Directed by {names}"))
}

/// Labels, matching of jobs, sorted credits, the limit of three (studios, networks, countries) and written-out dates as
/// DetailFacts.kt has them.
pub fn details(item: &CatalogItemDetail) -> Vec<DetailFact> {
    const WRITING: [&str; 4] = ["writer", "screenplay", "story", "teleplay"];
    let crew = item.crew.as_deref().unwrap_or_default();
    let first_three =
        |values: &Option<Vec<String>>| joined(known(values.as_deref().unwrap_or_default()).take(3));
    let has_screenplay = crew.iter().any(|credit| has_job(credit, &["screenplay"]));
    let written = if has_screenplay {
        "Writer"
    } else {
        "Written by"
    };
    let genres = item.genres.as_deref().unwrap_or_default();
    let mut rows = vec![
        ("Director", credits(crew, &["director"])),
        (written, credits(crew, &WRITING)),
        // The whole cast, so the names the credit line leaves out can be read (ui-pages.md B.1, Details).
        (
            "Starring",
            joined(cast_names(item.cast.as_deref().unwrap_or_default())),
        ),
        ("Studio", first_three(&item.studios)),
        ("Network", first_three(&item.networks)),
        ("Country", first_three(&item.countries)),
        ("Genres", joined(known(genres))),
    ];
    if eq_ignore_case(item.kind.as_deref(), "episode") {
        let aired = item.air_date.or(item.release_date);
        rows.push(("Aired", aired.map(long_date)));
    } else {
        rows.extend([
            ("Released", item.release_date.map(long_date)),
            ("First Aired", item.first_air_date.map(long_date)),
            ("Last Aired", item.last_air_date.map(long_date)),
        ]);
    }
    let rows = rows.into_iter();
    rows.filter_map(|(label, value)| value.map(|value| DetailFact { label, value }))
        .collect()
}

/// The names behind these jobs in alphabetical order. All of them, as the row has four lines (ui-pages.md B.1, Details):
/// Android's limit of three left a "…" alone on the second.
fn credits(crew: &[CrewCredit], jobs: &[&str]) -> Option<String> {
    let credits = crew.iter().filter(|credit| has_job(credit, jobs));
    let mut names = distinct(credits.map(|credit| credit.name.as_deref()));
    names.sort_by(|a, b| ordinal_cmp(Some(a), Some(b)));
    joined(names)
}

/// The whole job, so an "Art Director" is no director.
fn has_job(credit: &CrewCredit, jobs: &[&str]) -> bool {
    let job = non_empty(credit.job.as_deref());
    jobs.iter().any(|name| eq_ignore_case(job, name))
}

/// The cast's names, top-billed first.
fn cast_names(cast: &[CastCredit]) -> Vec<&str> {
    let mut billed: Vec<&CastCredit> = cast.iter().collect();
    billed.sort_by_key(|credit| credit.order.unwrap_or(i64::MAX));
    distinct(billed.into_iter().map(|credit| credit.name.as_deref()))
}

/// Each name once, without surrounding space.
fn distinct<'a>(names: impl Iterator<Item = Option<&'a str>>) -> Vec<&'a str> {
    let mut seen = HashSet::new();
    names
        .filter_map(non_empty)
        .filter(|name| seen.insert(*name))
        .collect()
}

fn joined<'a>(names: impl IntoIterator<Item = &'a str>) -> Option<String> {
    let names: Vec<&str> = names.into_iter().collect();
    (!names.is_empty()).then(|| names.join(", "))
}
