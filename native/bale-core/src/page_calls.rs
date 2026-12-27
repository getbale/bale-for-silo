//! What the calls that read pages share (landing_calls.rs, grid_calls.rs, title_calls.rs).

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::panic::resume_unwind;

use serde::Deserialize;

use crate::api::{Api, ApiError};
use crate::catalog::rows::is_visible_type;
use crate::catalog::wire::{self, UserLibraries, Wire};
use crate::dotnet::is_blank;

/// The widths pictures are asked for in (`ArtworkWidths`).
#[derive(Clone, Copy, Debug, PartialEq, Hash, Deserialize)]
pub struct Widths {
    pub poster: i32,
    pub backdrop: i32,
    pub logo: i32,
    pub still: i32,
}

impl Widths {
    /// Home's cards.
    pub const TV: Self = Self {
        poster: 208,
        backdrop: 1920,
        logo: 880,
        still: 372,
    };
    /// The posters of a grid, which are larger.
    pub const GRID: Self = Self {
        poster: 276,
        ..Self::TV
    };
}

/// What the caller keeps to learn whether the next answer is the same.
pub fn digest_text(digest: &DefaultHasher) -> String {
    format!("{:016x}", digest.finish())
}

/// The errors no part of a call may swallow: the caller renews the login or no longer waits.
pub fn ends_call(error: &ApiError) -> bool {
    error.is_login_rejected() || matches!(error, ApiError::Stopped)
}

/// None for a part the call can do without.
pub fn unless_ended<T>(part: Result<T, ApiError>) -> Result<Option<T>, ApiError> {
    match part {
        Ok(part) => Ok(Some(part)),
        Err(error) if ends_call(&error) => Err(error),
        Err(_) => Ok(None),
    }
}

pub fn read_answer<T: Wire + Default>(body: &[u8]) -> Result<T, ApiError> {
    wire::read(body).map_err(|_| ApiError::Unreadable)
}

/// Runs `read` for each of `items` at the same time; the results are in the items' order.
pub fn at_once<T: Sync, R: Send>(items: &[T], read: impl Fn(&T) -> R + Sync) -> Vec<R> {
    std::thread::scope(|scope| {
        let read = &read;
        let threads: Vec<_> = items
            .iter()
            .map(|item| scope.spawn(move || read(item)))
            .collect();
        let results = threads.into_iter().map(|thread| thread.join());
        results
            .map(|result| result.unwrap_or_else(|panic| resume_unwind(panic)))
            .collect()
    })
}

/// The libraries TV shows the profile, by id with their type; never one of books.
/// None when the list can't be read.
pub fn shown_libraries(api: Api) -> Result<Option<HashMap<String, String>>, ApiError> {
    let libraries = api
        .get_bytes("/api/v2/user/libraries", &[])
        .and_then(|answer| read_answer::<UserLibraries>(&answer));
    let libraries = match libraries {
        Err(error) if ends_call(&error) => return Err(error),
        Err(_) => return Ok(None),
        Ok(libraries) => libraries.items.unwrap_or_default(),
    };
    let mut shown = HashMap::new();
    for library in libraries {
        let id = library.id.filter(|id| !is_blank(Some(id)));
        if let Some(id) = id.filter(|_| is_visible_type(library.kind.as_deref())) {
            shown.entry(id).or_insert(library.kind.unwrap_or_default());
        }
    }
    Ok(Some(shown))
}

/// Whose call it is.
pub fn profile_of(api: Api) -> Option<String> {
    let mut headers = api.headers.iter();
    let profile = headers.find(|(name, _)| name.eq_ignore_ascii_case("X-Profile-Id"));
    profile.map(|(_, id)| id.clone())
}

pub struct Query(pub Vec<(&'static str, String)>);

impl Query {
    /// Adds a parameter that has a value, also an empty one.
    pub fn add(&mut self, name: &'static str, value: Option<&str>) {
        self.0.extend(value.map(|value| (name, value.to_owned())));
    }

    fn pairs(&self) -> Vec<(&str, &str)> {
        let pairs = self.0.iter();
        pairs.map(|(name, value)| (*name, value.as_str())).collect()
    }

    pub fn get(&self, api: Api, path: &str) -> Result<Vec<u8>, ApiError> {
        api.get_bytes(path, &self.pairs())
    }

    pub fn post(&self, api: Api, path: &str, body: &[u8]) -> Result<Vec<u8>, ApiError> {
        api.post_bytes(path, &self.pairs(), body)
    }
}

impl Widths {
    pub fn query(&self) -> Query {
        Query(vec![
            ("poster_width", self.poster.to_string()),
            ("backdrop_width", self.backdrop.to_string()),
            ("logo_width", self.logo.to_string()),
            ("still_width", self.still.to_string()),
        ])
    }
}
