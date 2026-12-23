//! The page's drawing (`catalog/title_json.rs`) from what it has now, and whose tracks its details line names.

use std::sync::LazyLock;

use serde::Serialize;

use super::TitlePage;
use super::events::Extent;
use super::focus::Outlook;
use super::other_titles::OtherTitles;
use super::seasons::Rail;
use crate::artwork_settings::EpisodeImages;
use crate::catalog::artwork::WideArtRules;
use crate::catalog::title_json::{
    CollectionsSection, DrawOptions, EpisodesSection, SectionKind, Sections, TitleJson, Top,
};
use crate::layout_tokens::{LayoutPlatform, compute};

/// The episodes the rail shows at once.
static SLOTS: LazyLock<usize> = LazyLock::new(|| {
    let layout = compute(LayoutPlatform::XBOX).expect("the Xbox has a layout");
    layout.wide.count as usize
});

/// Where the rail puts the episode a page opens with.
pub fn middle_slot() -> usize {
    (*SLOTS - 1) / 2
}

/// While the settings can't be read.
static USUAL_ART: WideArtRules = WideArtRules {
    show_title_art: true,
    episode_images: EpisodeImages::Unknown,
};

/// Whose tracks the details line names.
#[derive(Serialize)]
pub struct Line<'a> {
    title: &'a str,
    play: Option<&'a str>,
    /// What Play plays, or its own title, is still to come: the line before this one stays.
    transitioning: bool,
}

impl TitlePage {
    /// The whole page, or the hero and the buttons alone; null before its title is here.
    pub(super) fn draw(&mut self, what: Extent, options: &DrawOptions) -> Result<Vec<u8>, String> {
        let json = self.drawing(what, options, |drawing| serde_json::to_vec(drawing));
        json.unwrap_or_else(|| Ok(b"null".to_vec()))
            .map_err(|_| "a title page's drawing is no JSON".to_owned())
    }

    /// Lets `read` have the page's drawing. What is for one drawing only is in the first that has a place for it: a slot, and
    /// focus that is put back.
    pub(super) fn drawing<T>(
        &mut self,
        what: Extent,
        options: &DrawOptions,
        read: impl FnOnce(&TitleJson) -> T,
    ) -> Option<T> {
        let top = self.top()?;
        let mut drawing = match what {
            Extent::All => TitleJson::all(top, self.sections(), options),
            Extent::Top => TitleJson::top(top, options),
        };
        let placed = self.focus.place_rows(&mut drawing.sections);
        let outlook = self.outlook(what == Extent::All);
        let back = self.focus.place_back(&drawing, &outlook);
        drawing.focus = back.or_else(|| self.focus.place(&drawing, &outlook));
        let to = drawing.focus.map(|to| self.focus.spot_at(to, &drawing));
        let read = read(&drawing);
        self.focus.drawn(&placed, back.is_some(), to);
        Some(read)
    }

    fn outlook(&self, has_rows: bool) -> Outlook {
        let is_loading = self.series_id().is_some() && self.seasons.is_loading();
        Outlook {
            is_series: self.title().is_some_and(|title| title.is_series()),
            rows_to_come: has_rows.then(|| self.rows_to_come()),
            buttons_to_come: is_loading && self.play_episode().is_none(),
        }
    }

    pub(super) fn top(&self) -> Option<Top<'_>> {
        let title = self.title()?;
        let own = self.own.as_ref().and_then(|own| own.title.get());
        Some(Top {
            title,
            play: self.play_episode(),
            episode_scores: self
                .hero_episode()
                .map(|_| own.map_or(&[][..], |own| &own.ratings)),
            alert: &self.alert,
        })
    }

    pub(super) fn sections(&self) -> Sections<'_> {
        let collections = self.collections.get().and_then(Option::as_ref);
        Sections {
            episodes: self.episodes_section(),
            collections: collections.map(|row| CollectionsSection {
                title: &row.facts.title,
                cards: row.titles.cards(),
                is_preview: row.facts.collection.is_some(),
            }),
            similar: self.similar.get().map_or(&[], OtherTitles::cards),
        }
    }

    /// There from the first drawing on; left out when there are no seasons or they can't be read. An episode's still may be
    /// a spoiler, so no card is drawn before the settings are known.
    fn episodes_section(&self) -> Option<EpisodesSection<'_>> {
        self.series_id()?;
        let seasons = self.seasons.rows();
        let loading = self.seasons.are_missing();
        if seasons.is_empty() && !loading {
            return None;
        }
        let Rail {
            cards,
            placeholders,
            is_empty,
        } = self.seasons.rail(*SLOTS, !self.art.is_missing());
        Some(EpisodesSection {
            seasons: seasons.iter().map(|row| &row.season).collect(),
            selected: self.seasons.shown().unwrap_or(0),
            run: cards,
            art: self.art.get().unwrap_or(&USUAL_ART),
            skeletons: placeholders,
            loading,
            empty: is_empty,
        })
    }

    /// The rows whose cards are still being read.
    fn rows_to_come(&self) -> Vec<SectionKind> {
        let rows = [
            (
                SectionKind::Episodes,
                self.art.is_missing() || self.seasons.is_loading(),
            ),
            (SectionKind::Collections, self.collections.is_missing()),
            (SectionKind::Related, self.similar.is_missing()),
        ];
        let to_come = rows.into_iter().filter(|(_, is_to_come)| *is_to_come);
        to_come.map(|(row, _)| row).collect()
    }

    pub(super) fn line(&self) -> Option<Line<'_>> {
        let title = self.title()?;
        let play = self.play_episode();
        let transitioning = match (&self.own, self.series_id()) {
            (Some(own), _) => own.title.is_missing(),
            (None, Some(_)) => self.seasons.is_loading(),
            (None, None) => false,
        };
        Some(Line {
            title: &title.content_id,
            play: play.map(|episode| episode.id()),
            transitioning,
        })
    }
}
