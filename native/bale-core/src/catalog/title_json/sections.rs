//! The sections of a title's page . Each is known by its kind: a late one goes between others.

use std::borrow::Cow;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::artwork_settings::EpisodeImages;
use crate::catalog::artwork::WideArtRules;
use crate::catalog::badges::Badge;
use crate::catalog::card::Card;
use crate::catalog::episode_gaps::{EpisodeGap, GapWords, RailCard, run_words};
use crate::catalog::episodes::{Episode, RailArt, Season};
use crate::catalog::face::Face;
use crate::catalog::title::Title;
use crate::catalog::title::credits::{CastMember, DetailFact};
use crate::catalog::wire::Date;
use crate::region_formats::Grouping;

/// The card that opens the whole collection (TvCollectionsExploreAllReturnKey): no content id has a NUL.
pub const EXPLORE_COLLECTION_KEY: &str = "\0collections-explore-all";

/// TvCastCrewSection.kt.
const CAST_SHOWN: usize = 24;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SectionKind {
    Episodes,
    Cast,
    Trailers,
    Collections,
    Related,
    Details,
}

impl SectionKind {
    /// Its place on the page: a series has its collections after the cast, every other title after the trailers.
    pub fn order(self, is_series: bool) -> usize {
        match self {
            Self::Episodes => 0,
            Self::Cast => 1,
            Self::Collections if is_series => 2,
            Self::Trailers => 3,
            Self::Collections => 4,
            Self::Related => 5,
            Self::Details => 6,
        }
    }
}

#[derive(Serialize)]
pub struct Section<'a> {
    pub kind: SectionKind,
    pub title: &'a str,
    /// Beside the title.
    pub count: Option<String>,
    pub shape: &'static str,
    /// Every card carries the play sign.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub play_sign: bool,
    pub cards: Vec<SectionCard<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub facts: Option<&'a [DetailFact]>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tabs: Vec<SeasonTab<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selected: Option<usize>,
    /// The card the row rests on, and once the visible slot it is put in. The page's focus sets both.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remember: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remember_slot: Option<usize>,
    /// Placeholders at the row's ends, for seasons still to come.
    #[serde(skip_serializing_if = "is_zero")]
    pub skeletons_before: usize,
    #[serde(skip_serializing_if = "is_zero")]
    pub skeletons_after: usize,
    /// The seasons aren't known yet.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub loading: bool,
    /// What stands in the place of the cards.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub empty: Option<&'static str>,
}

fn is_zero(count: &usize) -> bool {
    *count == 0
}

#[derive(Serialize)]
pub struct SectionCard<'a> {
    #[serde(flatten)]
    pub face: Face<'a>,
    /// Under a cast member's name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<&'a str>,
    /// An episode's tab.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub season: Option<usize>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub explore: bool,
    /// An episode's art when it has no picture.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title_art: Option<TitleArt<'a>>,
    /// A card for episodes that aren't here.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gap: Option<GapFace<'a>>,
}

/// What a card for an upcoming episode, or for missing ones, shows in the place of a picture and says to Narrator. Its
/// caption is the face's.
#[derive(Serialize)]
pub struct GapFace<'a> {
    pub heading: String,
    pub date: String,
    pub spoken: String,
    /// An episode's own still, else its series' art.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub still: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background: Option<&'a str>,
    /// It has aired: its picture is gray.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub missing: bool,
    /// Select does something: the card stands for several.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub opens: bool,
}

#[derive(Serialize)]
pub struct TitleArt<'a> {
    /// Empty for none: the background alone.
    pub logo: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background: Option<&'a str>,
}

#[derive(Serialize)]
pub struct SeasonTab<'a> {
    pub name: &'a str,
    /// "4 left" on a started season, else "13 episodes".
    pub count: String,
    /// The count as Narrator says it: "4 episodes left".
    pub accessible_count: String,
    /// The watched share of a started season.
    pub watched: f64,
    /// The season's number, by which events name the tab.
    pub number: i64,
}

/// The rows that don't come with the title itself.
pub struct Sections<'a> {
    pub episodes: Option<EpisodesSection<'a>>,
    pub collections: Option<CollectionsSection<'a>>,
    pub similar: &'a [Arc<Card>],
}

/// The loaded seasons' episodes back to back, under the tabs of all seasons (PM-Series-3).
pub struct EpisodesSection<'a> {
    pub seasons: Vec<&'a Season>,
    pub selected: usize,
    /// Each with its season's tab.
    pub run: Vec<(usize, RailCard<'a>)>,
    /// The viewer's date; the cards for episodes that aren't here go by it.
    pub today: Option<Date>,
    pub art: &'a WideArtRules,
    /// Placeholders before and after the cards.
    pub skeletons: (usize, usize),
    pub loading: bool,
    pub empty: bool,
}

/// One collection's other titles, ended by Explore all, or a card for each collection.
pub struct CollectionsSection<'a> {
    pub title: &'a str,
    pub cards: &'a [Arc<Card>],
    pub is_preview: bool,
}

impl<'a> Sections<'a> {
    /// In the page's order, without the empty ones.
    pub fn shown(
        self,
        title: &'a Title,
        thousands: &Grouping,
        badges: impl Fn(&Card) -> Vec<Badge>,
    ) -> Vec<Section<'a>> {
        let mut sections: Vec<Section> = Vec::new();
        let episodes = |rail| Section::episodes(rail, title, thousands);
        sections.extend(self.episodes.map(episodes));
        if title.has_supporting_sections() {
            let posters = |cards: &'a [Arc<Card>]| {
                let cards = cards.iter().map(|card| {
                    // A collection's card has none.
                    let badges = card.collection.is_none().then(|| badges(card));
                    SectionCard::from(Face::new(card, badges.unwrap_or_default()))
                });
                cards.collect()
            };
            sections.extend([Section::cast(title), Section::trailers(title)]);
            sections.extend(self.collections.map(|row| {
                let mut cards: Vec<SectionCard> = posters(row.cards);
                cards.extend(row.is_preview.then(SectionCard::explore_all));
                Section::new(SectionKind::Collections, row.title, "poster", cards)
            }));
            let related = if title.is_series() {
                "Recommended Series"
            } else {
                "Related Movies"
            };
            sections.push(Section::new(
                SectionKind::Related,
                related,
                "poster",
                posters(self.similar),
            ));
            sections.push(Section {
                facts: Some(&title.details),
                ..Section::new(SectionKind::Details, "Details", "facts", Vec::new())
            });
        }
        sections.retain(Section::is_shown);
        sections.sort_by_key(|section| section.kind.order(title.is_series()));
        sections
    }
}

/// What names a cast member's card: the person, or a place in the cast when the server doesn't say who it is.
pub fn cast_key(index: usize, member: &CastMember) -> Cow<'_, str> {
    match &member.person_id {
        Some(id) => id.into(),
        None => format!("cast:{index}").into(),
    }
}

impl<'a> Section<'a> {
    fn new(
        kind: SectionKind,
        title: &'a str,
        shape: &'static str,
        cards: Vec<SectionCard<'a>>,
    ) -> Self {
        Self {
            kind,
            title,
            count: None,
            shape,
            play_sign: false,
            cards,
            facts: None,
            tabs: Vec::new(),
            selected: None,
            remember: None,
            remember_slot: None,
            skeletons_before: 0,
            skeletons_after: 0,
            loading: false,
            empty: None,
        }
    }

    fn cast(title: &'a Title) -> Self {
        let members = title.cast.iter().take(CAST_SHOWN).enumerate();
        let cards = members.map(|(index, member)| {
            let photo = member.photo_url.as_ref().map(|photo| photo.key());
            SectionCard {
                role: Some(member.role.as_deref().unwrap_or_default()),
                ..SectionCard::from(Face::plain(cast_key(index, member), &member.name, photo))
            }
        });
        Self::new(SectionKind::Cast, "Cast & Crew", "cast", cards.collect()).counted()
    }

    fn trailers(title: &'a Title) -> Self {
        let cards = title.trailers.iter().map(|trailer| {
            let thumbnail = trailer.thumbnail_url.as_ref().map(|image| image.key());
            SectionCard::from(Face::plain(&trailer.key, &trailer.title, thumbnail))
        });
        let kind = SectionKind::Trailers;
        Self {
            play_sign: true,
            ..Self::new(kind, "Trailers & More", "wide", cards.collect()).counted()
        }
    }

    fn episodes(rail: EpisodesSection<'a>, series: &'a Title, thousands: &Grouping) -> Self {
        let cards = rail.run.iter().filter_map(|(tab, card)| {
            let card = match card {
                RailCard::Episode(episode) => SectionCard::episode(episode, series, rail.art),
                RailCard::Gap(gap) => {
                    let today = rail.today?;
                    let is_missing = !gap.is_upcoming(today);
                    SectionCard::gap(
                        card.id(),
                        gap,
                        gap.words(today),
                        is_missing,
                        series,
                        rail.art,
                    )
                }
                RailCard::Run(gaps) => {
                    let mut face = SectionCard::gap(
                        card.id(),
                        gaps[0],
                        run_words(gaps, thousands),
                        true,
                        series,
                        rail.art,
                    );
                    face.gap.as_mut()?.opens = true;
                    face
                }
            };
            Some(SectionCard {
                season: Some(*tab),
                ..card
            })
        });
        let tabs = rail.seasons.iter().map(|season| SeasonTab {
            name: &season.tab.name,
            count: season.tab.count.text(thousands),
            accessible_count: season.tab.count.spoken(thousands),
            watched: season.tab.watched,
            number: season.number,
        });
        Self {
            selected: (!rail.seasons.is_empty()).then_some(rail.selected),
            tabs: tabs.collect(),
            skeletons_before: rail.skeletons.0,
            skeletons_after: rail.skeletons.1,
            loading: rail.loading,
            empty: rail.empty.then_some("No episodes available"),
            ..Self::new(SectionKind::Episodes, "Episodes", "wide", cards.collect())
        }
    }

    /// With the number of its cards, all of which are here.
    fn counted(self) -> Self {
        Self {
            count: Some(self.cards.len().to_string()),
            ..self
        }
    }

    fn is_shown(&self) -> bool {
        let has_facts = self.facts.is_some_and(|facts| !facts.is_empty());
        !self.cards.is_empty() || has_facts || !self.tabs.is_empty() || self.loading
    }

    /// The number of places focus can have in it: the details are one.
    pub fn stops(&self) -> usize {
        match self.kind {
            SectionKind::Details => 1,
            _ => self.cards.len(),
        }
    }

    /// What names the card in this column; empty for the details.
    pub fn card_id(&self, column: usize) -> &str {
        self.cards.get(column).map_or("", |card| &card.face.id)
    }

    /// Where the card `id` is: one title may have two, so its old place goes first.
    pub fn column_of(&self, id: &str, old: usize) -> Option<usize> {
        if self.kind == SectionKind::Details {
            return Some(0);
        }
        let is_it = |card: &SectionCard| card.face.id == id;
        match self.cards.get(old) {
            Some(card) if is_it(card) => Some(old),
            _ => self.cards.iter().position(is_it),
        }
    }
}

impl<'a> From<Face<'a>> for SectionCard<'a> {
    fn from(face: Face<'a>) -> Self {
        Self {
            face,
            role: None,
            season: None,
            explore: false,
            title_art: None,
            gap: None,
        }
    }
}

impl<'a> SectionCard<'a> {
    fn explore_all() -> Self {
        Self {
            explore: true,
            ..Self::from(Face::plain(EXPLORE_COLLECTION_KEY, "Explore all", None))
        }
    }

    fn episode(episode: &'a Episode, series: &'a Title, rules: &'a WideArtRules) -> Self {
        let (picture, title_art) = match episode.rail_art(series, rules) {
            RailArt::Picture(still) => (Some(still.key()), None),
            RailArt::TitleArt { logo, background } => {
                let logo = logo.map(|logo| logo.key()).unwrap_or_default();
                let background = background.map(|background| background.key());
                (None, Some(TitleArt { logo, background }))
            }
            RailArt::None => (None, None),
        };
        let mut face = Face::plain(&episode.content_id, episode.rail_caption(), picture);
        face.progress = episode.progress;
        face.watched = episode.played;
        Self {
            title_art,
            ..Self::from(face)
        }
    }

    /// The still would tell what happens in it, as any unwatched episode's.
    fn gap(
        id: String,
        gap: &'a EpisodeGap,
        words: GapWords,
        is_missing: bool,
        series: &'a Title,
        rules: &'a WideArtRules,
    ) -> Self {
        let is_hidden = rules.episode_images == EpisodeImages::HideUnwatched;
        let still = gap.still_url.as_ref().filter(|_| !is_hidden);
        let wide = series.episode_rail_backdrop_url.as_ref();
        let background = wide.or(series.series_poster_url.as_ref());
        let background = background.filter(|_| still.is_none());
        Self {
            gap: Some(GapFace {
                heading: words.heading,
                date: words.date,
                spoken: words.spoken,
                still: still.map(|still| still.key()),
                background: background.map(|art| art.key()),
                missing: is_missing,
                opens: false,
            }),
            ..Self::from(Face::plain(id, words.caption, None))
        }
    }
}
