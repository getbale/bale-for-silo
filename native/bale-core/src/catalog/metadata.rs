//! A card's facts for the hero's metadata line (`HeroMetadata.FromCard`): content rating, year or air date and length,
//! scores, type and genres.

use super::ratings::DisplayRating;
use super::wire::{CatalogItem, Date};
use crate::dotnet::{format_fixed, is_blank, non_empty, upper};

#[derive(Clone, Debug, Default)]
pub struct Metadata {
    pub content_rating: Option<String>,
    /// Year or air date, then the length.
    pub leading: Vec<String>,
    pub ratings: Vec<DisplayRating>,
    /// The type and up to two genres. A landing never shows the first entry; an item without a type has its first
    /// genre there, which then isn't shown either, as in C#.
    pub trailing: Vec<String>,
}

impl Metadata {
    pub fn of(item: &CatalogItem) -> Self {
        Self {
            content_rating: non_empty(item.content_rating.as_deref()).map(upper),
            leading: leading(item),
            // List rows carry no server-chosen ratings list, only the raw scores: IMDb then TMDB, never Rotten
            // Tomatoes (DisplayRating.swift fallback).
            ratings: [
                out_of_ten("imdb", "IMDb", item.rating_imdb),
                out_of_ten("tmdb", "TMDB", item.rating_tmdb),
            ]
            .into_iter()
            .flatten()
            .collect(),
            trailing: trailing(item),
        }
    }

    /// The metadata line with all genres, then with one fewer each, down to the first
    /// (`RustLandingItems.MetadataTexts`).
    pub fn texts(&self) -> Vec<String> {
        let genres = self.trailing.len().saturating_sub(1);
        let mut texts = vec![self.text(genres)];
        texts.extend((1..genres).rev().map(|count| self.text(count)));
        texts
    }

    fn text(&self, genres: usize) -> String {
        let genres = self.trailing.iter().skip(1).take(genres);
        join(
            self.leading
                .iter()
                .chain(&self.content_rating)
                .chain(genres)
                .map(String::as_str),
        )
    }
}

/// The parts that aren't blank, with dots between (`LayoutV2Editorial.Join`).
pub fn join<'a>(parts: impl IntoIterator<Item = &'a str>) -> String {
    let known: Vec<&str> = parts
        .into_iter()
        .filter(|part| !is_blank(Some(part)))
        .collect();
    known.join(" · ")
}

fn leading(item: &CatalogItem) -> Vec<String> {
    let kind = item.kind.as_deref();
    let aired = item.release_date.filter(|_| kind == Some("episode"));
    let when = match aired {
        Some(date) => Some(air_date(date)),
        None => item
            .year
            .filter(|&year| year > 0)
            .map(|year| year.to_string()),
    };
    // A series shows its number of seasons, which a card doesn't have.
    let length = match kind {
        Some("series") => None,
        _ => runtime(Some(length_minutes(item))),
    };
    when.into_iter().chain(length).collect()
}

/// "May 6, 2024".
fn air_date(date: Date) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let month = MONTHS[usize::from(date.month) - 1];
    format!("{month} {}, {:04}", date.day, date.year)
}

/// The runtime, else the file's duration (`BrowseFeed.LengthMinutes`).
fn length_minutes(item: &CatalogItem) -> i64 {
    match (item.runtime, item.duration_seconds) {
        (Some(minutes), _) if minutes > 0 => minutes,
        (_, Some(seconds)) if seconds > 0.0 => (seconds / 60.0).round_ties_even() as i64,
        _ => 0,
    }
}

/// "52 min" under an hour, "1h 58m" over (`BrowseFeed.Runtime`).
pub fn runtime(minutes: Option<i64>) -> Option<String> {
    match minutes? {
        ..=0 => None,
        minutes @ 1..60 => Some(format!("{minutes} min")),
        minutes => Some(format!("{}h {}m", minutes / 60, minutes % 60)),
    }
}

/// `DetailFeed.OutOfTen`: a score between 0 and 10 with one decimal.
fn out_of_ten(
    source: &'static str,
    name: &'static str,
    value: Option<f64>,
) -> Option<DisplayRating> {
    let value = value.filter(|&value| value > 0.0 && value <= 10.0)?;
    Some(DisplayRating {
        source: source.into(),
        name: name.into(),
        display: format_fixed((value * 10.0).round() / 10.0, 1),
    })
}

/// `HeroMetadata.SourceTokens`. The type is only a placeholder here: no landing shows it.
fn trailing(item: &CatalogItem) -> Vec<String> {
    let label = match item.kind.as_deref() {
        Some("series" | "episode") => Some("TV Show"),
        Some("movie") => Some("Movie"),
        other => other.filter(|label| !is_blank(Some(label))),
    };
    let genres = item.genres.iter().flatten().map(String::as_str);
    let genres = genres.filter(|genre| !is_blank(Some(genre))).take(2);
    label.into_iter().chain(genres).map(str::to_owned).collect()
}
