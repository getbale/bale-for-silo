//! The player's read-only, seekable HTTP body (C# wrapper:
//! src/Bale.Core/Playback/RustRangeStream.cs). Windows' MKV source alternates read positions and one
//! request per jump starved playback, so reads go through bounded, aligned 1 MiB blocks: a 32-block
//! LRU cache, up to `prefetch` blocks fetched ahead, three fetches at a time. A server without range
//! support gets a single sequential body that is reopened for backward or far-forward seeks.
//!
//! A block the player waits for rides out an outage: a failure retries at once, then a transient one
//! retries with backoff while the outage's retry window lasts, and a later outage after sustained
//! progress gets a window of its own (retry_window.rs, silo-android `bb59172f8`).
//!
//! Everything here runs on native threads, so .NET's garbage collector can never pause it
//! (docs/rust-port.md, slice 7). Nothing logs; errors are fixed categories. The URL and headers are
//! credentials and stay in memory.

use std::io::Read;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use crate::media_fault;
use crate::retry_window::{Policy, RetryWindow};
use blocks::State;
use sequential::Sequential;

mod blocks;
mod sequential;

pub const BLOCK_SIZE: u64 = 1024 * 1024;
pub const DEFAULT_PREFETCH_BLOCKS: u32 = 2;
pub const MAXIMUM_PREFETCH_BLOCKS: u32 = 16;
const FETCH_SLOTS: usize = 3;
pub use crate::auth_client::REFRESH_WAIT;

/// Why a call failed. The C# wrapper maps these to fixed exception messages.
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamError {
    Disposed = 1,
    /// A non-success status (the C# `RequireSuccess`).
    Status = 2,
    /// A range response that doesn't match the request or the stream's length.
    InvalidRange = 3,
    /// The body ended before its declared length.
    ShortBody = 4,
    /// Connection, TLS, timeout or read failure.
    Network = 5,
    /// The open response gave no usable total length.
    NoLength = 6,
    /// 401 even after a header refresh, or no refresh arrived (the C# handler's refresh-once rule).
    Unauthorized = 7,
    /// A progressive remux refused the request's range (409): reopen at the current position.
    RangeRefused = 8,
    /// 429/503/504 after every retry (the C# handler's give-up); not retried again.
    Busy = 9,
    /// An HLS playlist this reader won't play (encryption, byte ranges, a ladder, foreign URIs...):
    /// the caller keeps Windows' own HLS source.
    HlsUnsupported = 10,
}

pub use crate::auth_client::Refresher;

/// Diagnostics (C# `MediaRangeStream`). Times are microseconds.
#[repr(C)]
#[derive(Debug, Default, Clone, Copy)]
pub struct RangeStats {
    pub reads: u64,
    pub bytes_read: u64,
    pub smallest_read: u64,
    pub block_fetches: u64,
    pub cache_hits: u64,
    pub prefetch_hits: u64,
    pub demand_waits: u64,
    pub demand_wait_us: u64,
    pub max_demand_wait_us: u64,
    pub downloaded_bytes: u64,
    pub download_us: u64,
    pub block_allocations: u64,
    pub block_reuses: u64,
}

#[derive(Default)]
struct Counters {
    reads: AtomicU64,
    bytes_read: AtomicU64,
    smallest_read: AtomicU64,
    block_fetches: AtomicU64,
    cache_hits: AtomicU64,
    prefetch_hits: AtomicU64,
    demand_waits: AtomicU64,
    demand_wait_us: AtomicU64,
    max_demand_wait_us: AtomicU64,
    downloaded_bytes: AtomicU64,
    download_us: AtomicU64,
    block_allocations: AtomicU64,
    block_reuses: AtomicU64,
}

type Block = Arc<Vec<u8>>;

struct Shared {
    url: String,
    /// Headers, 401 refresh and busy retries, shared with the HLS stream.
    client: crate::auth_client::AuthClient,
    length: u64,
    prefetch_blocks: u64,
    disposed: AtomicBool,
    state: Mutex<State>,
    work: Condvar,
    counters: Counters,
    /// The outage retry window of the blocks the player waits for.
    retry: Mutex<RetryWindow>,
    /// The retry window's clock.
    epoch: Instant,
}

pub struct RangeStream {
    shared: Arc<Shared>,
    supports_ranges: bool,
    /// Reads are serialized by `read_lock`.
    sequential: Mutex<Sequential>,
    read_lock: Mutex<()>,
    /// The latest read failed (other than by closing). A demuxer reads a failed read as the end of
    /// the file, so the player asks this before it treats the end of the media as the title's end.
    last_read_failed: AtomicBool,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn micros(since: Instant) -> u64 {
    since.elapsed().as_micros().min(u128::from(u64::MAX)) as u64
}

/// `Content-Range: bytes <from>-<to>/<total>` for a 206 starting at `start`: (to, total).
pub fn parse_content_range(value: Option<&str>, start: u64) -> Option<(u64, u64)> {
    let (unit, rest) = value?.trim().split_once(' ')?;
    if !unit.eq_ignore_ascii_case("bytes") {
        return None;
    }
    let (range, total) = rest.trim().split_once('/')?;
    let (from, to) = range.split_once('-')?;
    let (from, to, total) = (
        from.trim().parse::<u64>().ok()?,
        to.trim().parse::<u64>().ok()?,
        total.trim().parse::<u64>().ok()?,
    );
    (from == start && to >= start && total > to).then_some((to, total))
}

impl Shared {
    fn request(&self, range: &str) -> Result<ureq::http::Response<ureq::Body>, StreamError> {
        self.client.get(&self.url, Some(range), |request| request)
    }

    /// A body read, counted as downloaded bytes and download time.
    fn read_network(&self, body: &mut dyn Read, buffer: &mut [u8]) -> Result<usize, StreamError> {
        if media_fault::outage() {
            return Err(StreamError::Network);
        }
        let started = Instant::now();
        let result = body.read(buffer);
        self.counters
            .download_us
            .fetch_add(micros(started), Ordering::Relaxed);
        let count = result.map_err(|_| StreamError::Network)?;
        self.counters
            .downloaded_bytes
            .fetch_add(count as u64, Ordering::Relaxed);
        Ok(count)
    }
}

impl RangeStream {
    /// Opens with an open-ended range request. A 206 gives the total length and is closed; a 200
    /// with a length means the server ignores ranges, and its body becomes the sequential reader.
    pub fn open(
        url: String,
        headers: Vec<(String, String)>,
        prefetch_blocks: u32,
    ) -> Result<Self, StreamError> {
        Self::open_with_policy(url, headers, prefetch_blocks, Policy::DIRECT_PLAY)
    }

    /// [`RangeStream::open`] with another retry window (tests scale it down).
    pub fn open_with_policy(
        url: String,
        headers: Vec<(String, String)>,
        prefetch_blocks: u32,
        policy: Policy,
    ) -> Result<Self, StreamError> {
        let prefetch_blocks =
            prefetch_blocks.clamp(DEFAULT_PREFETCH_BLOCKS, MAXIMUM_PREFETCH_BLOCKS);
        let probe = Shared {
            url,
            client: crate::auth_client::AuthClient::new(headers),
            length: 0,
            prefetch_blocks: u64::from(prefetch_blocks),
            disposed: AtomicBool::new(false),
            state: Mutex::new(State::default()),
            work: Condvar::new(),
            counters: Counters::default(),
            retry: Mutex::new(RetryWindow::new(policy)),
            epoch: Instant::now(),
        };
        probe
            .counters
            .smallest_read
            .store(u64::MAX, Ordering::Relaxed);
        let response = probe.request("bytes=0-")?;
        if !response.status().is_success() {
            return Err(StreamError::Status);
        }
        let status = response.status().as_u16();
        let content_range = response
            .headers()
            .get("content-range")
            .and_then(|value| value.to_str().ok());
        let content_length = response
            .headers()
            .get("content-length")
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.trim().parse::<u64>().ok());
        let (length, supports_ranges) = match (
            status,
            parse_content_range(content_range, 0),
            content_length,
        ) {
            (206, Some((_, total)), _) => (total, true),
            (200, _, Some(length)) => (length, false),
            _ => return Err(StreamError::NoLength),
        };
        let shared = Arc::new(Shared { length, ..probe });
        let sequential = if supports_ranges {
            // The open-ended probe supplies the total, not a body to keep alive between seeks.
            drop(response);
            Sequential {
                body: None,
                position: 0,
            }
        } else {
            let body: Box<dyn Read + Send> = Box::new(
                response
                    .into_body()
                    .into_with_config()
                    .limit(u64::MAX)
                    .reader(),
            );
            Sequential {
                body: Some(body),
                position: 0,
            }
        };
        if supports_ranges {
            for _ in 0..FETCH_SLOTS {
                let worker = shared.clone();
                std::thread::Builder::new()
                    .name("bale-range-fetch".into())
                    .spawn(move || worker.work())
                    .map_err(|_| StreamError::Network)?;
            }
        }
        Ok(RangeStream {
            shared,
            supports_ranges,
            sequential: Mutex::new(sequential),
            read_lock: Mutex::new(()),
            last_read_failed: AtomicBool::new(false),
        })
    }

    pub fn length(&self) -> u64 {
        self.shared.length
    }

    pub fn supports_ranges(&self) -> bool {
        self.supports_ranges
    }

    /// Replaces the request headers, e.g. after a token refresh: the next requests use them, and
    /// requests waiting after a 401 retry with them.
    pub fn set_headers(&self, headers: Vec<(String, String)>) {
        self.shared.client.set_headers(headers);
    }

    /// Installs the owner's refresh callback. False once the stream is closed (nothing is kept).
    pub fn set_refresher(&self, refresher: Refresher) -> bool {
        self.shared.client.set_refresher(refresher)
    }

    /// True when the latest read failed for any reason but closing: a spent retry window, a final
    /// status, a refused credential. A later successful read clears it.
    pub fn last_read_failed(&self) -> bool {
        self.last_read_failed.load(Ordering::Acquire)
    }

    pub fn read(&self, position: u64, buffer: &mut [u8]) -> Result<usize, StreamError> {
        let result = self.read_serialized(position, buffer);
        match result {
            Ok(_) => self.last_read_failed.store(false, Ordering::Release),
            Err(StreamError::Disposed) => {}
            Err(_) => self.last_read_failed.store(true, Ordering::Release),
        }
        result
    }

    fn read_serialized(&self, position: u64, buffer: &mut [u8]) -> Result<usize, StreamError> {
        let _serialized = lock(&self.read_lock);
        if self.shared.disposed.load(Ordering::Acquire) {
            return Err(StreamError::Disposed);
        }
        if buffer.is_empty() || position >= self.shared.length {
            return Ok(0);
        }
        let counters = &self.shared.counters;
        counters.reads.fetch_add(1, Ordering::Relaxed);
        counters
            .smallest_read
            .fetch_min(buffer.len() as u64, Ordering::Relaxed);
        let count = if self.supports_ranges {
            self.read_blocks(position, buffer)?
        } else {
            self.read_sequential(position, buffer)?
        };
        counters
            .bytes_read
            .fetch_add(count as u64, Ordering::Relaxed);
        Ok(count)
    }

    fn read_blocks(&self, position: u64, buffer: &mut [u8]) -> Result<usize, StreamError> {
        let shared = &self.shared;
        let mut copied = 0;
        while copied < buffer.len() && position + (copied as u64) < shared.length {
            let at = position + copied as u64;
            let index = at / BLOCK_SIZE;
            let block = if copied == 0 {
                let pending = shared.get_block(index)?;
                let waiting = matches!(&pending, Err(fetch) if !fetch.is_finished());
                let started = waiting.then(Instant::now);
                if waiting {
                    shared.counters.demand_waits.fetch_add(1, Ordering::Relaxed);
                }
                shared.prefetch_following(index);
                let block = match pending {
                    Ok(block) => Ok(block),
                    Err(fetch) => shared.wait_for(index, fetch),
                };
                if let Some(started) = started {
                    // One read waits once even if failed speculation falls back to demand retries.
                    let elapsed = micros(started);
                    shared
                        .counters
                        .demand_wait_us
                        .fetch_add(elapsed, Ordering::Relaxed);
                    shared
                        .counters
                        .max_demand_wait_us
                        .fetch_max(elapsed, Ordering::Relaxed);
                }
                block?
            } else {
                let cached = {
                    let mut state = lock(&shared.state);
                    if shared.disposed.load(Ordering::Acquire) {
                        return Err(StreamError::Disposed);
                    }
                    shared.find_cached(&mut state, index)
                };
                // A read need not fill the buffer: don't wait on another block after copying bytes.
                let Some(block) = cached else { break };
                shared.prefetch_following(index);
                block
            };
            let offset = (at % BLOCK_SIZE) as usize;
            let count = (buffer.len() - copied).min(block.len() - offset);
            buffer[copied..copied + count].copy_from_slice(&block[offset..offset + count]);
            copied += count;
        }
        Ok(copied)
    }

    pub fn stats(&self) -> RangeStats {
        let c = &self.shared.counters;
        let get = |value: &AtomicU64| value.load(Ordering::Relaxed);
        RangeStats {
            reads: get(&c.reads),
            bytes_read: get(&c.bytes_read),
            smallest_read: get(&c.smallest_read),
            block_fetches: get(&c.block_fetches),
            cache_hits: get(&c.cache_hits),
            prefetch_hits: get(&c.prefetch_hits),
            demand_waits: get(&c.demand_waits),
            demand_wait_us: get(&c.demand_wait_us),
            max_demand_wait_us: get(&c.max_demand_wait_us),
            downloaded_bytes: get(&c.downloaded_bytes),
            download_us: get(&c.download_us),
            block_allocations: get(&c.block_allocations),
            block_reuses: get(&c.block_reuses),
        }
    }
}

impl RangeStream {
    /// Stops the workers and wakes every waiting read with `Disposed`. A worker mid-request finishes
    /// that request (bounded by the agent's timeout) and exits; nothing waits for it here. Safe to
    /// call while other threads are inside `read`, and more than once.
    pub fn close(&self) {
        self.shared.disposed.store(true, Ordering::Release);
        let mut state = lock(&self.shared.state);
        state.cache.clear();
        state.free.clear();
        for (_, fetch) in state.queue.drain(..) {
            fetch.finish(Err(StreamError::Disposed));
        }
        for (_, fetch) in state.in_flight.drain() {
            fetch.finish(Err(StreamError::Disposed));
        }
        self.shared.work.notify_all();
        drop(state);
        // Waits for a refresh callback in progress; none starts afterwards. Wakes retry waits.
        self.shared.client.close();
    }
}

impl Drop for RangeStream {
    fn drop(&mut self) {
        self.close();
    }
}

#[cfg(test)]
mod tests;
