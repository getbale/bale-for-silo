//! What the landing's hero shows for a card before the title's detail has loaded (`RustLandingItems.Hero`,
//! ui-pages.md B.1).

use serde::Serialize;

use super::card::Card;
use super::metadata::{Metadata, join};
use super::ratings::{ScoreBox, score_boxes};
use crate::dotnet::{is_blank, upper};
use crate::formatting::version_labels::landing_line;

#[derive(Clone, Serialize)]
pub struct Hero<'a> {
    title: String,
    /// The title's second part, on its own smaller line; empty if there is none.
    subtitle: String,
    /// Picture keys, as the card's own picture.
    logo: Option<&'a str>,
    backdrop: Option<&'a str>,
    /// The metadata line, then with one genre fewer each.
    metadata: Vec<String>,
    ratings: Vec<ScoreBox>,
    synopsis: String,
    details: String,
    /// Known only from the title's detail.
    credit: &'static str,
}

impl<'a> Hero<'a> {
    pub fn of(card: &'a Card) -> Self {
        let (title, subtitle) = split_title(&card.title);
        let metadata = card.metadata.as_ref();
        let overview = card.overview.as_deref();
        Self {
            title: upper(title),
            subtitle: subtitle.map(upper).unwrap_or_default(),
            logo: card.logo.as_ref().map(|logo| logo.key()),
            backdrop: card.backdrop.as_ref().map(|backdrop| backdrop.key()),
            metadata: metadata.map(Metadata::texts).unwrap_or_default(),
            ratings: metadata
                .map(|metadata| score_boxes(&metadata.ratings))
                .unwrap_or_default(),
            synopsis: if card.kind == "episode" {
                join(card.episode_title.as_deref().into_iter().chain(overview))
            } else {
                overview.unwrap_or_default().to_owned()
            },
            details: details(card.resolution.as_deref(), card.audio_channels.as_deref()),
            credit: "",
        }
    }
}

/// `DetailTitle.Split`: "Dune: Part Two" is a title and a subtitle.
fn split_title(title: &str) -> (&str, Option<&str>) {
    for separator in [": ", " — ", " – ", " - "] {
        let Some((head, tail)) = title.split_once(separator) else {
            continue;
        };
        let (head, tail) = (head.trim(), tail.trim());
        if !head.is_empty() && !tail.is_empty() {
            return (head, Some(tail));
        }
    }
    (title, None)
}

/// `DetailsLine.Landing`: a card's overlay gives the channels and the quality, never the audio language or the
/// subtitles.
fn details(resolution: Option<&str>, audio_channels: Option<&str>) -> String {
    if is_blank(resolution) && is_blank(audio_channels) {
        return String::new();
    }
    landing_line(resolution, audio_channels)
}
