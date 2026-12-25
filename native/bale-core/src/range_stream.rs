//! The player's read-only, seekable HTTP body (C# wrapper:
//! src/Bale.Core/Playback/RustRangeStream.cs). Windows' MKV source alternates read positions and one
//! request per jump starved playback, so reads go through bounded, aligned 1 MiB blocks: a 32-block
//! LRU cache, up to `prefetch` blocks fetched ahead, three fetches at a time. A read has its bytes as soon
//! as they arrive, before the rest of their block. A server without range support gets a single sequential
//! body that is reopened for backward or far-forward seeks.
//!
//! Opening asks for the first block at once, and what else opening the film at its place needs follows as soon as the
//! film's head tells where it is (resume_ahead.rs).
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
use std::time::{Duration, Instant};

use crate::media_fault;
use crate::resume_ahead;
use crate::retry_window::{Policy, RetryWindow};
use arriving::Arriving;
use blocks::State;
use sequential::Sequential;

mod arriving;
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
    /// 401 even after a header refresh, or no refresh arrived (the refresh-once rule of auth_client.rs).
    Unauthorized = 7,
    /// A progressive remux refused the request's range (409): reopen at the current position.
    RangeRefused = 8,
    /// 429/503/504 after every retry; not retried again.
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
    /// The rest only from the engine's reader (film_reader.rs): what is read ahead right now, what of
    /// `downloaded_bytes` came over HTTP/3, requests sent again, and connections made anew.
    pub buffered_bytes: u64,
    pub http3_bytes: u64,
    pub retries: u64,
    pub reconnects: u64,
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
type Answer = ureq::http::Response<ureq::Body>;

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

/// Copies what `data` has from `offset` on into `buffer`; the count.
fn copy_from(data: &[u8], offset: usize, buffer: &mut [u8]) -> usize {
    let rest = data.get(offset..).unwrap_or_default();
    let count = rest.len().min(buffer.len());
    buffer[..count].copy_from_slice(&rest[..count]);
    count
}

fn header<'a>(answer: &'a Answer, name: &str) -> Option<&'a str> {
    answer.headers().get(name)?.to_str().ok()
}

/// The answer's `Content-Range` ([`parse_content_range`]).
fn range_of(answer: &Answer, start: u64) -> Option<(u64, u64)> {
    parse_content_range(header(answer, "content-range"), start)
}

fn length_of(answer: &Answer) -> Option<u64> {
    header(answer, "content-length")?.trim().parse().ok()
}

fn body_of(answer: Answer) -> Box<dyn Read + Send> {
    Box::new(
        answer
            .into_body()
            .into_with_config()
            .limit(u64::MAX)
            .reader(),
    )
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
    fn request(&self, range: &str) -> Result<Answer, StreamError> {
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
    /// Opens by asking for the first block. A 206 gives the total length, and its body is that block, still
    /// arriving; a 200 with a length means the server ignores ranges, and its body becomes the sequential reader.
    /// `place` is where the player will start, zero for the film's start.
    pub fn open(
        url: String,
        headers: Vec<(String, String)>,
        prefetch_blocks: u32,
        place: Duration,
    ) -> Result<Self, StreamError> {
        Self::open_with_policy(url, headers, prefetch_blocks, place, Policy::DIRECT_PLAY)
    }

    /// [`RangeStream::open`] with another retry window (tests scale it down).
    pub fn open_with_policy(
        url: String,
        headers: Vec<(String, String)>,
        prefetch_blocks: u32,
        place: Duration,
        policy: Policy,
    ) -> Result<Self, StreamError> {
        let prefetch_blocks =
            prefetch_blocks.clamp(DEFAULT_PREFETCH_BLOCKS, MAXIMUM_PREFETCH_BLOCKS);
        let mut shared = Shared {
            url,
            client: crate::auth_client::AuthClient::new(headers),
            length: 0,
            prefetch_blocks: u64::from(prefetch_blocks),
            disposed: AtomicBool::new(false),
            state: Mutex::default(),
            work: Condvar::new(),
            counters: Counters::default(),
            retry: Mutex::new(RetryWindow::new(policy)),
            epoch: Instant::now(),
        };
        shared
            .counters
            .smallest_read
            .store(u64::MAX, Ordering::Relaxed);
        let answer = shared.request(&format!("bytes=0-{}", BLOCK_SIZE - 1))?;
        if !answer.status().is_success() {
            return Err(StreamError::Status);
        }
        let (mut sequential, mut opening) = (Sequential::default(), None);
        let supports_ranges = match (
            answer.status().as_u16(),
            range_of(&answer, 0),
            length_of(&answer),
        ) {
            (206, Some((to, total)), _) => {
                shared.length = total;
                let size = total.min(BLOCK_SIZE);
                // Any other range is dropped: the first block is then fetched when it is asked for.
                if to == size - 1 {
                    let block = Arriving::new(size as usize, 0, false);
                    shared
                        .counters
                        .block_fetches
                        .fetch_add(1, Ordering::Relaxed);
                    shared.state = Mutex::new(State::opening(&block));
                    opening = Some((block, answer));
                }
                true
            }
            (200, _, Some(length)) => {
                shared.length = length;
                sequential.body = Some(body_of(answer));
                false
            }
            _ => return Err(StreamError::NoLength),
        };
        // Closes itself when a thread can't be started.
        let stream = RangeStream {
            shared: Arc::new(shared),
            supports_ranges,
            sequential: Mutex::new(sequential),
            read_lock: Mutex::new(()),
            last_read_failed: AtomicBool::new(false),
        };
        if supports_ranges {
            if let Some((block, answer)) = opening {
                stream.start("bale-range-open", move |shared| {
                    shared.receive_opening(&block, answer);
                })?;
                stream.start("bale-range-ahead", move |shared| {
                    resume_ahead::run(&*shared, BLOCK_SIZE, place);
                })?;
            }
            for _ in 0..FETCH_SLOTS {
                stream.start("bale-range-fetch", |shared| shared.work())?;
            }
        }
        Ok(stream)
    }

    fn start(
        &self,
        name: &str,
        job: impl FnOnce(Arc<Shared>) + Send + 'static,
    ) -> Result<(), StreamError> {
        let shared = self.shared.clone();
        std::thread::Builder::new()
            .name(name.into())
            .spawn(move || job(shared))
            .map(drop)
            .map_err(|_| StreamError::Network)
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

    /// The owner is about to install its refresh callback: a 401 waits for it.
    pub fn expect_refresher(&self) {
        self.shared.client.expect_refresher();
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
            self.shared.read_blocks(position, buffer)?
        } else {
            self.read_sequential(position, buffer)?
        };
        counters
            .bytes_read
            .fetch_add(count as u64, Ordering::Relaxed);
        Ok(count)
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
            ..RangeStats::default()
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
        state.close();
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
