//! Leaving the page and coming back to it (behavior-spec.md RT-1 to RT-5 and PM-Series-5). The page is as it was left; what
//! was missing is read, and after playback the next episode takes the place of a finished one.

use std::sync::Arc;

use serde::Deserialize;

use super::TitlePage;
use super::draw::middle_slot;
use super::events::{Extent, Step};
use super::seasons::Seasons;
use super::writes::Outdated;
use crate::catalog::episodes::{Episode, Season, playing};
use crate::catalog::title_json::SectionKind;
use crate::playback_up_next::{SeasonChoiceInfo, first_in_season, next_in_season, next_season};

/// What the player left when it closed (`SeriesPlaybackReturn` in C#).
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Played {
    /// The episode that played, or the next one when that was finished.
    pub episode_id: String,
    pub season: Option<i64>,
    /// The number of the finished episode, when the player didn't know yet which one is next.
    pub finished: Option<i64>,
    /// The episode the page started the player with.
    pub started: Option<String>,
}

/// A return from the player that the page still has to follow.
#[derive(Debug)]
pub struct PlayerReturn {
    played: Played,
    has_viewer_moved: bool,
}

/// The episode a return from the player leads to.
#[derive(Debug, PartialEq)]
enum Landing {
    /// The seasons are still being read.
    Waits,
    /// The episodes of the season in this place have to be read first.
    Needs(usize),
    /// A season's place, and the id of a row in it.
    On(usize, String),
    Nowhere,
}

impl TitlePage {
    pub(super) fn left(&mut self) {
        self.is_away = true;
    }

    pub(super) fn came_back(
        &mut self,
        has_changed: bool,
        played: Option<Played>,
        steps: &mut Vec<Step>,
    ) {
        self.is_away = false;
        self.are_files_old |= has_changed;
        if self.title().is_none() {
            // Its reads go on, or start again after a failure; also when what they bring may be from before a change.
            self.opened.retry();
            if has_changed {
                self.reads.drop_watched();
            }
            steps.push(Step::State {
                loading: Some(self.loading),
                error: None,
            });
            return;
        }
        if has_changed {
            self.is_outdated(Outdated::ByReturn);
        }
        // Cards that were drawn without the settings stay until those are known.
        self.is_art_due = self.art.has_failed();
        self.are_collections_due = true;
        self.similar.retry();
        self.seasons.retry();
        if let Some(own) = &mut self.own {
            own.title.retry();
        }
        self.focus.came_back();
        // Without a new record an earlier one is still followed.
        if let Some(played) = played {
            let is_as_left =
                played.finished.is_none() && played.started.as_ref() == Some(&played.episode_id);
            self.player_return = (!is_as_left).then_some(PlayerReturn {
                played,
                has_viewer_moved: false,
            });
        }
        self.show(Extent::All);
    }

    /// The viewer pressed a direction.
    pub(super) fn key_pressed(&mut self) {
        self.focus.pressed();
        if let Some(player_return) = &mut self.player_return {
            player_return.has_viewer_moved = true;
        }
    }

    /// Focus is on an episode: a viewer who went there by themselves has chosen it.
    pub(super) fn episode_chosen(&mut self) {
        self.player_return
            .take_if(|player_return| player_return.has_viewer_moved);
    }

    /// The season the return from the player has to know first.
    pub(super) fn season_to_land_on(&self) -> Option<&Season> {
        let player_return = self.player_return.as_ref()?;
        match self.seasons.landing(&player_return.played) {
            Landing::Needs(season) => Some(&self.seasons.rows()[season].season),
            _ => None,
        }
    }

    /// Follows the return from the player as soon as its episode is here: that is the remembered one then, and the hero's.
    /// The page stays as it was left when it is the one the player was started with, and when the viewer has moved on in
    /// the episodes meanwhile. While the viewer is away it waits: they may come back from the player with a newer record.
    pub(super) fn land(&mut self) {
        let player_return = self.player_return.as_ref().filter(|_| !self.is_away);
        let Some(player_return) = player_return else {
            return;
        };
        let landing = self.seasons.landing(&player_return.played);
        if matches!(landing, Landing::Waits | Landing::Needs(_)) {
            return;
        }
        let started = player_return.played.started.as_deref();
        let started = started.and_then(|id| self.seasons.playing(id));
        let has_moved = player_return.has_viewer_moved && self.focus.is_in(SectionKind::Episodes);
        if let Landing::On(season, id) = landing
            && !has_moved
            && started.is_none_or(|(_, row)| row.content_id != id)
        {
            self.focus.follow(SectionKind::Episodes, &id, middle_slot());
            self.seasons.enter(season);
            self.episode_in_hero = true;
            self.show(Extent::All);
        }
        self.player_return = None;
    }
}

impl Seasons {
    /// The episode the player recorded, or the one after it when it was finished. With none after it, or when that can't
    /// be read, the finished one stays.
    fn landing(&self, played: &Played) -> Landing {
        if self.are_missing() {
            return Landing::Waits;
        }
        let finished = played.finished.zip(played.season);
        let next =
            finished.and_then(|(number, season)| self.after(&played.episode_id, number, season));
        next.unwrap_or_else(|| self.recorded(played))
    }

    /// The episode after the finished `id`: the next one of its season, else the first one of the next season that has any.
    fn after(&self, id: &str, number: i64, mut season: i64) -> Option<Landing> {
        let numbers = |episodes: &[Arc<Episode>]| -> Vec<i64> {
            let episodes = episodes.iter();
            episodes.map(|episode| episode.episode_number).collect()
        };
        // Specials have no order of their own.
        if season > 0 {
            let at = self.numbered(season)?;
            if self.rows()[at].episodes.is_missing() {
                return Some(Landing::Needs(at));
            }
            let episodes = self.rows()[at].episodes.get()?;
            let last = playing(episodes, id).map_or(number, |row| episodes[row].last_number());
            if let Some(next) = next_in_season(&numbers(episodes), last) {
                return Some(Landing::On(at, episodes[next].content_id.clone()));
            }
        }
        let seasons = self.rows().iter().map(|row| SeasonChoiceInfo {
            number: row.season.number,
            episode_count: row.season.episode_count,
            is_specials: row.season.is_specials.into(),
            _pad: [0; 7],
        });
        let seasons: Vec<SeasonChoiceInfo> = seasons.collect();
        loop {
            season = next_season(&seasons, season)?;
            let at = self.numbered(season)?;
            if self.rows()[at].episodes.is_missing() {
                return Some(Landing::Needs(at));
            }
            let episodes = self.rows()[at].episodes.get()?;
            if let Some(first) = first_in_season(&numbers(episodes)) {
                return Some(Landing::On(at, episodes[first].content_id.clone()));
            }
        }
    }

    fn recorded(&self, played: &Played) -> Landing {
        let id = &played.episode_id;
        let Some(at) = played.season.and_then(|number| self.numbered(number)) else {
            let row = self.playing(id);
            return row.map_or(Landing::Nowhere, |(at, row)| {
                Landing::On(at, row.content_id.clone())
            });
        };
        if self.rows()[at].episodes.is_missing() {
            return Landing::Needs(at);
        }
        let episodes = self.rows()[at].episodes.get();
        let episodes = episodes.map_or(&[][..], Vec::as_slice);
        playing(episodes, id).map_or(Landing::Nowhere, |row| {
            Landing::On(at, episodes[row].content_id.clone())
        })
    }
}
