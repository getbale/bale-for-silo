//! What the page can be asked besides its drawing: what Play plays, what a card opens, the rows of "…" and of its
//! selectors, the text of the synopsis reader.

use std::collections::HashMap;
use std::sync::Arc;

use serde::Serialize;

use super::TitlePage;
use super::other_titles::OtherTitles;
use super::part::Part;
use crate::catalog::address::Address;
use crate::catalog::card::Card;
use crate::catalog::collections::CollectionTarget;
use crate::catalog::episode_gaps::RailCard;
use crate::catalog::episodes::Episode;
use crate::catalog::synopsis_reader::{ReaderContent, reader_content};
use crate::catalog::title::credits::CastMember;
use crate::catalog::title::trailers::Trailer;
use crate::catalog::title::{Title, season_name};
use crate::catalog::title_json::{EXPLORE_COLLECTION_KEY, SectionKind, cast_key};
use crate::dotnet::{is_blank, trim_lower};
use crate::formatting::options::{SelectorKind, SelectorOption};
use crate::title_choice::owner_id;

#[derive(Serialize)]
pub struct Ids<'a> {
    pub title: &'a str,
    /// The movie or the series that the server keeps the choice of tracks for.
    pub owner: String,
    /// The episode Play plays, on a page of episodes.
    pub play: Option<&'a str>,
}

/// What Play plays.
#[derive(Serialize)]
pub struct Target<'a> {
    pub id: &'a str,
    /// The last episode its file plays, which its own title doesn't say.
    pub episode_number_end: Option<i64>,
}

/// What opening a card and its menu need.
pub enum CardFacts<'a> {
    Episode(&'a Episode),
    /// The missing episodes that have one card together, by its id.
    MissingRun(String),
    Person(&'a CastMember),
    Trailer(&'a Trailer),
    /// Another title, or a collection that holds the page's: that opens in a library of this type.
    Title {
        card: &'a Card,
        library_type: Option<&'a str>,
    },
    /// Explore all, of the one collection whose titles the row shows.
    Explore {
        title: &'a str,
        collection: &'a CollectionTarget,
        library_type: Option<&'a str>,
    },
}

/// "…": the selectors that can open, then the page's own rows below a divider.
#[derive(Debug, PartialEq, Serialize)]
pub struct More {
    pub rows: Vec<MoreRow>,
    pub divider_before: usize,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct MoreRow {
    #[serde(flatten)]
    pub action: MoreAction,
    pub label: String,
    /// What the selector is on.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
}

/// What a row of "…" does.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum MoreAction {
    ShowSeriesInfo,
    ToggleFavorite,
    ToggleWatched,
    ToggleSeasonWatched,
    GoToSeason {
        series_id: String,
        season: i64,
    },
    GoToSeries {
        series_id: String,
    },
    #[serde(untagged)]
    Open {
        selector: SelectorKind,
    },
}

/// A file of what Play plays.
#[derive(Debug, PartialEq, Serialize)]
pub struct ShownFile {
    pub title: String,
    pub file: Option<String>,
}

/// For the debug server, which waits for the title and Play's episode.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Progress {
    pub state: &'static str,
    pub seasons_read: bool,
    pub play_loading: bool,
    pub has_cast: bool,
    /// The file the viewer picked.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
}

impl TitlePage {
    /// What the title is called; None: it isn't read yet.
    pub fn name(&self) -> Option<&str> {
        self.title().map(|title| title.title.as_str())
    }

    pub fn ids(&self) -> Option<Ids<'_>> {
        let title = self.title()?;
        Some(Ids {
            title: &title.content_id,
            owner: owner_id(title),
            play: self.play_episode().map(|episode| episode.id()),
        })
    }

    pub fn play_target(&self) -> Option<Target<'_>> {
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

    /// The text of the synopsis reader; None when there is nothing to read.
    pub fn reader(&self) -> Option<ReaderContent<'_>> {
        reader_content(self.title()?, self.hero_episode())
    }

    /// What the button Trailer plays.
    pub fn hero_trailer(&self) -> Option<&Trailer> {
        self.title()?.hero_trailer()
    }

    pub fn card(&self, row: SectionKind, item: &str) -> Option<CardFacts<'_>> {
        let title = self.title()?;
        match row {
            SectionKind::Episodes => {
                let mut episodes = self.seasons.episodes();
                let episode = episodes.find(|(_, episode)| episode.content_id == item);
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
                let (_, member) = cast.find(|(at, member)| cast_key(*at, member) == item)?;
                Some(CardFacts::Person(member))
            }
            SectionKind::Trailers => {
                let mut trailers = title.trailers.iter();
                trailers
                    .find(|trailer| trailer.key == item)
                    .map(CardFacts::Trailer)
            }
            SectionKind::Collections => {
                let row = self.collections.get()?.as_ref()?;
                if item == EXPLORE_COLLECTION_KEY {
                    let collection = row.facts.collection.as_ref()?;
                    return Some(CardFacts::Explore {
                        title: &row.facts.title,
                        library_type: row.library_type(collection),
                        collection,
                    });
                }
                let card = named(row.titles.cards(), item)?;
                let collection = card.collection.as_ref();
                Some(CardFacts::Title {
                    library_type: collection.and_then(|collection| row.library_type(collection)),
                    card,
                })
            }
            SectionKind::Related => Some(CardFacts::Title {
                card: named(self.similar.get()?.cards(), item)?,
                library_type: None,
            }),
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
    pub fn pictures(&self, keys: &[String]) -> Vec<Option<&Address>> {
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
        let addresses: HashMap<&str, &Address> = addresses
            .map(|address: &Address| (address.key(), address))
            .collect();
        let address = |key: &String| addresses.get(key.as_str()).copied();
        keys.iter().map(address).collect()
    }

    pub fn more(&mut self) -> More {
        let mut rows = self.selector_rows();
        let divider_before = rows.len();
        rows.extend(self.own_rows());
        More {
            rows,
            divider_before,
        }
    }

    /// None on a title that can't play: an audiobook has Favorite and Watched alone (ui-pages.md B.1, decision 41).
    fn selector_rows(&mut self) -> Vec<MoreRow> {
        let can_play = self.title().is_some_and(|title| title.can_play());
        let Some(playable) = self.playable().filter(|_| can_play).cloned() else {
            return Vec::new();
        };
        let chosen = self.picks.choice.of(&playable);
        let Some(values) = chosen.summary() else {
            return Vec::new();
        };
        let can_open = chosen.selectors();
        let row = |selector, label: &str, value| MoreRow {
            action: MoreAction::Open { selector },
            label: label.to_owned(),
            value,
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
    pub fn menu(&mut self, kind: SelectorKind) -> Option<Vec<SelectorOption>> {
        let playable = Arc::clone(self.playable()?);
        let rows = self.picks.choice.of(&playable).menu(kind)?;
        self.picks.opened(playable);
        Some(rows)
    }

    /// The shown file when it is an AV1 one, whose decoder may be warmed up while the viewer reads the
    /// page.
    pub fn av1_file(&mut self) -> Option<ShownFile> {
        let playable = Arc::clone(self.playable()?);
        let file = self.picks.choice.of(&playable).version()?;
        let codec = trim_lower(file.codec_video.as_deref());
        (codec.as_deref() == Some("av1")).then(|| ShownFile {
            title: playable.content_id.clone(),
            file: file.file_id.clone(),
        })
    }

    fn own_rows(&self) -> Vec<MoreRow> {
        let Some(title) = self.title() else {
            return Vec::new();
        };
        let row = |action, label: String| MoreRow {
            action,
            label,
            value: None,
        };
        let is_episode_shown = title.is_series() && self.episode_in_hero;
        let info = || row(MoreAction::ShowSeriesInfo, "Show Series Info".to_owned());
        let favorite = if title.flags.is_favorite {
            "Remove from Favorites"
        } else {
            "Add to Favorites"
        };
        let mut rows = Vec::from_iter(is_episode_shown.then(info));
        rows.push(row(MoreAction::ToggleFavorite, favorite.to_owned()));
        let watched = mark(watched_name(&title.kind), title.flags.played);
        rows.push(row(MoreAction::ToggleWatched, watched));
        let season = self
            .seasons
            .shown()
            .map(|at| &self.seasons.rows()[at].season);
        let season = season.filter(|season| {
            is_episode_shown && season.episode_count > 0 && !season.content_id.is_empty()
        });
        rows.extend(season.map(|season| {
            let label = mark(&season.title, season.played);
            row(MoreAction::ToggleSeasonWatched, label)
        }));
        rows.extend(go_to_rows(title));
        rows
    }

    pub fn progress(&mut self) -> Progress {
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

fn named<'a>(cards: &'a [Arc<Card>], id: &str) -> Option<&'a Card> {
    let mut cards = cards.iter();
    cards.find(|card| card.content_id == id).map(|card| &**card)
}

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
fn go_to_rows(title: &Title) -> impl Iterator<Item = MoreRow> {
    let kind = title.normal_kind();
    let series_id = title.series_id.as_deref();
    let series_id = series_id.filter(|id| !is_blank(Some(id)));
    let series_id = series_id.filter(|_| matches!(kind.as_str(), "episode" | "season"));
    let season = title.season_number.filter(|&season| season > 0);
    let season = season.filter(|_| series_id.is_some() && kind == "episode");
    let row = |action, label| MoreRow {
        action,
        label,
        value: None,
    };
    let to_season = season.zip(series_id).map(|(season, series)| {
        let series_id = series.to_owned();
        let action = MoreAction::GoToSeason { series_id, season };
        row(action, format!("Go to {}", season_name(season)))
    });
    let to_series = series_id.map(|series| {
        let series_id = series.to_owned();
        row(
            MoreAction::GoToSeries { series_id },
            "Go to Series".to_owned(),
        )
    });
    to_season.into_iter().chain(to_series)
}
