//! What the calls that read pages share (landing_calls.rs, grid_calls.rs).

use std::hash::{DefaultHasher, Hash, Hasher};
use std::panic::resume_unwind;

use serde::Deserialize;

use crate::api::{Api, ApiError};
use crate::catalog::wire::{self, Wire};

/// The widths pictures are asked for in (`ArtworkWidths`).
#[derive(Hash, Deserialize)]
pub struct Widths {
    poster: i32,
    backdrop: i32,
    logo: i32,
    still: i32,
}

/// What the caller keeps to learn whether the next answer is the same.
pub fn digest_text(digest: &DefaultHasher) -> String {
    format!("{:016x}", digest.finish())
}

/// The errors no part of a call may swallow: the caller renews the login or no longer waits.
pub fn ends_call(error: &ApiError) -> bool {
    error.is_login_rejected() || matches!(error, ApiError::Stopped)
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
