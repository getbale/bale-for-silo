//! The Trailers & More row (TrailerRail.kt): the title's own extras first, then the videos that can be opened elsewhere,
//! each in the server's order.

use std::collections::HashSet;

use serde::{Serialize, Serializer};

use crate::api::encoded;
use crate::catalog::address::{Address, Resolver};
use crate::catalog::title::Title;
use crate::catalog::wire::{CatalogItemDetail, ItemExtra, ItemVideo};
use crate::dotnet::{eq_ignore_case, is_blank, lower, non_empty, title_case};

/// A trailer's card.
#[derive(Clone, Debug, Serialize)]
pub struct Trailer {
    pub key: String,
    pub title: String,
    /// An extra's length, or the site a video is on.
    pub secondary: Option<String>,
    pub thumbnail_url: Option<Address>,
    #[serde(rename = "launch", serialize_with = "launch")]
    pub source: Source,
}

/// `TrailerLaunch`: null for what nothing starts, and no title for a link.
fn launch<S: Serializer>(source: &Source, serializer: S) -> Result<S::Ok, S::Error> {
    #[derive(Default, Serialize)]
    struct Launch<'a> {
        content_id: Option<&'a str>,
        file_id: Option<&'a str>,
    }
    let launch = source.launch().map(|launch| match launch {
        TrailerLaunch::Extra {
            content_id,
            file_id,
        } => Launch {
            content_id: Some(content_id),
            file_id,
        },
        TrailerLaunch::Link(_) => Launch::default(),
    });
    launch.serialize(serializer)
}

/// What choosing a trailer does.
#[derive(Debug, PartialEq)]
pub enum TrailerLaunch<'a> {
    /// An extra of the server plays in the player as a title of its own, always from its start.
    Extra {
        content_id: &'a str,
        file_id: Option<&'a str>,
    },
    /// The video's public page, for the app that opens such links.
    Link(String),
}

/// Where the video lives.
#[derive(Clone, Debug)]
pub enum Source {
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
    /// None when Bale starts nothing of the kind: only what the server itself plays, and YouTube's own page of a video.
    pub fn launch(&self) -> Option<TrailerLaunch<'_>> {
        match self {
            Self::Local {
                content_id,
                file_id,
            } => Some(TrailerLaunch::Extra {
                content_id: server_content_id(content_id)?,
                file_id: file_id.as_deref(),
            }),
            // TrailerRail.kt: YouTube is the only site the clients can open.
            Self::Remote { site, key } if eq_ignore_case(Some(site), "youtube") => {
                watch_page(key).map(TrailerLaunch::Link)
            }
            Self::Remote { .. } => None,
        }
    }

    fn plays(&self) -> bool {
        matches!(self.launch(), Some(TrailerLaunch::Extra { .. }))
    }
}

/// The id of an extra when it is one the server plays: a single part of a path with a letter or digit in it, so it names
/// no scheme, host, path or query.
fn server_content_id(id: &str) -> Option<&str> {
    const LONGEST: usize = 256;
    let id = id.trim();
    let is_known = |c: char| c.is_ascii_alphanumeric();
    let is_one = id.len() <= LONGEST
        && id.contains(is_known)
        && id.chars().all(|c| is_known(c) || "-._~:".contains(c));
    is_one.then_some(id)
}

/// The key is only ever the value of the query: it can't lead to another host or path.
fn watch_page(key: &str) -> Option<String> {
    let key = non_empty(Some(key.trim()))?;
    Some(format!("https://www.youtube.com/watch?v={}", encoded(key)))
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

/// "1:02:05" over an hour, "12:34" under.
fn clock(seconds: i64) -> String {
    // Through a double, as the server's numbers are read: it can't hold every number that long.
    let seconds = seconds as f64 as i64;
    let (hours, minutes, seconds) = (seconds / 3600, seconds % 3600 / 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

#[cfg(test)]
mod tests;
