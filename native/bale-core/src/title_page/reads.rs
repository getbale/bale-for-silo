//! What the page reads. No rule says what to read after what: after each event the page asks for everything it wants, hasn't
//! got and isn't being read. An answer counts while the page waits for its number, and then for nothing.

use std::sync::Arc;

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use super::draw::middle_slot;
use super::events::{Extent, Read, Step};
use super::other_titles::{Collections, OtherTitles};
use super::part::Part;
use super::{OwnTitle, TitlePage};
use crate::artwork_settings::EpisodeImages;
use crate::catalog::Page;
use crate::catalog::artwork::WideArtRules;
use crate::catalog::episodes::Season;
use crate::catalog::title::Title;
use crate::catalog::title_json::SectionKind;

/// The reads that are under way, each with its number. A number is never used twice, nor for a write.
#[derive(Debug, Default)]
pub struct Reads {
    last: u32,
    under_way: Vec<(u32, Read)>,
}

impl Reads {
    /// No answer that is still to come counts any more.
    pub fn forgotten(&self) -> Self {
        Self {
            last: self.last,
            under_way: Vec::new(),
        }
    }

    /// What the server knows of the viewer has changed: the reads that tell it are no longer waited for. That of a saved
    /// choice's tracks goes on: it is made anew while something is being written.
    pub fn drop_watched(&mut self) {
        self.under_way.retain(|(_, read)| {
            matches!(
                read,
                Read::Art | Read::Similar { .. } | Read::Collections { .. } | Read::Tracks { .. }
            )
        });
    }

    /// The viewer has picked another track.
    pub fn drop_tracks(&mut self) {
        self.under_way
            .retain(|(_, read)| !matches!(read, Read::Tracks { .. }));
    }

    pub fn number(&mut self) -> u32 {
        self.last += 1;
        self.last
    }

    #[cfg(test)]
    pub fn waits_for(&self, ask: u32) -> bool {
        self.under_way.iter().any(|(number, _)| *number == ask)
    }

    fn is_under_way(&self, read: &Read) -> bool {
        self.under_way.iter().any(|(_, other)| other == read)
    }

    fn has_state(&self) -> bool {
        let mut reads = self.under_way.iter();
        reads.any(|(_, read)| matches!(read, Read::State { .. }))
    }

    pub fn start(&mut self, read: Read) -> Step {
        let ask = self.number();
        self.under_way.push((ask, read.clone()));
        Step::Read { ask, read }
    }

    fn end(&mut self, ask: u32) -> Option<Read> {
        let at = self
            .under_way
            .iter()
            .position(|(number, _)| *number == ask)?;
        Some(self.under_way.swap_remove(at).1)
    }
}

/// The answer of the read `art`.
#[derive(Deserialize)]
struct ArtFacts {
    title_art: bool,
    episode_images: EpisodeImages,
}

impl TitlePage {
    /// While the viewer is away nothing new is read, nor before the page is opened.
    pub(super) fn ask(&mut self, steps: &mut Vec<Step>) {
        if self.is_away || self.id.is_empty() {
            return;
        }
        for read in self.wanted() {
            if self.reads.is_under_way(&read) {
                continue;
            }
            if matches!(read, Read::State { .. }) {
                self.writes.state_asked();
            }
            steps.push(self.reads.start(read));
        }
        self.is_art_due = false;
        self.are_collections_due = false;
    }

    fn wanted(&self) -> Vec<Read> {
        let Some(title) = self.title() else {
            return self.wanted_title().into_iter().collect();
        };
        let id = || title.content_id.clone();
        let mut reads = Vec::new();
        if let Some(series) = self.series_id() {
            reads.extend(self.seasons.are_missing().then(|| Read::Seasons {
                id: series.to_owned(),
            }));
            let is_art_wanted = self.art.is_missing() || self.is_art_due;
            reads.extend(is_art_wanted.then_some(Read::Art));
            let episodes = |season: &Season| Read::Episodes {
                id: series.to_owned(),
                season: season.number,
                season_id: season.content_id.clone(),
            };
            let to_land_on = self.season_to_land_on();
            let is_read = |season: &Season| {
                to_land_on.is_some_and(|other| other.number == season.number)
                    || self.reads.is_under_way(&episodes(season))
            };
            let next = self.seasons.next_read(is_read);
            reads.extend(to_land_on.into_iter().chain(next).map(episodes));
        }
        if self.outdated.is_some() && !self.reads.has_state() {
            reads.push(self.state_read(title));
        }
        if let Some(own) = &self.own
            && own.title.is_missing()
        {
            reads.push(Read::Episode { id: own.id.clone() });
        }
        let are_collections_wanted = self.collections.is_missing() || self.are_collections_due;
        if title.asks_for_collections() && are_collections_wanted {
            let kind = title.kind.clone();
            reads.push(Read::Collections { id: id(), kind });
        }
        if title.has_supporting_sections() && self.similar.is_missing() {
            reads.push(Read::Similar { id: id() });
        }
        reads
    }

    /// The title that was opened, then the series that takes its place.
    fn wanted_title(&self) -> Option<Read> {
        let id = match &self.opened {
            Part::Missing => self.id.as_str(),
            Part::Here(title) => title.series_entry()?.series_id,
            Part::Failed => return None,
        };
        Some(Read::Title { id: id.to_owned() })
    }

    /// `page`: what the read brought, when that isn't in `facts`.
    pub(super) fn answered(
        &mut self,
        ask: u32,
        facts: Value,
        page: Option<&Page>,
    ) -> Result<(), String> {
        let Some(read) = self.reads.end(ask) else {
            return Ok(());
        };
        match (read, page) {
            (Read::Title { .. }, Some(Page::Title(title))) => self.title_came(title),
            (Read::Episode { id }, Some(Page::Title(title))) => {
                let own = self.own.as_mut().filter(|own| own.id == id);
                if let Some(own) = own {
                    own.title = Part::Here(Arc::clone(title));
                    self.show(Extent::Top);
                }
            }
            (Read::Tracks { .. }, Some(Page::Title(title))) => self.take_tracks(title),
            (Read::Seasons { .. }, Some(Page::Seasons(seasons))) => {
                self.seasons.came(seasons.clone());
                self.show(Extent::All);
            }
            (Read::Episodes { season, .. }, Some(Page::Episodes(episodes))) => {
                self.show_if(self.seasons.shows(season));
                self.seasons.episodes_came(season, episodes);
            }
            (Read::Similar { .. }, Some(Page::Landing(cards))) => {
                self.show_if(!cards.rows.is_empty());
                self.similar = Part::Here(OtherTitles::from(cards));
            }
            (Read::Collections { .. }, Some(Page::Landing(cards))) => {
                self.collections = Part::Here(Some(Collections {
                    facts: read_facts(facts)?,
                    titles: OtherTitles::from(cards),
                }));
                self.show(Extent::All);
            }
            (Read::Collections { .. }, None) => {
                self.show_if(matches!(self.collections, Part::Here(Some(_))));
                self.collections = Part::Here(None);
            }
            (Read::State { playing, .. }, Some(Page::TitleState(state))) => {
                self.take_state(playing.as_deref(), state);
            }
            (Read::Art, None) => {
                let ArtFacts {
                    title_art,
                    episode_images,
                } = read_facts(facts)?;
                self.art = Part::Here(WideArtRules {
                    show_title_art: title_art,
                    episode_images,
                });
                self.show_if(!self.seasons.is_loading());
            }
            _ => return Err("an answer is of another kind than its read".to_owned()),
        }
        self.show_if(self.focus.is_waiting());
        Ok(())
    }

    /// Only the first title is one the page can't do without; anything else that fails leaves the page as it is.
    pub(super) fn failed(
        &mut self,
        ask: u32,
        not_found: bool,
        message: String,
        steps: &mut Vec<Step>,
    ) {
        let Some(read) = self.reads.end(ask) else {
            return;
        };
        match read {
            Read::Title { .. } if self.opened.is_missing() => {
                self.opened.fail();
                self.not_found = not_found;
                let message = if not_found {
                    "This title isn't available anymore.".to_owned()
                } else {
                    message
                };
                steps.push(Step::State {
                    loading: None,
                    error: Some(message),
                });
            }
            Read::Title { .. } => self.stays(),
            Read::Episode { id } => {
                let own = self.own.as_mut().filter(|own| own.id == id);
                if let Some(own) = own {
                    own.title.fail();
                    // The details line no longer waits for its tracks.
                    self.show(Extent::Top);
                }
            }
            Read::Tracks { .. } => self.tracks_failed(),
            Read::Seasons { .. } => {
                self.seasons.fail();
                self.show(Extent::All);
            }
            Read::Episodes { season, .. } => {
                self.show_if(self.seasons.shows(season));
                self.seasons.episodes_failed(season);
            }
            Read::Similar { .. } => self.similar.fail(),
            Read::Collections { .. } => self.collections.fail(),
            Read::Art => {
                self.show_if(self.art.is_missing() && !self.seasons.is_loading());
                self.art.fail();
            }
            Read::State { .. } => self.state_failed(),
        }
        // A row it waits for may be one that never comes.
        self.show_if(self.title().is_some() && self.focus.is_waiting());
    }

    /// An episode or a season that can name its series waits for that; the series then takes its place.
    fn title_came(&mut self, title: &Arc<Title>) {
        if self.opened.is_missing() {
            self.opened = Part::Here(Arc::clone(title));
            self.show_if(title.series_entry().is_none());
        } else if title.is_series() {
            self.series = Part::Here(Arc::clone(title));
            self.enter_series();
        } else {
            self.stays();
        }
    }

    /// The hero shows the episode the page was opened with, else the one its season suggests.
    fn enter_series(&mut self) {
        self.show(Extent::All);
        let Some(leaf) = self.opened.get() else {
            return;
        };
        let Some(entry) = leaf.series_entry() else {
            return;
        };
        self.route_season = Some(entry.season);
        self.episode_in_hero = true;
        if let Some(id) = entry.episode_id {
            self.focus.rest(SectionKind::Episodes, id, middle_slot());
            self.own = Some(OwnTitle {
                id: id.to_owned(),
                title: Part::Here(Arc::clone(leaf)),
            });
        }
    }

    /// The series can't be read, or it is none: the episode or the season is the page, as in TvItemDetailScreen's
    /// tvSeriesDetailRedirect.
    fn stays(&mut self) {
        self.series.fail();
        self.show(Extent::All);
        let entry = self.opened.get().and_then(|leaf| leaf.series_entry());
        self.route_season = entry.map(|entry| entry.season);
    }
}

fn read_facts<T: DeserializeOwned>(facts: Value) -> Result<T, String> {
    // serde_json's message quotes what it got.
    serde_json::from_value(facts)
        .map_err(|_| "an answer's facts are of another shape than its read's".to_owned())
}
