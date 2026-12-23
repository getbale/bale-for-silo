//! A series' seasons on its page: the one that is shown, the loaded ones around it, and what stands in for one that is still
//! to come (behavior-spec.md PM-Series-2 to 4, 6 and 9). A season's place is its place in the server's list, which stays.

use std::sync::Arc;

use super::events::Side;
use super::part::Part;
use crate::catalog::episodes::{Episode, Season, opening_season};
use crate::rail::seasons::{loaded, wanted};

#[derive(Debug)]
pub struct SeasonRow {
    pub season: Season,
    pub episodes: Part<Vec<Arc<Episode>>>,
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

#[derive(Clone, Copy, Debug)]
pub struct Pick {
    pub season: usize,
    pub start: Start,
}

/// What the rail draws under the tabs.
#[derive(Default)]
pub struct Rail<'a> {
    /// The loaded episodes back to back, each with its season's place.
    pub cards: Vec<(usize, &'a Episode)>,
    /// Stand-ins before and after the cards, for a season that is still to come.
    pub placeholders: (usize, usize),
    /// The shown season has no episodes, or they can't be read.
    pub is_empty: bool,
}

#[derive(Debug, Default)]
pub struct Seasons {
    list: Part<Vec<SeasonRow>>,
    /// The season the page has come to rest on.
    settled: Option<usize>,
    /// The seasons picked since then, whose episodes aren't here yet. The last one is shown; if its read fails, the one
    /// before it is.
    picks: Vec<Pick>,
}

impl Seasons {
    pub fn came(&mut self, seasons: Vec<Season>) {
        let rows = seasons.into_iter().map(|season| SeasonRow {
            season,
            episodes: Part::Missing,
        });
        self.list = Part::Here(rows.collect());
    }

    pub fn fail(&mut self) {
        self.list.fail();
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
        let picked = self.picks.last().map(|pick| pick.season);
        picked.or(self.settled)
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
        self.picks
            .extend(season.map(|season| Pick { season, start }));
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
        let start = Start::First;
        match self.picks.last_mut() {
            Some(last) if last.season == season => last.start = start,
            _ => self.picks.push(Pick { season, start }),
        }
        true
    }

    /// The page comes to rest on this season. True when that ends the wait for a picked one.
    pub fn enter(&mut self, season: usize) -> bool {
        let waited = !self.picks.is_empty();
        self.settled = Some(season);
        self.picks.clear();
        waited
    }

    /// Goes back from a picked season that can't be read to the one shown before it, and gives the pick the page comes to
    /// rest on, once.
    pub fn settle(&mut self) -> Option<Pick> {
        while let Some(&pick) = self.picks.last() {
            match self.rows()[pick.season].episodes {
                Part::Missing => break,
                Part::Here(_) => {
                    self.enter(pick.season);
                    return Some(pick);
                }
                // The season a page opens with has none before it.
                Part::Failed if self.settled.is_none() && self.picks.len() == 1 => break,
                Part::Failed => drop(self.picks.pop()),
            }
        }
        None
    }

    /// The season to read next: the shown one, else the nearest missing one beside the loaded ones, left first. Those are
    /// read one at a time.
    pub fn next_read(&self, is_read: impl Fn(&Season) -> bool) -> Option<&Season> {
        let rows = self.rows();
        let shown = &rows[self.shown()?];
        match &shown.episodes {
            Part::Missing => return Some(&shown.season),
            Part::Failed => return None,
            Part::Here(_) => {}
        }
        if rows.iter().any(|row| is_read(&row.season)) {
            return None;
        }
        let beside = self.beside().into_iter().flatten().map(|at| &rows[at]);
        let mut missing = beside.filter(|row| row.episodes.is_missing());
        missing.next().map(|row| &row.season)
    }

    pub fn episodes_came(&mut self, number: i64, episodes: &[Arc<Episode>]) {
        for row in self.rows_mut().iter_mut() {
            if row.season.number == number && row.episodes.is_missing() {
                row.episodes = Part::Here(episodes.to_vec());
            }
        }
    }

    pub fn episodes_failed(&mut self, number: i64) {
        let rows = self.rows_mut().iter_mut();
        for row in rows.filter(|row| row.season.number == number) {
            row.episodes.fail();
        }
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
        let failed = row.filter(|row| matches!(row.episodes, Part::Failed));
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
                let run = loaded(&self.counts(), shown).flat_map(|at| {
                    let episodes = rows[at].episodes.get().into_iter().flatten();
                    episodes.map(move |episode| (at, &**episode))
                });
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

    /// The row that plays `id`: its own, else the one whose file holds it.
    pub fn playing(&self, id: &str) -> Option<(usize, &Episode)> {
        let own = |(_, episode): &(usize, &Episode)| !id.is_empty() && episode.content_id == id;
        let mut playing = self.episodes().filter(|(_, episode)| episode.plays(id));
        self.episodes().find(own).or_else(|| playing.next())
    }

    /// Forgets the episodes of the seasons far from the shown one, but for those the page may still go back to and the one
    /// of `kept`, the episode Play plays.
    pub fn forget_distant(&mut self, kept: Option<usize>) {
        let Some(shown) = self.shown() else {
            return;
        };
        let near = wanted(self.rows().len(), shown);
        let picked: Vec<usize> = self.picks.iter().map(|pick| pick.season).collect();
        let settled = self.settled;
        for (at, row) in self.rows_mut().iter_mut().enumerate() {
            let is_needed = Some(at) == settled || Some(at) == kept || picked.contains(&at);
            if !near.contains(&at) && !is_needed {
                row.episodes = Part::Missing;
            }
        }
    }
}
