//! What a landing's hero and its reader learn of a card from its title's detail (ui-pages.md B.1).

use super::card::Card;
use super::hero::details;
use super::metadata::{Metadata, join};
use super::ratings::{ScoreBox, score_boxes};
use super::title::Title;
use crate::dotnet::{eq_ignore_case, is_blank, non_empty};

/// The lines of a hero that its title's detail changes; the others are the card's.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Additions {
    /// The metadata line, then with one genre fewer each.
    pub metadata: Vec<String>,
    pub ratings: Vec<ScoreBox>,
    pub details: String,
    /// The part `details` starts with, empty without one.
    pub credit: String,
}

/// `series`: an episode's, once it is known. Its credit and its rating are shown, with the episode's own scores.
pub fn additions(card: &Card, title: &Title, series: Option<&Title>) -> Additions {
    let metadata = if title.kind == "episode" {
        Some(Metadata::of_episode(title, series))
    } else {
        // The card keeps its facts: only the scores are better known.
        card.metadata.clone().map(|own| Metadata {
            ratings: title.ratings.clone(),
            ..own
        })
    };
    let credit = series.unwrap_or(title).credit_line.as_deref();
    let credit = credit.filter(|credit| !is_blank(Some(credit)));
    let quality = details(card.resolution.as_deref(), card.audio_channels.as_deref());
    Additions {
        metadata: metadata.as_ref().map(Metadata::texts).unwrap_or_default(),
        ratings: metadata.map_or_else(Vec::new, |metadata| score_boxes(&metadata.ratings)),
        details: join(credit.into_iter().chain([quality.as_str()])),
        credit: credit.unwrap_or_default().to_owned(),
    }
}

/// The full text behind a card's synopsis.
#[derive(Clone, Debug, PartialEq)]
pub struct CardReader {
    pub title: String,
    /// The metadata line as text.
    pub facts: Option<String>,
    pub tagline: Option<String>,
    pub synopsis: Option<String>,
}

/// Before `title` is here, what the card says.
pub fn card_reader(card: &Card, title: Option<&Title>) -> CardReader {
    let own_title = || {
        let subtitle = title.and_then(|title| title.subtitle.as_deref());
        non_empty(card.episode_title.as_deref()).or(non_empty(subtitle))
    };
    let shown = Some(card).filter(|card| card.kind == "episode");
    let loaded = title.map(|title| Metadata::of_title(title, None));
    let metadata = match (&card.metadata, &loaded) {
        (Some(own), Some(loaded)) => Some(filled(own, loaded)),
        (own, loaded) => own.as_ref().or(loaded.as_ref()).cloned(),
    };
    let facts = metadata.map(|metadata| metadata.plain_text());
    let text = |text: Option<&str>| non_empty(text).map(str::to_owned);
    let overview = title.and_then(|title| title.overview.as_deref());
    CardReader {
        title: shown
            .and_then(|_| own_title())
            .unwrap_or(&card.title)
            .into(),
        facts: text(facts.as_deref()),
        tagline: text(title.and_then(|title| title.tagline.as_deref())),
        synopsis: text(card.overview.as_deref()).or(text(overview)),
    }
}

/// A card's facts with what they lack. The leading ones are a year or an air date, then a length: another value for
/// one that is there isn't a second fact.
fn filled(own: &Metadata, loaded: &Metadata) -> Metadata {
    let find = |facts: &[String], length: bool| {
        let mut facts = facts.iter();
        facts.find(|fact| is_length(fact) == length).cloned()
    };
    let mut leading = own.leading.clone();
    if find(&leading, false).is_none() {
        leading.splice(..0, find(&loaded.leading, false));
    }
    if find(&leading, true).is_none() {
        leading.extend(find(&loaded.leading, true));
    }
    let mut genres: Vec<&String> = Vec::new();
    let all_genres = own.trailing.iter().skip(1);
    for genre in all_genres.chain(loaded.trailing.iter().skip(1)) {
        if !genres
            .iter()
            .any(|known| eq_ignore_case(Some(known), genre))
        {
            genres.push(genre);
        }
    }
    let kind = own.trailing.first().or(loaded.trailing.first());
    let genres = genres.into_iter().take(2).filter(|_| kind.is_some());
    Metadata {
        content_rating: own.content_rating.clone().or(loaded.content_rating.clone()),
        leading,
        ratings: loaded.ratings.clone(),
        trailing: kind.into_iter().chain(genres).cloned().collect(),
    }
}

fn is_length(fact: &str) -> bool {
    [" min", "m", " Season", " Seasons"]
        .iter()
        .any(|end| fact.ends_with(end))
}

#[cfg(test)]
mod tests;
