//! A film that the server has as a file, as the player reads it (`abi_stream.rs`, `winrt_stream.rs`).
//!
//! HuitzilAV's reader does the work (`film_reader/engine.rs`): HTTP/3 where the server has it, else HTTP/2 or HTTP/1.1,
//! and about 25 s of the film read ahead. Bale's older reader (`range_stream.rs`) stays for one version, to compare the
//! two: `bale-debug.sh ffmpeg-tune prefetch=<blocks>` picks it.

mod client;
#[cfg(feature = "debug-probes")]
mod debug_line;
mod engine;
pub mod known_servers;
mod place;
#[cfg(test)]
mod tests;

use std::time::Duration;

pub use client::network_changed;
#[cfg(feature = "debug-probes")]
pub use debug_line::follow as follow_debug_line;

use crate::auth_client::Refresher;
use crate::range_stream::{RangeStats, RangeStream, StreamError};

/// What the player says about a film when it opens it.
pub struct Film {
    pub url: String,
    pub headers: Vec<(String, String)>,
    /// Where the player will start, zero for the film's start.
    pub place: Duration,
    /// How long it lasts, if that is known.
    pub duration: Option<Duration>,
}

pub enum FilmReader {
    Engine(engine::EngineFile),
    Older(Box<RangeStream>),
}

impl FilmReader {
    pub fn open(film: Film) -> Result<Self, StreamError> {
        engine::EngineFile::open(film).map(Self::Engine)
    }

    /// With Bale's older reader, which fetches `prefetch_blocks` ahead.
    pub fn open_older(film: Film, prefetch_blocks: u32) -> Result<Self, StreamError> {
        let reader = RangeStream::open(film.url, film.headers, prefetch_blocks, film.place)?;
        reader.expect_refresher();
        Ok(Self::Older(Box::new(reader)))
    }

    pub fn length(&self) -> u64 {
        match self {
            Self::Engine(file) => file.length(),
            Self::Older(stream) => stream.length(),
        }
    }

    /// False for a server that ignores ranges: a skip back or far ahead then reads the film again from its start.
    pub fn supports_ranges(&self) -> bool {
        match self {
            Self::Engine(file) => file.supports_ranges(),
            Self::Older(stream) => stream.supports_ranges(),
        }
    }

    /// Replaces the request headers, e.g. after a token refresh.
    pub fn set_headers(&self, headers: Vec<(String, String)>) {
        match self {
            Self::Engine(file) => file.set_headers(headers),
            Self::Older(stream) => stream.set_headers(headers),
        }
    }

    /// Installs the owner's callback for fresh headers, which a 401 calls. False once the film is closed.
    pub fn set_refresher(&self, refresher: Refresher) -> bool {
        match self {
            Self::Engine(file) => file.set_refresher(refresher),
            Self::Older(stream) => stream.set_refresher(refresher),
        }
    }

    /// True when the latest read failed for any reason but closing. A later successful read clears it.
    pub fn last_read_failed(&self) -> bool {
        match self {
            Self::Engine(file) => file.last_read_failed(),
            Self::Older(stream) => stream.last_read_failed(),
        }
    }

    /// Waits for the first bytes at `position` and copies what is there; 0 at the film's end.
    pub fn read(&self, position: u64, buffer: &mut [u8]) -> Result<usize, StreamError> {
        match self {
            Self::Engine(file) => file.read(position, buffer),
            Self::Older(stream) => stream.read(position, buffer),
        }
    }

    pub fn stats(&self) -> RangeStats {
        match self {
            Self::Engine(file) => file.stats(),
            Self::Older(stream) => stream.stats(),
        }
    }

    /// Wakes every waiting read with `Disposed`. The refresh callback is never called after it returns.
    pub fn close(&self) {
        match self {
            Self::Engine(file) => file.close(),
            Self::Older(stream) => stream.close(),
        }
    }
}
