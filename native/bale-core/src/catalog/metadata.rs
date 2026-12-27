//! The facts of the hero's metadata line (`HeroMetadata`): content rating, year or air date and length, scores, type and
//! genres. A card has them all ([`Metadata`]); a title's page takes them one by one (title.rs).

use super::play_episode::PlayEpisode;
use super::ratings::{DisplayRating, score_texts};
use super::title::Title;
use super::wire::{CatalogItem, Date};
use crate::dotnet::{format_fixed, is_blank, non_empty, title_case, upper};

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

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

impl Metadata {
    pub fn of(item: &CatalogItem) -> Self {
        Self {
            content_rating: non_empty(item.content_rating.as_deref()).map(upper),
            leading: leading(item),
            // List rows carry no server-chosen ratings list, only the raw scores.
            ratings: raw_ratings(item.rating_imdb, item.rating_tmdb),
            trailing: source_tokens(
                item.kind.as_deref(),
                item.genres.as_deref().unwrap_or_default(),
            ),
        }
    }

    /// Of a title's page (`HeroMetadata.FromDetail`), or of an episode on it: its date and length for the title's.
    pub fn of_title(title: &Title, episode: Option<PlayEpisode>) -> Self {
        let own = title.compact_episode_facts.as_ref().unwrap_or(&title.facts);
        Self {
            content_rating: title.content_rating.as_deref().map(upper),
            leading: episode.map_or_else(|| own.clone(), PlayEpisode::facts),
            ratings: title.ratings.clone(),
            trailing: if episode.is_some() || title.kind == "episode" {
                source_tokens(Some("episode"), &title.genres)
            } else {
                title.source_tokens.clone()
            },
        }
    }

    /// Of an episode on a landing: the content rating and the genres are its series', once that is known.
    pub fn of_episode(episode: &Title, series: Option<&Title>) -> Self {
        let rating = series.and_then(|series| series.content_rating.as_deref());
        let genres = series.map_or(&episode.genres, |series| &series.genres);
        Self {
            content_rating: rating.or(episode.content_rating.as_deref()).map(upper),
            leading: episode
                .compact_episode_facts
                .as_ref()
                .unwrap_or(&episode.facts)
                .clone(),
            ratings: episode.ratings.clone(),
            trailing: source_tokens(Some("episode"), genres),
        }
    }

    /// The metadata line as plain text, for places that draw no boxes (`LayoutV2Editorial.MetadataText`).
    pub fn plain_text(&self) -> String {
        let line = self.text(usize::MAX);
        let scores = score_texts(&self.ratings);
        let scores = scores.iter().map(String::as_str);
        join([line.as_str()].into_iter().chain(scores))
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
    // A card doesn't have a series' number of seasons.
    facts(kind, aired, item.year, Some(length_minutes(item)), None)
}

/// The air date, else the year; then the length, which for a series is its number of seasons.
pub fn facts(
    kind: Option<&str>,
    aired: Option<Date>,
    year: Option<i64>,
    minutes: Option<i64>,
    seasons: Option<i64>,
) -> Vec<String> {
    let year = year.filter(|&year| year > 0);
    let when = aired
        .map(short_date)
        .or_else(|| year.map(|year| year.to_string()));
    let length = match kind {
        Some("series") => seasons.filter(|&count| count > 0).map(|count| {
            let plural = if count == 1 { "" } else { "s" };
            format!("{count} Season{plural}")
        }),
        _ => runtime(minutes),
    };
    when.into_iter().chain(length).collect()
}

/// "Dec 6, 2024".
pub fn short_date(date: Date) -> String {
    written_date(&month(date)[..3], date)
}

/// "December 6, 2024".
pub fn long_date(date: Date) -> String {
    written_date(month(date), date)
}

/// "Fri, Jan 1"; with its year when that day is a year away or more.
pub fn short_day(date: Date, today: Date) -> String {
    const DAYS: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
    // 1970 began on a Thursday.
    let weekday = DAYS[date.days().rem_euclid(7) as usize];
    let day = short_date(date);
    let is_far = date.days() - today.days() >= 365;
    let without_year = day.split_once(", ").filter(|_| !is_far);
    format!("{weekday}, {}", without_year.map_or(&*day, |(day, _)| day))
}

fn month(date: Date) -> &'static str {
    MONTHS[usize::from(date.month) - 1]
}

fn written_date(month: &str, date: Date) -> String {
    format!("{month} {}, {:04}", date.day, date.year)
}

/// The runtime, else the file's duration.
fn length_minutes(item: &CatalogItem) -> i64 {
    match (item.runtime, item.duration_seconds) {
        (Some(minutes), _) if minutes > 0 => minutes,
        (_, Some(seconds)) if seconds > 0.0 => (seconds / 60.0).round_ties_even() as i64,
        _ => 0,
    }
}

/// "52 min" under an hour, "1h 58m" over.
pub fn runtime(minutes: Option<i64>) -> Option<String> {
    match minutes? {
        ..=0 => None,
        minutes @ 1..60 => Some(format!("{minutes} min")),
        minutes => Some(format!("{}h {}m", minutes / 60, minutes % 60)),
    }
}

/// IMDb then TMDB, never Rotten Tomatoes (DisplayRating.swift fallback): for an answer without the server's own list.
pub fn raw_ratings(imdb: Option<f64>, tmdb: Option<f64>) -> Vec<DisplayRating> {
    let ratings = [
        out_of_ten("imdb", "IMDb", imdb),
        out_of_ten("tmdb", "TMDB", tmdb),
    ];
    ratings.into_iter().flatten().collect()
}

/// A score between 0 and 10 with one decimal.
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

/// `HeroMetadata.SourceTokens`: the type and up to two genres.
pub fn source_tokens(kind: Option<&str>, genres: &[String]) -> Vec<String> {
    let label = match kind.unwrap_or_default() {
        "series" | "episode" => "TV Show".to_owned(),
        "movie" => "Movie".to_owned(),
        other => title_case(other),
    };
    let genres = genres.iter().filter(|genre| !is_blank(Some(genre))).take(2);
    let label = Some(label).filter(|label| !is_blank(Some(label)));
    label.into_iter().chain(genres.cloned()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_that_does_not_fit_drops_its_genres_down_to_the_first() {
        let texts = |list: &[&str]| list.iter().map(|text| (*text).to_owned()).collect();
        let metadata = Metadata {
            content_rating: Some("PG".into()),
            leading: texts(&["2024", "2h"]),
            ratings: Vec::new(),
            trailing: texts(&["Movie", "Drama", "Comedy", "Crime"]),
        };
        assert_eq!(
            metadata.texts(),
            [
                "2024 · 2h · PG · Drama · Comedy · Crime",
                "2024 · 2h · PG · Drama · Comedy",
                "2024 · 2h · PG · Drama"
            ]
        );
    }
}
