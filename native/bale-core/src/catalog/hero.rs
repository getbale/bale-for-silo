//! What a hero shows (ui-pages.md B.1): on a landing a card before its title's detail has loaded (in C#:
//! `RustLandingItemsReference.Hero`), on a title's page the title or an episode of it (`RustDetailItemsReference.Hero`).
//! The heroes of Requests are put together in request_calls/.

use serde::Serialize;

use super::card::Card;
use super::episodes::synopsis;
use super::metadata::{Metadata, join};
use super::play_episode::PlayEpisode;
use super::ratings::{DisplayRating, ScoreBox, score_boxes};
use super::title::Title;
use crate::dotnet::{is_blank, upper};
use crate::formatting::version_labels::landing_line;

#[derive(Clone, Default, Serialize)]
pub struct Hero<'a> {
    pub title: String,
    /// The title's second part, on its own smaller line; empty if there is none.
    pub subtitle: String,
    /// Picture keys, as the card's own picture.
    pub logo: Option<&'a str>,
    pub backdrop: Option<&'a str>,
    /// The metadata line, then with one genre fewer each.
    pub metadata: Vec<String>,
    pub ratings: Vec<ScoreBox>,
    pub synopsis: String,
    pub details: String,
    /// The part `details` starts with when it is the credit, which gives way to the others; empty without one. Known
    /// only from the title's detail.
    pub credit: &'a str,
    /// A failed action's message, in the place of `details`.
    #[serde(skip_serializing_if = "str::is_empty")]
    pub alert: &'a str,
}

/// The episode a series' hero shows in its place, with the scores of the episode's own title: none before that is here.
#[derive(Clone, Copy)]
pub struct HeroEpisode<'a> {
    pub episode: PlayEpisode<'a>,
    pub scores: &'a [DisplayRating],
}

impl<'a> Hero<'a> {
    /// The title on its lines, and nothing else.
    pub fn titled(title: &str) -> Self {
        let (title, subtitle) = split_title(title);
        Self {
            title: upper(title),
            subtitle: subtitle.map(upper).unwrap_or_default(),
            ..Self::default()
        }
    }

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
                synopsis(card.episode_title.as_deref(), overview)
            } else {
                overview.unwrap_or_default().to_owned()
            },
            details: details(card.resolution.as_deref(), card.audio_channels.as_deref()),
            credit: "",
            alert: "",
        }
    }

    /// `playback`: the parts of the details line that say what would play.
    pub fn of_title(
        title: &'a Title,
        episode: Option<HeroEpisode<'a>>,
        playback: &str,
        alert: &'a str,
    ) -> Self {
        let (head, tail) = split_title(&title.title);
        let overview = title.overview.as_deref();
        // The playback parts would leave an alert no room (ui-pages.md B.2 item 4).
        let credit = title.credit_line.as_deref().filter(|_| alert.is_empty());
        let playback = alert.is_empty().then_some(playback);
        Self {
            title: upper(head),
            subtitle: tail.map(upper).unwrap_or_default(),
            logo: title.logo_url.as_ref().map(|logo| logo.key()),
            backdrop: title.backdrop_url.as_ref().map(|backdrop| backdrop.key()),
            // An episode's too: the line is its series'.
            metadata: Metadata::of_title(title, None).texts(),
            ratings: score_boxes(episode.map_or(&title.ratings, |shown| shown.scores)),
            synopsis: match episode {
                Some(shown) => shown.episode.synopsis(),
                None if title.kind == "episode" => synopsis(title.subtitle.as_deref(), overview),
                None => overview.unwrap_or_default().to_owned(),
            },
            details: join(credit.into_iter().chain(playback)),
            credit: credit.unwrap_or_default(),
            alert,
        }
    }
}

/// "Dune: Part Two" is a title and a subtitle (TvDetailHero.splitDisplayTitle).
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

#[cfg(test)]
mod tests {
    use super::split_title;

    #[test]
    fn a_title_splits_where_text_stands_on_both_sides() {
        for (title, head, tail) in [
            ("A: B", "A", Some("B")),
            ("A — B", "A", Some("B")),
            ("A – B", "A", Some("B")),
            ("A - B", "A", Some("B")),
            ("A", "A", None),
            (": B", ": B", None),
            ("A: ", "A: ", None),
        ] {
            assert_eq!(split_title(title), (head, tail), "{title}");
        }
    }
}
