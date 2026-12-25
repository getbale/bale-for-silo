//! What C# asks about the page besides its drawing: what Play plays, what a card opens, the rows of "…" and of its
//! selectors, the text of the synopsis reader.

use std::collections::HashMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::TitlePage;
use super::events::Extent;
use super::other_titles::OtherTitles;
use super::part::Part;
use crate::catalog::address::Address;
use crate::catalog::card::Card;
use crate::catalog::episode_gaps::RailCard;
use crate::catalog::episodes::Episode;
use crate::catalog::synopsis_reader::reader_content;
use crate::catalog::title::credits::CastMember;
use crate::catalog::title::trailers::Trailer;
use crate::catalog::title::{Title, season_name};
use crate::catalog::title_json::{EXPLORE_COLLECTION_KEY, SectionKind, cast_key};
use crate::catalog::{answer, argument};
use crate::dotnet::{is_blank, trim_lower};
use crate::formatting::options::{SelectorKind, SelectorOption};
use crate::title_choice::owner_id;

#[derive(Serialize)]
struct Ids<'a> {
    title: &'a str,
    /// The movie or the series that the server keeps the choice of tracks for.
    owner: String,
    /// The episode Play plays, on a page of episodes.
    play: Option<&'a str>,
}

/// What Play plays.
#[derive(Serialize)]
struct Target<'a> {
    id: &'a str,
    /// The last episode its file plays, which its own title doesn't say.
    episode_number_end: Option<i64>,
}

#[derive(Deserialize)]
struct CardName {
    row: SectionKind,
    item: String,
}

/// What opening a card and its menu need. Built from the types themselves: a `Value` in between would sort the members, and C#
/// needs the kind of a trailer's source first.
#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum CardFacts<'a> {
    Episode(&'a Episode),
    /// The missing episodes that have one card together, by its id.
    MissingRun(String),
    Person(&'a CastMember),
    Trailer(&'a Trailer),
    /// In the collections row it may be a collection, which opens in a library of this type.
    #[serde(untagged)]
    Title {
        card: Value,
        library_type: Option<&'a str>,
    },
}

#[derive(Deserialize)]
struct PictureKeys {
    keys: Vec<String>,
}

/// "…": the selectors that can open, then the page's own rows below a divider.
#[derive(Serialize)]
struct More<'a> {
    rows: Vec<MoreRow<'a>>,
    divider_before: usize,
}

/// It opens a selector or does something itself.
#[derive(Default, Serialize)]
struct MoreRow<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    selector: Option<SelectorKind>,
    #[serde(skip_serializing_if = "Option::is_none")]
    action: Option<&'static str>,
    label: String,
    /// What the selector is on.
    #[serde(skip_serializing_if = "Option::is_none")]
    value: Option<String>,
    /// What a "Go to" row opens.
    #[serde(skip_serializing_if = "Option::is_none")]
    series_id: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    season: Option<i64>,
}

#[derive(Deserialize)]
struct Selector {
    kind: SelectorKind,
}

/// A file of what Play plays.
#[derive(Serialize)]
struct ShownFile {
    title: String,
    file: Option<String>,
}

/// For the debug server, which waits for the title and Play's episode.
#[derive(Serialize)]
struct Progress {
    state: &'static str,
    seasons_read: bool,
    play_loading: bool,
    has_cast: bool,
    /// The file the viewer picked.
    #[serde(skip_serializing_if = "Option::is_none")]
    file: Option<String>,
}

impl TitlePage {
    /// Answers the question `name` with JSON; null when the page has no title yet. A drawing uses up what is for one drawing
    /// only.
    pub fn call(&mut self, name: &str, input: &[u8]) -> Result<Vec<u8>, String> {
        match name {
            "draw" => self.draw(Extent::All, &argument(name, input)?),
            "top" => self.draw(Extent::Top, &argument(name, input)?),
            "ids" => answer(name, input, |_: Empty| self.ids()),
            "play" => answer(name, input, |_: Empty| self.play_target()),
            "card" => answer(name, input, |card: CardName| self.card(&card)),
            "pictures" => answer(name, input, |asked: PictureKeys| self.pictures(&asked.keys)),
            "more" => answer(name, input, |_: Empty| self.more()),
            "menu" => answer(name, input, |of: Selector| self.menu(of.kind)),
            "av1_file" => answer(name, input, |_: Empty| self.av1_file()),
            "reader" => answer(name, input, |_: Empty| {
                reader_content(self.title()?, self.hero_episode())
            }),
            "trailer" => answer(name, input, |_: Empty| self.title()?.hero_trailer()),
            "debug" => answer(name, input, |_: Empty| self.progress()),
            _ => Err(format!("unknown question {name}")),
        }
    }

    fn ids(&self) -> Option<Ids<'_>> {
        let title = self.title()?;
        Some(Ids {
            title: &title.content_id,
            owner: owner_id(title),
            play: self.play_episode().map(|episode| episode.id()),
        })
    }

    fn play_target(&self) -> Option<Target<'_>> {
        let title = self.title().filter(|title| title.can_play())?;
        if !title.plays_episodes() {
            return Some(Target {
                id: &title.play_target_id,
                episode_number_end: None,
            });
        }
        let episode = self.play_episode()?;
        Some(Target {
            id: episode.id(),
            episode_number_end: episode.number_end(),
        })
    }

    fn card(&self, CardName { row, item }: &CardName) -> Option<CardFacts<'_>> {
        let title = self.title()?;
        let named = |cards: &[Arc<Card>]| {
            let mut cards = cards.iter();
            let card = cards.find(|card| card.content_id == *item)?;
            Some(card.facts())
        };
        match row {
            SectionKind::Episodes => {
                let mut episodes = self.seasons.episodes();
                let episode = episodes.find(|(_, episode)| episode.content_id == *item);
                if let Some((_, episode)) = episode {
                    return Some(CardFacts::Episode(episode));
                }
                // Nothing opens an episode that isn't here.
                let (_, card) = self.seasons.gap_card(item)?;
                let is_run = matches!(card, RailCard::Run(_));
                is_run.then(|| CardFacts::MissingRun(card.id()))
            }
            SectionKind::Cast => {
                let mut cast = title.cast.iter().enumerate();
                let (_, member) = cast.find(|(at, member)| cast_key(*at, member) == *item)?;
                Some(CardFacts::Person(member))
            }
            SectionKind::Trailers => {
                let mut trailers = title.trailers.iter();
                trailers
                    .find(|trailer| trailer.key == *item)
                    .map(CardFacts::Trailer)
            }
            SectionKind::Collections => {
                let row = self.collections.get()?.as_ref()?;
                let card = match item.as_str() {
                    EXPLORE_COLLECTION_KEY => row.facts.collection.clone()?,
                    _ => named(row.titles.cards())?,
                };
                Some(CardFacts::Title {
                    library_type: row.library_type(&card),
                    card,
                })
            }
            SectionKind::Related => {
                let card = named(self.similar.get()?.cards())?;
                Some(CardFacts::Title {
                    card,
                    library_type: None,
                })
            }
            SectionKind::Details => None,
        }
    }

    /// The cards of other titles, which are the only ones with badges.
    fn other_titles(&self) -> impl Iterator<Item = &Card> {
        let collections = self.collections.get().and_then(Option::as_ref);
        let collections = collections.map_or(&[][..], |row| row.titles.cards());
        let similar = self.similar.get().map_or(&[][..], OtherTitles::cards);
        collections.iter().chain(similar).map(|card| &**card)
    }

    /// The address each picture key stands for. One picture may have several, signed at different times.
    fn pictures(&self, keys: &[String]) -> Vec<Option<&str>> {
        let of_title = self.title().into_iter().flat_map(|title| {
            let art = [
                &title.logo_url,
                &title.backdrop_url,
                &title.series_poster_url,
                &title.episode_rail_backdrop_url,
            ];
            let photos = title.cast.iter().map(|member| &member.photo_url);
            let trailers = title.trailers.iter().map(|trailer| &trailer.thumbnail_url);
            art.into_iter().chain(photos).chain(trailers)
        });
        let stills = self
            .seasons
            .episodes()
            .map(|(_, episode)| &episode.still_url)
            .chain(self.seasons.gaps().map(|gap| &gap.still_url));
        let posters = self.other_titles().map(|card| &card.image);
        let all = of_title.chain(stills).chain(posters);
        let addresses = all.filter_map(Option::as_ref);
        let addresses: HashMap<&str, &str> = addresses
            .map(|address: &Address| (address.key(), address.url()))
            .collect();
        let address = |key: &String| addresses.get(key.as_str()).copied();
        keys.iter().map(address).collect()
    }

    fn more(&mut self) -> More<'_> {
        let mut rows = self.selector_rows();
        let divider_before = rows.len();
        rows.extend(self.own_rows());
        More {
            rows,
            divider_before,
        }
    }

    /// None on a title that can't play: an audiobook has Favorite and Watched alone (ui-pages.md B.1, decision 41).
    fn selector_rows(&mut self) -> Vec<MoreRow<'static>> {
        let can_play = self.title().is_some_and(|title| title.can_play());
        let Some(playable) = self.playable().filter(|_| can_play).cloned() else {
            return Vec::new();
        };
        let chosen = self.picks.choice.of(&playable);
        let Some(values) = chosen.summary() else {
            return Vec::new();
        };
        let can_open = chosen.selectors();
        let row = |kind, label: &str, value| MoreRow {
            selector: Some(kind),
            label: label.to_owned(),
            value,
            ..MoreRow::default()
        };
        let audio = row(SelectorKind::Audio, "Audio", Some(values.audio));
        let subtitles = row(SelectorKind::Subtitles, "Subtitles", Some(values.subtitles));
        let edition = row(SelectorKind::Edition, "Edition", can_open.edition_label);
        let version = row(SelectorKind::Version, "Version", Some(values.version));
        // Edition before Version, as Silo's web app: an edition holds its versions (decision 38).
        let rows = [
            can_open.audio.then_some(audio),
            can_open.subtitles.then_some(subtitles),
            can_open.edition.then_some(edition),
            can_open.version.then_some(version),
        ];
        rows.into_iter().flatten().collect()
    }

    /// The rows of a selector; null when it can't open.
    fn menu(&mut self, kind: SelectorKind) -> Option<Vec<SelectorOption>> {
        let playable = Arc::clone(self.playable()?);
        let rows = self.picks.choice.of(&playable).menu(kind)?;
        self.picks.opened(playable);
        Some(rows)
    }

    /// The shown file when it is an AV1 one, whose decoder C# may warm up while the viewer reads the page.
    fn av1_file(&mut self) -> Option<ShownFile> {
        let playable = Arc::clone(self.playable()?);
        let file = self.picks.choice.of(&playable).version()?;
        let codec = trim_lower(file.codec_video.as_deref());
        (codec.as_deref() == Some("av1")).then(|| ShownFile {
            title: playable.content_id.clone(),
            file: file.file_id.clone(),
        })
    }

    fn own_rows(&self) -> Vec<MoreRow<'_>> {
        let Some(title) = self.title() else {
            return Vec::new();
        };
        let row = |action, label: String| MoreRow {
            action: Some(action),
            label,
            ..MoreRow::default()
        };
        let is_episode_shown = title.is_series() && self.episode_in_hero;
        let info = || row("show_series_info", "Show Series Info".to_owned());
        let favorite = if title.flags.is_favorite {
            "Remove from Favorites"
        } else {
            "Add to Favorites"
        };
        let mut rows = Vec::from_iter(is_episode_shown.then(info));
        rows.push(row("toggle_favorite", favorite.to_owned()));
        let watched = mark(watched_name(&title.kind), title.flags.played);
        rows.push(row("toggle_watched", watched));
        let season = self
            .seasons
            .shown()
            .map(|at| &self.seasons.rows()[at].season);
        let season = season.filter(|season| {
            is_episode_shown && season.episode_count > 0 && !season.content_id.is_empty()
        });
        rows.extend(season.map(|season| {
            let label = mark(&season.title, season.played);
            row("toggle_season_watched", label)
        }));
        rows.extend(go_to_rows(title));
        rows
    }

    fn progress(&mut self) -> Progress {
        let playable = self.playable().cloned();
        let picked = playable.and_then(|title| self.launch(&title).file_id);
        let is_loading = self.series_id().is_some() && self.seasons.is_loading();
        let own = self.own.as_ref();
        Progress {
            state: match &self.opened {
                Part::Failed if self.not_found => "not-found",
                Part::Failed => "failed",
                _ if self.title().is_some() => "loaded",
                _ => "loading",
            },
            seasons_read: self.title().is_some() && !is_loading,
            play_loading: own.is_some_and(|own| own.title.is_missing()),
            has_cast: self.title().is_some_and(|title| !title.cast.is_empty()),
            file: picked,
        }
    }
}

/// C# sends `{}` with a question that needs nothing.
#[derive(Deserialize)]
struct Empty {}

/// The kinds that Watched names (TvItemDetailScreen.watchedMarkLabel).
fn watched_name(kind: &str) -> &'static str {
    match kind {
        "series" => "Series",
        "season" => "Season",
        "episode" => "Episode",
        "movie" => "Movie",
        _ => "as",
    }
}

fn mark(name: &str, played: bool) -> String {
    let state = if played { "Unwatched" } else { "Watched" };
    format!("Mark {name} {state}")
}

/// For an episode or a season whose series didn't take its place.
fn go_to_rows(title: &Title) -> impl Iterator<Item = MoreRow<'_>> {
    let kind = title.normal_kind();
    let series_id = title.series_id.as_deref();
    let series_id = series_id.filter(|id| !is_blank(Some(id)));
    let series_id = series_id.filter(|_| matches!(kind.as_str(), "episode" | "season"));
    let season = title.season_number.filter(|&season| season > 0);
    let season = season.filter(|_| series_id.is_some() && kind == "episode");
    let to_season = season.map(|season| MoreRow {
        action: Some("go_to_season"),
        label: format!("Go to {}", season_name(season)),
        series_id,
        season: Some(season),
        ..MoreRow::default()
    });
    let to_series = series_id.map(|_| MoreRow {
        action: Some("go_to_series"),
        label: "Go to Series".to_owned(),
        series_id,
        ..MoreRow::default()
    });
    to_season.into_iter().chain(to_series)
}
