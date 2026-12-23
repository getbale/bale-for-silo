//! The Trailers & More row (TrailerRail.kt): the title's own extras first, then the videos that can be opened elsewhere,
//! each in the server's order.

use std::collections::HashSet;

use serde::Serialize;

use crate::api::encoded;
use crate::catalog::address::{Address, Resolver};
use crate::catalog::title::Title;
use crate::catalog::wire::{CatalogItemDetail, ItemExtra, ItemVideo};
use crate::dotnet::{eq_ignore_case, is_blank, lower, non_empty, title_case};

/// `TrailerCard`.
#[derive(Clone, Debug, Serialize)]
pub struct Trailer {
    pub key: String,
    pub title: String,
    /// An extra's length, or the site a video is on.
    pub secondary: Option<String>,
    pub thumbnail_url: Option<Address>,
    source: Source,
}

/// Where the video lives (`TrailerSource`).
#[derive(Clone, Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Source {
    Local {
        content_id: String,
        file_id: Option<String>,
    },
    Remote {
        site: String,
        key: String,
    },
}

impl Title {
    /// What the Trailer button plays: the first YouTube video, else the first extra.
    pub fn hero_trailer(&self) -> Option<&Trailer> {
        let first = |wanted: fn(&Source) -> bool| {
            let mut trailers = self.trailers.iter();
            trailers.find(|trailer| wanted(&trailer.source))
        };
        first(|source| matches!(source, Source::Remote { .. })).or_else(|| first(Source::plays))
    }
}

impl Source {
    /// Whether an extra's id is one the server plays: a single path segment (`TrailerLaunch.ServerContentId`).
    fn plays(&self) -> bool {
        const LONGEST: usize = 256;
        let Self::Local { content_id, .. } = self else {
            return false;
        };
        let id = content_id.trim();
        let is_known = |c: char| c.is_ascii_alphanumeric();
        id.len() <= LONGEST
            && id.contains(is_known)
            && id.chars().all(|c| is_known(c) || "-._~:".contains(c))
    }
}

pub fn trailers(item: &CatalogItemDetail, resolver: &Resolver) -> Vec<Trailer> {
    let extras = item.extras.iter().flatten();
    let videos = item.videos.iter().flatten();
    let mut trailers: Vec<Trailer> = extras
        .map(|extra| local(extra, resolver))
        .chain(videos.filter_map(|video| remote(video, resolver)))
        .collect();
    let mut keys = HashSet::new();
    trailers.retain(|trailer| keys.insert(trailer.key.clone()));
    trailers
}

fn local(extra: &ItemExtra, resolver: &Resolver) -> Trailer {
    let content_id = extra.content_id.clone().unwrap_or_default();
    Trailer {
        key: format!("local:{content_id}"),
        title: title(extra.title.as_deref(), extra.kind.as_deref()),
        secondary: extra
            .duration_seconds
            .filter(|&seconds| seconds > 0)
            .map(clock),
        thumbnail_url: resolver.resolve(extra.still_url.as_deref()),
        source: Source::Local {
            content_id,
            file_id: extra.file_id.filter(|&id| id > 0).map(|id| id.to_string()),
        },
    }
}

/// None for a video Bale can't open: only YouTube's can be.
fn remote(video: &ItemVideo, resolver: &Resolver) -> Option<Trailer> {
    let site = video.site.as_deref();
    let site = site.filter(|site| eq_ignore_case(Some(site), "youtube"))?;
    let key = video.site_key.as_deref();
    let key = key.filter(|key| !is_blank(Some(key)))?;
    let thumbnail = format!("https://i.ytimg.com/vi/{}/hqdefault.jpg", encoded(key));
    Some(Trailer {
        key: format!("remote:{site}:{key}"),
        title: title(video.name.as_deref(), video.kind.as_deref()),
        secondary: Some("YouTube".to_owned()),
        thumbnail_url: resolver.resolve(Some(&thumbnail)),
        source: Source::Remote {
            site: site.to_owned(),
            key: key.to_owned(),
        },
    })
}

/// Its own title, else what kind of video it is.
fn title(title: Option<&str>, kind: Option<&str>) -> String {
    if let Some(title) = non_empty(title) {
        return title.to_owned();
    }
    match lower(kind.unwrap_or_default()).as_str() {
        "behind_the_scenes" | "behind-the-scenes" => "Behind the Scenes".to_owned(),
        "deleted_scene" | "deleted-scene" => "Deleted Scene".to_owned(),
        "" => "Extra".to_owned(),
        kind => title_case(kind.replace(['_', '-'], " ").trim()),
    }
}

/// `PlayLabel.Clock`: "1:02:05" over an hour, "12:34" under.
fn clock(seconds: i64) -> String {
    // Through a double, as C# does: it can't hold every number that long.
    let seconds = seconds as f64 as i64;
    let (hours, minutes, seconds) = (seconds / 3600, seconds % 3600 / 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}
