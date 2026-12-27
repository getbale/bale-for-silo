//! A server with a series of eight seasons of two episodes ("2-1" is the first of the second) and a movie. It knows what was
//! watched.

use std::collections::{BTreeMap, BTreeSet};

use bale_core::test_http::Reply;
use serde_json::{Value, json};

use super::super::{Start, TitlePage};
use crate::host::Attach;
use crate::test_visit;
use crate::test_visit::detail::DetailScreen;

pub type Visit = test_visit::Visit<TitlePage, DetailScreen, Silo>;

const SEASONS: std::ops::RangeInclusive<i64> = 1..=8;

pub struct Silo {
    /// By their paths, what is not as below.
    pub answers: BTreeMap<String, Value>,
    /// The paths that get this status and nothing else.
    pub refused: BTreeMap<String, u16>,
    pub watched: BTreeSet<String>,
    /// The first season has an episode to come, and four of the second are missing.
    pub has_gaps: bool,
    /// The subtitle language every title says is chosen.
    pub language: &'static str,
}

impl Default for Silo {
    fn default() -> Self {
        Self {
            answers: BTreeMap::new(),
            refused: BTreeMap::new(),
            watched: BTreeSet::new(),
            has_gaps: false,
            language: "en",
        }
    }
}

/// The host's part of a visit: a viewer who speaks English and always reads along, on a console that plays the usual codecs.
pub fn attach() -> Attach {
    let playback = json!({
        "audio": { "decode_codecs": ["aac", "eac3"], "passthrough": null }, "audio_language": "en",
        "display": null, "played": null, "saved_tracks": null,
    });
    Attach {
        playback: Some(serde_json::from_value(playback).unwrap()),
        ..test_visit::attach()
    }
}

/// The page before it is on screen.
pub fn before(silo: Silo, start: Start) -> Visit {
    let mut visit = Visit::of(TitlePage::new(start), silo);
    visit.headers = vec![("X-Profile-Id".to_owned(), "own".to_owned())];
    visit
}

/// Off the screen, and back.
pub fn return_to(visit: &mut Visit) {
    visit.leave();
    visit.enter_as(attach());
}

pub fn start(id: &str, kind: &str) -> Start {
    Start {
        id: id.to_owned(),
        kind: Some(kind.to_owned()),
        season: None,
        episode: None,
        library: None,
    }
}

/// "2-1": the second season's first.
pub fn episode_of(season: i64, number: i64) -> String {
    format!("{season}-{number}")
}

/// Each title's: the one Auto plays, and a smaller one.
pub fn files() -> Value {
    json!([
        { "file_id": "f", "resolution": "2160p",
          "audio_tracks": [
              { "language": "eng", "codec": "eac3", "layout": "5.1", "default": true },
              { "language": "jpn", "codec": "aac", "channels": 2 }],
          "subtitle_tracks": [
              { "index": 10, "language": "eng", "codec": "srt" },
              { "index": 11, "language": "ger", "codec": "srt" },
              { "index": 0, "language": "fre", "codec": "srt", "title": "SDH", "external": true }] },
        { "file_id": "g", "resolution": "1080p" },
    ])
}

impl Silo {
    pub fn with(path: &str, answer: Value) -> Self {
        let mut silo = Self::default();
        silo.answers.insert(path.to_owned(), answer);
        silo
    }

    /// One where this path fails.
    pub fn refusing(path: &str) -> Self {
        let mut silo = Self::default();
        silo.refuse(path);
        silo
    }

    pub fn refuse(&mut self, path: &str) {
        self.refused.insert(path.to_owned(), 500);
    }

    /// The episode, or all of the series.
    pub fn watch(&mut self, id: &str) {
        let episodes = SEASONS.flat_map(|season| [1, 2].map(|number| episode_of(season, number)));
        let watched = episodes.filter(|episode| id == "show" || id == episode);
        self.watched.extend(watched);
        if id == "film" {
            self.watched.insert(id.to_owned());
        }
    }

    pub fn film(&self) -> Value {
        json!({
            "content_id": "film", "type": "movie", "title": "Harbor", "overview": "A harbor.",
            "tagline": "Ships.", "year": 2024, "versions": files(),
            "effective_subtitle_language": self.language,
            "user_state": { "played": self.watched.contains("film") }, "user_data": self.progress("film"),
            "cast": [{ "name": "Ann Lee", "person_id": "7" }, { "name": "Old Credit" }],
            "extras": [{ "content_id": "extra-1", "file_id": 5, "title": "Making Of" },
                { "content_id": "a/../b", "title": "Broken" }],
            "videos": [{ "site": "YouTube", "site_key": "abc", "name": "First Look" }],
        })
    }

    fn series(&self) -> Value {
        let is_watched = |id: String| self.watched.contains(&id);
        let mut episodes = SEASONS.flat_map(|season| [1, 2].map(|n| episode_of(season, n)));
        json!({
            "content_id": "show", "type": "series", "title": "Show", "overview": "All about it",
            "play_season_number": 1, "user_state": { "played": episodes.all(is_watched) },
        })
    }

    /// An episode's own title.
    pub fn episode(&self, id: &str) -> Value {
        let (season, _) = id.split_once('-').unwrap();
        json!({
            "content_id": id, "type": "episode", "title": "Part", "series_id": "show",
            "season_number": season.parse::<i64>().unwrap(), "versions": files(),
            "effective_subtitle_language": self.language,
            "user_state": { "played": self.watched.contains(id) }, "user_data": self.progress(id),
        })
    }

    /// Half of it was played, unless all was.
    fn progress(&self, id: &str) -> Value {
        let played = self.watched.contains(id);
        json!({ "played": played, "position_seconds": if played { 0 } else { 600 }, "duration_seconds": 1200 })
    }

    fn title(&self, id: &str) -> Value {
        match id {
            "show" => self.series(),
            "film" => self.film(),
            // An extra of the server: a title that plays itself, saved in its middle.
            "extra-1" => json!({
                "content_id": "extra-1", "type": "extra", "title": "Making Of",
                "versions": [{ "file_id": "4" }, { "file_id": "5" }], "user_data": self.progress(id),
            }),
            _ if id.contains('-') => self.episode(id),
            _ => {
                json!({ "content_id": id, "type": "movie", "title": "Other", "versions": files() })
            }
        }
    }

    fn gaps(&self, season: &str) -> Value {
        let gap = |season: i64, number: i64, date: &str| {
            json!({ "content_id": episode_of(season, number), "episode_number": number,
                "title": format!("Part {number}"), "air_date": date })
        };
        match season {
            "s-1" if self.has_gaps => json!([gap(1, 3, "2999-01-01")]),
            "s-2" if self.has_gaps => {
                json!([3, 4, 5, 6].map(|number| gap(2, number, "2024-10-04")))
            }
            _ => json!([]),
        }
    }

    fn found(&self, path: &str) -> Value {
        let parts: Vec<&str> = path.split('/').collect();
        match parts[..] {
            ["catalog", "items", id, "unavailable-episodes"] => json!({ "items": self.gaps(id) }),
            ["catalog", "items", id] => self.title(id),
            ["catalog", "series", _, "seasons"] => {
                let seasons = SEASONS.map(|season| {
                    json!({ "content_id": format!("s-{season}"), "season_number": season, "episode_count": 2 })
                });
                json!({ "items": seasons.collect::<Vec<_>>() })
            }
            ["catalog", "series", _, "seasons", season, "episodes"] => {
                let episodes = [1, 2].map(|number| {
                    let id = episode_of(season.parse().unwrap(), number);
                    json!({ "content_id": id, "episode_number": number, "title": format!("Part {id}"),
                        "user_data": self.progress(&id) })
                });
                json!({ "items": episodes })
            }
            ["recommendations", "similar", _] => json!({ "items": [
                { "content_id": "other", "type": "movie", "title": "Other" }] }),
            ["profiles"] => json!({ "items": [{ "id": "own", "name": "Own", "language": "en" }] }),
            ["settings", "values", "effective"] => json!({ "items": [
                { "key": "playback.subtitle_language", "value": "en" },
                { "key": "playback.subtitle_mode", "value": "always" }] }),
            _ => json!({}),
        }
    }
}

impl test_visit::Library for Silo {
    fn answer(&self, target: &str, _: &[u8]) -> Reply {
        let path = target.split('?').next().unwrap();
        let path = path.trim_start_matches("/api/v2/");
        if let Some(&status) = self.refused.get(path) {
            return Reply::Full {
                status,
                headers: Vec::new(),
                body: json!({ "title": "Down for repairs" }).to_string().into(),
            };
        }
        let answer = self.answers.get(path).cloned();
        let answer = answer.unwrap_or_else(|| self.found(path));
        Reply::Full {
            status: 200,
            headers: vec![("Content-Type".into(), "application/json".into())],
            body: answer.to_string().into(),
        }
    }
}
