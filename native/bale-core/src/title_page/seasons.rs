//! A series' seasons on its page: the one that is shown, the loaded ones around it, and what stands in for one that is still
//! to come (behavior-spec.md PM-Series-2 to 4, 6 and 9). A season's place is its place in the server's list, which stays.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use super::events::Side;
use super::part::Part;
use crate::catalog::episode_gaps::{EpisodeGap, GapView, RailCard};
use crate::catalog::episodes::{Episode, Season, opening_season};
use crate::catalog::wire::Date;
use crate::catalog::{SeasonEpisodes, TitleState};
use crate::rail::seasons::{loaded, wanted};

#[derive(Debug)]
pub struct SeasonRow {
    pub season: Season,
    pub episodes: Part<Vec<Arc<Episode>>>,
    /// Those without a file, which came with them. Only the rail knows them.
    gaps: Vec<Arc<EpisodeGap>>,
    /// Each episode the card menu changed, before its last change.
    before: HashMap<String, Arc<Episode>>,
}

impl SeasonRow {
    fn put(&mut self, episodes: &[Arc<Episode>]) {
        self.episodes = Part::Here(episodes.to_vec());
        self.before.clear();
    }

    fn has_any(&self) -> bool {
        self.episodes.get().is_some_and(|list| !list.is_empty())
    }

    fn find(&mut self, id: &str) -> Option<&mut Arc<Episode>> {
        let mut episodes = self.episodes.get_mut()?.iter_mut();
        episodes.find(|episode| episode.content_id == id)
    }
}

/// The episode a season starts with once it is shown.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Start {
    /// The remembered one if the season has it, else the one it suggests.
    Remembered,
    Suggested,
    /// Its first: the viewer picked the season.
    First,
}

/// A season the page has gone to.
#[derive(Clone, Copy, Debug)]
struct Visit {
    season: usize,
    /// The episode it starts with, until that is Play's.
    start: Option<Start>,
    is_picked: bool,
}

/// What the rail draws under the tabs.
#[derive(Default)]
pub struct Rail<'a> {
    /// The loaded seasons back to back, each card with its season's place.
    pub cards: Vec<(usize, RailCard<'a>)>,
    /// Stand-ins before and after the cards, for a season that is still to come.
    pub placeholders: (usize, usize),
    /// The shown season has no episodes, or they can't be read.
    pub is_empty: bool,
}

#[derive(Debug, Default)]
pub struct Seasons {
    list: Part<Vec<SeasonRow>>,
    /// The shown season last. Before it are those the page goes back to when that one can't be read, down to the last one
    /// that has episodes: Play plays from there.
    trail: Vec<Visit>,
    gap_view: GapView,
}

impl Seasons {
    pub fn came(&mut self, seasons: Vec<Season>) {
        let rows = seasons.into_iter().map(|season| SeasonRow {
            season,
            episodes: Part::Missing,
            gaps: Vec::new(),
            before: HashMap::new(),
        });
        self.list = Part::Here(rows.collect());
    }

    pub fn fail(&mut self) {
        self.list.fail();
    }

    /// What failed is wanted again.
    pub fn retry(&mut self) {
        self.list.retry();
        for row in self.rows_mut() {
            row.episodes.retry();
        }
    }

    /// False until the list has been read, or that has failed.
    pub fn are_missing(&self) -> bool {
        self.list.is_missing()
    }

    pub fn rows(&self) -> &[SeasonRow] {
        self.list.get().map_or(&[], Vec::as_slice)
    }

    fn rows_mut(&mut self) -> &mut [SeasonRow] {
        match &mut self.list {
            Part::Here(rows) => rows,
            Part::Missing | Part::Failed => &mut [],
        }
    }

    pub fn shown(&self) -> Option<usize> {
        self.trail.last().map(|visit| visit.season)
    }

    /// The place of the season with this number.
    pub fn numbered(&self, number: i64) -> Option<usize> {
        self.rows()
            .iter()
            .position(|row| row.season.number == number)
    }

    /// Shows the season a page opens with: its route's, else the one of the title's play target.
    pub fn open(&mut self, route: Option<i64>, play_season: Option<i64>, start: Start) {
        let seasons = self.rows().iter().map(|row| &row.season);
        let season = route.and_then(|number| self.numbered(number));
        let season = season.or_else(|| opening_season(seasons, play_season));
        for visit in &mut self.trail {
            visit.is_picked = false;
        }
        self.trail.extend(season.map(|season| Visit {
            season,
            start: Some(start),
            is_picked: false,
        }));
    }

    /// The viewer picked a season by its tab. One whose read failed is read again; with `chosen`, by a press, also when it
    /// is on screen, and so is one without episodes. False when nothing changes.
    pub fn pick(&mut self, season: usize, chosen: bool) -> bool {
        let is_shown = self.shown() == Some(season);
        let row = &mut self.rows_mut()[season];
        let reads_again = match &row.episodes {
            Part::Missing => false,
            Part::Here(episodes) => chosen && episodes.is_empty(),
            Part::Failed => chosen || !is_shown,
        };
        if reads_again {
            row.episodes = Part::Missing;
        } else if is_shown {
            return false;
        }
        self.trail.pop_if(|last| last.season == season);
        self.trail.push(Visit {
            season,
            start: Some(Start::First),
            is_picked: true,
        });
        true
    }

    /// Play plays an episode of this season now, whatever was picked before. True when its episodes weren't on screen.
    pub fn enter(&mut self, season: usize) -> bool {
        let had_cards = self.shown().is_some_and(|at| self.rows()[at].has_any());
        self.trail = vec![Visit {
            season,
            start: None,
            is_picked: false,
        }];
        !had_cards
    }

    /// Goes back from a season that can't be read. Gives the season Play plays from now on and the episode it starts with,
    /// once: the last one that has any, unless one after it is still being read.
    pub fn settle(&mut self) -> Option<(usize, Start)> {
        let rows = self.list.get()?;
        let row = |visit: &Visit| &rows[visit.season];
        // The season a page opens with has none before it.
        while self.trail.len() > 1 {
            let shown = self.trail.pop_if(|last| row(last).episodes.has_failed());
            if shown.is_none() {
                break;
            }
        }
        let mut last = self.trail.iter();
        let last =
            last.rposition(|visit| row(visit).episodes.is_missing() || row(visit).has_any())?;
        if row(&self.trail[last]).episodes.is_missing() {
            return None;
        }
        self.trail.drain(..last);
        let Visit { season, start, .. } = &mut self.trail[0];
        Some((*season, start.take()?))
    }

    /// The viewer picked the shown season, and its episodes are here.
    pub fn has_come_to_a_pick(&self) -> bool {
        let shown = self.trail.last().filter(|visit| visit.is_picked);
        shown.is_some_and(|visit| self.rows()[visit.season].episodes.get().is_some())
    }

    /// The season to read next: the shown one, else the one Play waits for, else the nearest missing one beside the loaded
    /// ones, left first. Those are read one at a time.
    pub fn next_read(&self, is_read: impl Fn(&Season) -> bool) -> Option<&Season> {
        let rows = self.rows();
        let shown = &rows[self.shown()?];
        let visited = self.trail.iter().rev().map(|visit| &rows[visit.season]);
        let mut played = visited.take_while(|row| !row.has_any());
        if let Some(row) = played.find(|row| row.episodes.is_missing()) {
            return Some(&row.season);
        }
        if shown.episodes.has_failed() {
            return None;
        }
        if rows.iter().any(|row| is_read(&row.season)) {
            return None;
        }
        let beside = self.beside().into_iter().flatten().map(|at| &rows[at]);
        let mut missing = beside.filter(|row| row.episodes.is_missing());
        missing.next().map(|row| &row.season)
    }

    pub fn episodes_came(&mut self, number: i64, came: &SeasonEpisodes) {
        let rows = self.rows_mut().iter_mut();
        for row in rows.filter(|row| row.season.number == number) {
            row.put(&came.episodes);
            row.gaps.clone_from(&came.gaps);
        }
    }

    pub fn episodes_failed(&mut self, number: i64) {
        let rows = self.rows_mut().iter_mut();
        for row in rows.filter(|row| row.season.number == number) {
            row.episodes.fail();
        }
    }

    /// The numbers of the seasons whose episodes are here.
    pub fn loaded_numbers(&self) -> Vec<i64> {
        let loaded = self.rows().iter();
        let loaded = loaded.filter(|row| row.episodes.get().is_some());
        let numbers: BTreeSet<i64> = loaded.map(|row| row.season.number).collect();
        numbers.into_iter().collect()
    }

    /// Takes the server's new counts and episodes. Every season keeps its place, and one that was dropped since stays so.
    pub fn take_watched(&mut self, state: &TitleState) {
        for row in self.rows_mut() {
            let number = row.season.number;
            let mut seasons = state.seasons.iter();
            if let Some(season) = seasons.find(|season| season.number == number) {
                row.season = season.clone();
            }
            let mut episodes = state
                .episodes
                .iter()
                .filter(|(season, _)| *season == number);
            if let Some((_, episodes)) = episodes.next()
                && row.episodes.get().is_some()
            {
                row.put(episodes);
            }
        }
    }

    /// The card menu marked an episode watched or unwatched. False when it isn't here.
    pub fn mark(&mut self, id: &str, played: bool) -> bool {
        for row in self.rows_mut() {
            if let Some(episode) = row.find(id) {
                let marked = Arc::new(episode.with_played(played));
                let before = std::mem::replace(episode, marked);
                row.before.insert(id.to_owned(), before);
                return true;
            }
        }
        false
    }

    /// The server refused that.
    pub fn restore(&mut self, id: &str) -> bool {
        for row in self.rows_mut() {
            if let Some(before) = row.before.remove(id)
                && let Some(episode) = row.find(id)
            {
                *episode = before;
                return true;
            }
        }
        false
    }

    /// The viewer pressed on at an end of the cards: a season there that couldn't be read is wanted again. False when there
    /// is none.
    pub fn press_on(&mut self, side: Side) -> bool {
        let is_loaded = |row: &SeasonRow| row.episodes.get().is_some();
        if !self.shown().is_some_and(|at| is_loaded(&self.rows()[at])) {
            return false;
        }
        let [left, right] = self.beside();
        let season = match side {
            Side::Left => left,
            Side::Right => right,
        };
        let row = season.map(|at| &mut self.rows_mut()[at]);
        let failed = row.filter(|row| row.episodes.has_failed());
        failed.map(|row| row.episodes.retry()).is_some()
    }

    /// The seasons before and after the loaded ones, as far as they belong to the ones kept around the shown season (TM-11).
    fn beside(&self) -> [Option<usize>; 2] {
        let (counts, shown) = (self.counts(), self.shown().unwrap_or(0));
        let (window, run) = (wanted(counts.len(), shown), loaded(&counts, shown));
        [
            (run.start > window.start).then(|| run.start - 1),
            (run.end < window.end).then_some(run.end),
        ]
    }

    /// The number of episodes of each season, -1 for one whose episodes aren't here.
    fn counts(&self) -> Vec<i32> {
        let count = |row: &SeasonRow| match row.episodes.get() {
            Some(episodes) => i32::try_from(episodes.len()).unwrap_or(i32::MAX),
            None => -1,
        };
        self.rows().iter().map(count).collect()
    }

    /// `slots`: the cards a rail shows at once. `with_cards`: whether it is known what they may show.
    pub fn rail(&self, slots: usize, with_cards: bool) -> Rail<'_> {
        let rows = self.rows();
        let Some(shown) = self.shown() else {
            return Rail::default();
        };
        let stand_ins = |season: usize, most: usize| {
            let count = rows[season].season.episode_count;
            count.clamp(1, most as i64) as usize
        };
        match &rows[shown].episodes {
            Part::Failed => Rail {
                is_empty: true,
                ..Rail::default()
            },
            Part::Here(episodes) if episodes.is_empty() => Rail {
                is_empty: true,
                ..Rail::default()
            },
            Part::Here(_) if with_cards => {
                let run = loaded(&self.counts(), shown)
                    .flat_map(|at| self.cards_of(at).into_iter().map(move |card| (at, card)));
                let to_come = |beside: Option<usize>| {
                    let season = beside.filter(|&at| rows[at].episodes.is_missing());
                    season.map_or(0, |at| stand_ins(at, slots - 1))
                };
                let [left, right] = self.beside();
                Rail {
                    cards: run.collect(),
                    placeholders: (to_come(left), to_come(right)),
                    is_empty: false,
                }
            }
            Part::Here(_) | Part::Missing => Rail {
                placeholders: (0, stand_ins(shown, slots)),
                ..Rail::default()
            },
        }
    }

    /// What the rail shows of a season. One without episodes of its own shows none at all (PM-Series-9).
    fn cards_of(&self, at: usize) -> Vec<RailCard<'_>> {
        let row = &self.rows()[at];
        match row.episodes.get() {
            Some(episodes) if !episodes.is_empty() => self.gap_view.cards(episodes, &row.gaps),
            _ => Vec::new(),
        }
    }

    /// The episodes that aren't here, of the loaded seasons.
    pub fn gaps(&self) -> impl Iterator<Item = &EpisodeGap> {
        let gaps = self.rows().iter().flat_map(|row| &row.gaps);
        gaps.map(|gap| &**gap)
    }

    /// The viewer's date, before a drawing.
    pub fn look_on(&mut self, today: Date) {
        self.gap_view.today = Some(today);
    }

    pub fn today(&self) -> Option<Date> {
        self.gap_view.today
    }

    /// A card for episodes that aren't here, with its season's place.
    pub fn gap_card(&self, id: &str) -> Option<(usize, RailCard<'_>)> {
        let cards = (0..self.rows().len())
            .flat_map(|at| self.cards_of(at).into_iter().map(move |card| (at, card)));
        let mut cards = cards.filter(|(_, card)| !matches!(card, RailCard::Episode(_)));
        cards.find(|(_, card)| card.id() == id)
    }

    /// Gives each episode of a run its own card. The id of the first one; None when there is no such run any more.
    pub fn unfold(&mut self, run: &str) -> Option<String> {
        let Some((_, RailCard::Run(gaps))) = self.gap_card(run) else {
            return None;
        };
        let ids: Vec<String> = gaps.iter().map(|gap| gap.content_id.clone()).collect();
        self.gap_view.show_loose(ids.iter().map(String::as_str));
        ids.into_iter().next()
    }

    /// How many cards for episodes that aren't here a season starts with.
    pub fn gaps_before_first(&self, at: usize) -> usize {
        let cards = self.cards_of(at);
        let first = cards
            .iter()
            .position(|card| matches!(card, RailCard::Episode(_)));
        first.unwrap_or(0)
    }

    /// Whether the rail shows this season's episodes, or stand-ins for them.
    pub fn shows(&self, number: i64) -> bool {
        let is_it = |at: usize| self.rows()[at].season.number == number;
        let Some(shown) = self.shown() else {
            return false;
        };
        let is_loaded = self.rows()[shown].episodes.get().is_some();
        is_it(shown) || is_loaded && self.beside().into_iter().flatten().any(is_it)
    }

    /// Whether episodes the rail will show are still being read.
    pub fn is_loading(&self) -> bool {
        let shown = self.shown().map(|at| &self.rows()[at]);
        self.are_missing() || shown.is_some_and(|row| row.episodes.is_missing())
    }

    /// The loaded episodes, each with its season's place.
    pub fn episodes(&self) -> impl Iterator<Item = (usize, &Episode)> {
        let rows = self.rows().iter().enumerate();
        rows.flat_map(|(at, row)| {
            let episodes = row.episodes.get().into_iter().flatten();
            episodes.map(move |episode| (at, &**episode))
        })
    }

    /// Whether it is one of the loaded episodes, or was one when the card menu changed it.
    pub fn knows(&self, id: &str) -> bool {
        let mut rows = self.rows().iter();
        self.playing(id).is_some() || rows.any(|row| row.before.contains_key(id))
    }

    /// The row that plays `id`: its own, else the one whose file holds it.
    pub fn playing(&self, id: &str) -> Option<(usize, &Episode)> {
        let own = |(_, episode): &(usize, &Episode)| !id.is_empty() && episode.content_id == id;
        let mut playing = self.episodes().filter(|(_, episode)| episode.plays(id));
        self.episodes().find(own).or_else(|| playing.next())
    }

    /// The season's place and the column in it of the row that plays `id`.
    pub fn place_of(&self, id: &str) -> Option<(usize, usize)> {
        let (season, row) = self.playing(id)?;
        let mut episodes = self.rows()[season].episodes.get()?.iter();
        let column = episodes.position(|episode| episode.content_id == row.content_id)?;
        Some((season, column))
    }

    /// Forgets the episodes of the seasons far from the shown one, but for those the page may still go back to: Play plays
    /// from one of them.
    pub fn forget_distant(&mut self) {
        let Some(shown) = self.shown() else {
            return;
        };
        let near = wanted(self.rows().len(), shown);
        let visited: Vec<usize> = self.trail.iter().map(|visit| visit.season).collect();
        for (at, row) in self.rows_mut().iter_mut().enumerate() {
            if !near.contains(&at) && !visited.contains(&at) {
                row.episodes = Part::Missing;
            }
        }
    }
}
