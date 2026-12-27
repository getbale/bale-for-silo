//! A random series on its server. Its answers aren't read from JSON, which would take most of the test's time.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, LazyLock};

use serde_json::{Value, json};

use super::super::driven::rated;
use super::super::json::{Page, cards_of};
use super::Random;
use crate::catalog::address::Resolver;
use crate::catalog::card::Card;
use crate::catalog::episode_gaps::{EpisodeGap, episode_gaps};
use crate::catalog::episodes::{Episode, Season, SpannedEpisode, episodes, seasons};
use crate::catalog::rows::Row;
use crate::catalog::title::Title;
use crate::catalog::{SeasonEpisodes, TitleState, wire};

/// One of a season's rows.
#[derive(Clone)]
struct Listed {
    number: i64,
    /// The last episode in its file.
    last: i64,
    played: bool,
}

#[derive(Clone)]
pub struct Show {
    /// By the season's number, 0 for the Specials.
    seasons: BTreeMap<i64, Vec<Listed>>,
    /// The episodes that aren't here.
    gaps: BTreeMap<i64, Vec<Arc<EpisodeGap>>>,
    watched_seasons: BTreeSet<i64>,
    play_season: i64,
    in_watchlist: bool,
    is_favorite: bool,
    played: bool,
    /// The reads that fail, by what they read: "episodes 2", "title 1.2".
    failing: BTreeSet<String>,
}

/// What a write or a viewer elsewhere changes.
#[derive(Clone, Debug)]
pub enum Change {
    Watchlist(bool),
    Favorite(bool),
    Watched(bool),
    SeasonWatched(i64, bool),
    EpisodeWatched(String, bool),
    /// The library lost this episode.
    Gone(String),
    PlaySeason(i64),
}

static SERIES: LazyLock<Title> = LazyLock::new(|| {
    let cast = [json!({ "person_id": "p", "name": "Someone" })];
    title(
        &json!({ "content_id": "s", "type": "series", "title": "Show", "overview": "About the show",
        "ratings": rated("series"), "cast": cast }),
    )
});

/// The server names the same tracks whatever the viewer picks: which ones a page knows of is a matter of when it read them.
static EPISODE: LazyLock<Title> = LazyLock::new(|| {
    let file = |id: &str, edition: &str, height: &str| {
        json!({ "file_id": id, "edition_key": edition, "resolution": height, "effective_audio_track_index": 1,
            "audio_tracks": [{ "language": "eng", "codec": "eac3", "layout": "5.1" },
                { "language": "jpn", "codec": "aac", "channels": 2 }],
            "subtitle_tracks": [{ "language": "eng", "codec": "subrip" }, { "language": "jpn", "codec": "ass" }] })
    };
    let files = [
        file("a", "", "2160p"),
        file("b", "", "1080p"),
        file("c", "extended", "1080p"),
    ];
    title(
        &json!({ "type": "episode", "title": "Episode", "series_id": "s", "series_title": "Show",
        "ratings": rated("episode"), "versions": files }),
    )
});

static EPISODE_ROW: LazyLock<Episode> = LazyLock::new(|| {
    let row = json!({ "items": [{ "episode_number": 1, "still_url": "/still" }] }).to_string();
    let rows = wire::read(row.as_bytes()).unwrap();
    episodes(rows, 1, &Resolver::new("https://s")).remove(0)
});

static SEASON: LazyLock<Season> = LazyLock::new(|| {
    let season = json!({ "items": [{ "season_number": 1 }] }).to_string();
    seasons(wire::read(season.as_bytes()).unwrap()).remove(0)
});

fn title(item: &Value) -> Title {
    Title::read(item.to_string().as_bytes(), "https://s").unwrap()
}

pub fn id_of(season: i64, episode: i64) -> String {
    format!("{season}.{episode}")
}

/// The season and the number of an episode.
pub fn place_of(id: &str) -> (i64, i64) {
    let (season, episode) = id.split_once('.').unwrap();
    (season.parse().unwrap(), episode.parse().unwrap())
}

impl Show {
    /// `changes`: writes and other viewers change it. Then a read fails only when that says nothing about them: a page whose
    /// re-read fails shows what it read before the change beside what it read after it.
    pub fn new(random: &mut Random, changes: bool) -> Self {
        let first = i64::from(!random.one_in(3));
        let last = first + random.below(8) as i64;
        let mut seasons = BTreeMap::new();
        for season in first..=last {
            let most = [0, 3, 3, 12, 30][random.below(5)];
            let count = random.below(most + 1) as i64;
            seasons.insert(season, Self::season(random, count));
        }
        let gaps = seasons.iter_mut();
        let gaps = gaps.map(|(&season, rows)| (season, Self::take_gaps(random, season, rows)));
        let gaps = gaps.collect();
        let mut show = Self {
            watched_seasons: BTreeSet::new(),
            play_season: first + random.below(seasons.len()) as i64,
            in_watchlist: false,
            is_favorite: false,
            played: false,
            failing: BTreeSet::new(),
            seasons,
            gaps,
        };
        let numbers: Vec<i64> = show.seasons.keys().copied().collect();
        let mut may_fail: Vec<String> = numbers.iter().map(|n| format!("episodes {n}")).collect();
        may_fail.extend(["similar", "collections", "art"].map(str::to_owned));
        if !changes {
            may_fail.extend(["title s", "seasons", "state"].map(str::to_owned));
            may_fail.extend(show.ids().iter().map(|id| format!("title {id}")));
        }
        let failing = may_fail.into_iter().filter(|_| random.one_in(8));
        show.failing = failing.collect();
        show
    }

    fn season(random: &mut Random, count: i64) -> Vec<Listed> {
        let mut rows = Vec::new();
        let mut number = 1;
        while number <= count {
            let more = if random.one_in(10) { 1 } else { 0 };
            let last = (number + more).min(count);
            rows.push(Listed {
                number,
                last,
                played: random.one_in(3),
            });
            number = last + 1;
        }
        rows
    }

    /// Takes some of a season's rows away, which are missing then, and lets up to two more episodes come later.
    fn take_gaps(random: &mut Random, season: i64, rows: &mut Vec<Listed>) -> Vec<Arc<EpisodeGap>> {
        let mut gaps = Vec::new();
        let mut gap = |number: i64, air_date: &str| {
            gaps.push(
                json!({ "content_id": id_of(season, number), "episode_number": number,
                "air_date": air_date, "title": "Gap" }),
            );
        };
        let next = rows.last().map_or(1, |row| row.last + 1);
        if random.one_in(3) {
            rows.retain(|row| {
                let is_here = random.one_in(3);
                if !is_here {
                    (row.number..=row.last).for_each(|number| gap(number, "2024-10-04"));
                }
                is_here
            });
        }
        for number in next..next + random.below(3) as i64 {
            gap(number, "2027-01-01");
        }
        let answer = json!({ "items": gaps }).to_string();
        let gaps = wire::read(answer.as_bytes()).unwrap();
        let gaps = episode_gaps(gaps, &Resolver::new("https://s")).into_iter();
        gaps.map(Arc::new).collect()
    }

    /// Every episode, also those without a row of their own.
    pub fn ids(&self) -> Vec<String> {
        let rows = self.seasons.iter();
        let rows = rows.flat_map(|(season, rows)| rows.iter().map(move |row| (season, row)));
        let ids = rows.flat_map(|(season, row)| {
            let numbers = row.number..=row.last;
            numbers.map(|number| id_of(*season, number))
        });
        ids.collect()
    }

    pub fn numbers(&self) -> Vec<i64> {
        self.seasons.keys().copied().collect()
    }

    /// The season can't be read, or it is empty.
    pub fn has_none(&self, season: i64) -> bool {
        self.failing.contains(&format!("episodes {season}")) || self.seasons[&season].is_empty()
    }

    pub fn change(&mut self, change: &Change) {
        match change {
            Change::Watchlist(on) => self.in_watchlist = *on,
            Change::Favorite(on) => self.is_favorite = *on,
            Change::Watched(on) => {
                self.played = *on;
                for season in self.numbers() {
                    self.change(&Change::SeasonWatched(season, *on));
                }
            }
            Change::SeasonWatched(season, on) => {
                for row in self.seasons.get_mut(season).unwrap() {
                    row.played = *on;
                }
                if *on {
                    self.watched_seasons.insert(*season);
                } else {
                    self.watched_seasons.remove(season);
                }
            }
            Change::EpisodeWatched(id, on) => {
                let (season, number) = place_of(id);
                let mut rows = self.seasons.get_mut(&season).unwrap().iter_mut();
                if let Some(row) = rows.find(|row| row.number == number) {
                    row.played = *on;
                }
            }
            Change::Gone(id) => {
                let (season, number) = place_of(id);
                let rows = self.seasons.get_mut(&season).unwrap();
                rows.retain(|row| row.number != number);
            }
            Change::PlaySeason(season) => self.play_season = *season,
        }
    }

    /// The facts and the page of the answer to this read; None when it fails.
    pub fn answer(&self, read: &Value) -> Option<(Value, Option<Page>)> {
        let what = read["what"].as_str().unwrap();
        let id = read["id"].as_str().unwrap_or_default();
        let name = match what {
            // The page may have opened with this episode.
            "title" | "episode" | "tracks" => format!("title {id}"),
            "episodes" => format!("{what} {}", read["season"]),
            _ => what.to_owned(),
        };
        if self.failing.contains(&name) {
            return None;
        }
        let page = match what {
            "title" | "episode" | "tracks" => Page::Title(self.title(id)),
            "seasons" => Page::Seasons(self.season_list()),
            "episodes" => {
                let season = read["season"].as_i64().unwrap();
                Page::Episodes(SeasonEpisodes {
                    episodes: self.episodes(season),
                    gaps: self.gaps[&season].clone(),
                })
            }
            "similar" | "collections" => {
                let facts = json!({ "title": what, "collection": null, "library_types": {} });
                return Some((facts, Some(others(what))));
            }
            "art" => {
                let facts = json!({ "title_art": true, "episode_images": "hide_unwatched" });
                return Some((facts, None));
            }
            "state" => {
                // One part that fails fails it all.
                let playing = read["playing"].as_str().map(|id| format!("title {id}"));
                if playing.is_some_and(|own| self.failing.contains(&own)) {
                    return None;
                }
                let seasons = read["seasons"].as_array().unwrap().iter();
                let seasons = seasons.map(|season| season.as_i64().unwrap());
                Page::State(Box::new(TitleState {
                    title: self.title(id),
                    playing: read["playing"].as_str().map(|id| self.title(id)),
                    seasons: self.season_list(),
                    episodes: seasons.map(|n| (n, self.episodes(n))).collect(),
                }))
            }
            what => panic!("there is no read {what}"),
        };
        Some((Value::Null, Some(page)))
    }

    /// The series "s", a season "season-1" or an episode "1.1".
    fn title(&self, id: &str) -> Arc<Title> {
        if id == "s" {
            let mut series = SERIES.clone();
            series.play_season_number = Some(self.play_season);
            series.flags.in_watchlist = self.in_watchlist;
            series.flags.is_favorite = self.is_favorite;
            series.flags.played = self.played;
            return Arc::new(series);
        }
        let mut title = EPISODE.clone();
        id.clone_into(&mut title.content_id);
        if let Some(season) = id.strip_prefix("season-") {
            title.kind = "season".to_owned();
            title.season_number = Some(season.parse().unwrap());
        } else {
            let (season, number) = place_of(id);
            id.clone_into(&mut title.play_target_id);
            (title.season_number, title.episode_number) = (Some(season), Some(number));
        }
        Arc::new(title)
    }

    fn season_list(&self) -> Vec<Season> {
        let seasons = self.seasons.iter().map(|(&number, rows)| {
            let mut season = SEASON.clone();
            season.number = number;
            season.is_specials = number == 0;
            season.content_id = format!("season-{number}");
            season.episode_count = rows.len() as i64;
            season.played = self.watched_seasons.contains(&number);
            season
        });
        seasons.collect()
    }

    fn episodes(&self, season: i64) -> Vec<Arc<Episode>> {
        let rows = self.seasons[&season].iter().map(|row| {
            let mut episode = EPISODE_ROW.clone();
            episode.content_id = id_of(season, row.number);
            episode.season_number = season;
            episode.episode_number = row.number;
            episode.played = row.played;
            episode.episode_number_end = (row.last > row.number).then_some(row.last);
            let spanned = (row.number + 1..=row.last).map(|number| SpannedEpisode {
                content_id: id_of(season, number),
                episode_number: number,
                title: String::new(),
                overview: None,
            });
            episode.spanned_episodes = spanned.collect();
            Arc::new(episode)
        });
        rows.collect()
    }
}

/// A row of two titles.
fn others(row: &str) -> Page {
    let cards = ["a", "b"].map(|title| {
        Arc::new(Card {
            content_id: format!("{row} {title}"),
            kind: "movie".to_owned(),
            ..Card::default()
        })
    });
    cards_of(vec![Row {
        cards: cards.to_vec(),
        ..Row::default()
    }])
}
