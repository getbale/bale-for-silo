//! A page's rows (in C#: `MediaRow`, `LandingRowsReference`). Order and contents are the server's; a row without a card is
//! left out.

use std::borrow::Cow;
use std::collections::HashSet;
use std::sync::Arc;

use serde::Deserialize;
use serde_json::{Value, json};

use super::address::Resolver;
use super::artwork::WideArtRules;
use super::card::Card;
use super::collections;
use super::wire::{CatalogItem, RecommendationRow, RecommendationRowCollection, Section};
use crate::artwork_settings::EpisodeImages;
use crate::catalog_browse::in_media_scope;
use crate::dotnet::{contains_ignore_case, is_blank, trim_lower};

/// SectionRowLimits.kt: full sections live on their paged "Explore all" screen.
const CARDS_PER_ROW: usize = 20;

#[derive(Clone, Debug, Default)]
pub struct Row {
    pub id: String,
    pub title: String,
    pub section_type: String,
    pub featured: bool,
    /// 16:9 cards: Continue Watching and Next Up.
    pub wide: bool,
    pub cards: Vec<Arc<Card>>,
    /// The library its titles open in: the page's, else the one library that a section of Home is about.
    pub library_id: Option<String>,
    /// Only server-defined sections have a full page.
    pub explore: Option<ExploreSource>,
    /// The section's `total_count`; 0 when absent, which proves nothing.
    pub total_count: i64,
    /// The section's `item_limit`; 0 when absent.
    pub item_limit: i64,
}

#[derive(Clone, Debug)]
pub struct ExploreSource {
    /// Absent for a section of Home.
    pub library_id: Option<String>,
    /// "movie" or "series" on a page of a mixed library that shows only those.
    pub media_scope: Option<String>,
}

impl Row {
    pub fn is_collections(&self) -> bool {
        self.section_type == collections::SECTION_TYPE
    }

    pub fn is_progress(&self) -> bool {
        is_progress_type(&self.section_type)
    }

    /// Continue Watching, whose cards play from where they were left; Next Up isn't.
    pub fn is_continue_watching(&self) -> bool {
        is_any_of(&self.section_type, &CONTINUE_WATCHING)
    }

    /// tvOS SectionRow.swift showsWholeSection (owner 2026-12-04: match tvOS): only Continue Watching and In Progress
    /// count their own list. Next Up keeps Explore all, because it is cut at its limit before dismissed series are
    /// dropped. The row must report a total no larger than its cards and hold fewer cards than its limit, because a
    /// row filled to its limit was cut there.
    pub fn shows_whole_list(&self) -> bool {
        let kind = trim_lower(Some(&self.section_type));
        if !matches!(kind.as_deref(), Some("continue_watching" | "in_progress")) {
            return false;
        }
        let most = CARDS_PER_ROW as i64;
        let limit = if self.item_limit > 0 {
            self.item_limit.min(most)
        } else {
            most
        };
        let count = self.cards.len() as i64;
        count < limit && (1..=count).contains(&self.total_count)
    }

    /// SectionRowLimits.kt offersExploreAll: even a short row can have titles hidden by Home's cross-row
    /// deduplication, unless it is a playback row known to hold its whole list. A row of collections shows every card.
    pub fn offers_explore_all(&self) -> bool {
        self.explore.is_some()
            && !self.featured
            && !self.is_collections()
            && !self.cards.is_empty()
            && !self.shows_whole_list()
    }

    /// A card's identity in this row (in C#: `BrowseFocus.CardKey`; TvMediaRow.kt): a progress row keys an episode by its
    /// series, so that focus stays on the show when the row moves on to its next episode.
    pub fn card_key<'a>(&self, card: &'a Card) -> Cow<'a, str> {
        match card.show_id() {
            Some(show) if self.is_progress() => Cow::Owned(format!("\0series:{show}")),
            _ => Cow::Borrowed(&card.content_id),
        }
    }

    pub fn facts(&self) -> Value {
        let mut facts = json!({
            "id": self.id,
            "title": self.title,
            "section_type": self.section_type,
            "featured": self.featured,
            "wide": self.wide,
            "cards": self.cards.len(),
            "explore_all": self.offers_explore_all(),
            "collections": self.is_collections(),
            "opens_in": self.library_id,
        });
        if let Some(explore) = &self.explore {
            facts["library_id"] = json!(explore.library_id);
            facts["media_scope"] = json!(explore.media_scope);
        }
        facts
    }
}

const CONTINUE_WATCHING: [&str; 2] = ["continue", "in_progress"];
const NEXT_UP: [&str; 2] = ["next_up", "up_next"];

/// Continue Watching / Next Up by their section type.
fn is_progress_type(section_type: &str) -> bool {
    is_any_of(section_type, &CONTINUE_WATCHING) || is_any_of(section_type, &NEXT_UP)
}

fn is_any_of(section_type: &str, names: &[&str]) -> bool {
    let mut names = names.iter();
    names.any(|name| contains_ignore_case(Some(section_type), name))
}

/// What the rows of `landing.sections` depend on besides the answer. The caption options of a row of collections
/// (`active_profile_id`, `owners`, `show_counts`) may be given too; nothing shown depends on them (collections.rs).
#[derive(Deserialize)]
pub struct SectionsOptions {
    pub server: String,
    /// Absent on Home.
    #[serde(default)]
    pub library_id: Option<String>,
    /// What the library's page shows of it: "movie", "series" or, absent, all.
    #[serde(default)]
    pub media_scope: Option<String>,
    #[serde(default = "shown")]
    pub show_title_art: bool,
    #[serde(default)]
    pub episode_images: EpisodeImages,
    /// The libraries TV shows the profile; absent while they aren't known.
    #[serde(default)]
    pub shown_library_ids: Option<HashSet<String>>,
}

fn shown() -> bool {
    true
}

#[derive(Deserialize)]
pub struct DiscoverOptions {
    pub server: String,
}

/// The rows of Home or of a library's landing.
pub fn from_sections(sections: Vec<Section>, options: &SectionsOptions) -> Vec<Row> {
    let resolver = Resolver::new(&options.server);
    let art_rules = WideArtRules {
        show_title_art: options.show_title_art,
        episode_images: options.episode_images,
    };
    let rows = sections.into_iter().map(|section| {
        if section.section_type.as_deref() == Some(collections::SECTION_TYPE) {
            collection_row(section, options, &resolver)
        } else {
            section_row(section, options, &art_rules, &resolver)
        }
    });
    rows.filter(|row| !row.cards.is_empty()).collect()
}

fn section_row(
    section: Section,
    options: &SectionsOptions,
    art_rules: &WideArtRules,
    resolver: &Resolver,
) -> Row {
    // Servers without section_item_limit_max send whole sections; long rows cost memory on a console.
    let mut items = section.items.unwrap_or_default();
    items.truncate(CARDS_PER_ROW);
    let section_type = section.section_type.unwrap_or_default();
    // The server marks the cards of a progress row with item_source.
    let marked = |source: &Option<String>| source.as_ref().is_some_and(|source| !source.is_empty());
    let wide =
        items.iter().any(|item| marked(&item.item_source)) || is_progress_type(&section_type);
    let explore = (!is_blank(section.id.as_deref())).then(|| ExploreSource {
        library_id: options.library_id.clone(),
        media_scope: options.media_scope.clone(),
    });
    let named = section.library_id.filter(|id| !is_blank(Some(id)));
    Row {
        id: section.id.unwrap_or_default(),
        title: section.title.unwrap_or_default(),
        section_type,
        featured: section.featured == Some(true),
        wide,
        cards: items
            .into_iter()
            .map(|item| Arc::new(Card::new(item, wide.then_some(art_rules), resolver)))
            .collect(),
        library_id: options.library_id.clone().or(named),
        explore,
        total_count: section.total_count.unwrap_or(0),
        item_limit: section.item_limit.unwrap_or(0),
    }
}

/// Every collection it can open (never capped), no Explore all, and never the hero: a featured flag is ignored.
fn collection_row(section: Section, options: &SectionsOptions, resolver: &Resolver) -> Row {
    let cards = collections::cards(
        section.collections.unwrap_or_default(),
        options.library_id.is_none(),
        options.shown_library_ids.as_ref(),
        resolver,
    );
    Row {
        id: section.id.unwrap_or_default(),
        title: section.title.unwrap_or_default(),
        section_type: collections::SECTION_TYPE.to_owned(),
        cards: cards.into_iter().map(Arc::new).collect(),
        ..Row::default()
    }
}

/// What a library's Recommended shows of its rows (TvLibraryDetailScreen.kt): none of the featured ones, and only
/// the scope's titles. A row of collections keeps its cards, which name no media type.
pub fn recommended(mut rows: Vec<Row>, media_scope: Option<&str>) -> Vec<Row> {
    for row in rows.iter_mut().filter(|row| !row.is_collections()) {
        row.cards.retain(|card| {
            is_visible_type(Some(&card.kind)) && in_media_scope(media_scope, Some(&card.kind))
        });
    }
    rows.retain(|row| !row.featured && !row.cards.is_empty());
    rows
}

/// For You's rows. A row whose titles the TV can't open is left out, so that only visible rows decide whether For You
/// is empty (TvRecommendationsScreen.kt).
pub fn from_recommendations(
    answer: RecommendationRowCollection,
    options: &DiscoverOptions,
) -> Vec<Row> {
    let resolver = Resolver::new(&options.server);
    let rows = answer.items.into_iter().flatten();
    rows.map(|row| recommendation_row(row, &resolver))
        .filter(|row| !row.cards.is_empty())
        .collect()
}

fn recommendation_row(row: RecommendationRow, resolver: &Resolver) -> Row {
    Row {
        id: row.key.unwrap_or_default(),
        title: row.title.unwrap_or_default(),
        section_type: row.kind.unwrap_or_default(),
        cards: posters(row.items.unwrap_or_default(), resolver),
        ..Row::default()
    }
}

/// The poster cards of the titles TV can open.
pub fn posters(items: Vec<CatalogItem>, resolver: &Resolver) -> Vec<Arc<Card>> {
    items
        .into_iter()
        .filter(|item| is_visible_type(item.kind.as_deref()))
        .map(|item| Arc::new(Card::new(item, None, resolver)))
        .collect()
}

/// `BrowseFeed.IsVisibleTvType`: audiobooks only with `show_audiobooks`.
pub fn is_visible_with(kind: Option<&str>, show_audiobooks: bool) -> bool {
    is_visible_type(kind)
        && (show_audiobooks
            || !matches!(
                trim_lower(kind).as_deref(),
                Some("audiobook" | "audiobooks")
            ))
}

/// TvMediaTypeFilters.kt / MediaMode.kt: TV has no ebook, comic or manga reader (`BrowseFeed.IsVisibleTvType` with
/// audiobooks shown).
pub fn is_visible_type(kind: Option<&str>) -> bool {
    !matches!(
        trim_lower(kind).as_deref(),
        Some("ebook" | "ebooks" | "book" | "books" | "comic" | "comics" | "manga" | "reading")
    )
}
