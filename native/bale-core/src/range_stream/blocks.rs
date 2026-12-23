//! The blocks of a stream whose server has ranges: the cache, what is on its way, and the workers that fetch it.

use std::collections::{HashMap, VecDeque};
use std::io::Read;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::Duration;

use super::{BLOCK_SIZE, Block, Shared, StreamError, lock, parse_content_range};
use crate::media_fault;

const CACHE_CAPACITY: usize = 32;
const FREE_BLOCKS: usize = 4;

pub(super) struct CacheEntry {
    data: Block,
    /// Fetched ahead and not yet read: its first use counts as a prefetch hit.
    prefetched: bool,
    last_use: u64,
}

/// One fetch, shared by every reader of its block and by the worker running it.
pub(super) struct Fetch {
    prefetch: bool,
    result: Mutex<Option<Result<Block, StreamError>>>,
    done: Condvar,
}

impl Fetch {
    fn new(prefetch: bool) -> Arc<Self> {
        Arc::new(Fetch {
            prefetch,
            result: Mutex::new(None),
            done: Condvar::new(),
        })
    }

    pub(super) fn finish(&self, result: Result<Block, StreamError>) {
        *lock(&self.result) = Some(result);
        self.done.notify_all();
    }

    pub(super) fn is_finished(&self) -> bool {
        lock(&self.result).is_some()
    }

    fn wait(&self) -> Result<Block, StreamError> {
        let mut result = lock(&self.result);
        loop {
            if let Some(result) = result.as_ref() {
                return result.clone();
            }
            result = self
                .done
                .wait(result)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }
}

#[derive(Default)]
pub(super) struct State {
    pub(super) cache: HashMap<u64, CacheEntry>,
    use_clock: u64,
    pub(super) in_flight: HashMap<u64, Arc<Fetch>>,
    /// Fetches waiting for one of the three workers, oldest first.
    pub(super) queue: VecDeque<(u64, Arc<Fetch>)>,
    /// Full-size block buffers reclaimed from evicted blocks no reader still holds.
    pub(super) free: Vec<Vec<u8>>,
}

/// A failed block attempt, and whether the retry window may try it again.
struct Failure {
    error: StreamError,
    /// A transport failure, a body that ended early, or a status a restarting server answers
    /// (silo-android `isRetryableMediaLoadFailure` for a resumable direct play).
    transient: bool,
}

impl From<StreamError> for Failure {
    fn from(error: StreamError) -> Self {
        Failure {
            error,
            transient: error == StreamError::Network,
        }
    }
}

/// silo-android `isRetryableMediaStatus`. 429/503/504 never arrive here: the client already waited out
/// their retries and answers `Busy`.
fn retryable_status(status: u16) -> bool {
    matches!(status, 404 | 500 | 502 | 503 | 504 | 520..=527 | 530)
}

impl Shared {
    fn last_block(&self) -> u64 {
        self.length.saturating_sub(1) / BLOCK_SIZE
    }

    /// Looks a block up for a read, counting a cache hit and a first-use prefetch hit.
    pub(super) fn find_cached(&self, state: &mut State, index: u64) -> Option<Block> {
        state.use_clock += 1;
        let clock = state.use_clock;
        let entry = state.cache.get_mut(&index)?;
        entry.last_use = clock;
        self.counters.cache_hits.fetch_add(1, Ordering::Relaxed);
        if entry.prefetched {
            self.counters.prefetch_hits.fetch_add(1, Ordering::Relaxed);
            entry.prefetched = false;
        }
        Some(entry.data.clone())
    }

    fn start_fetch(&self, state: &mut State, index: u64, prefetch: bool) -> Arc<Fetch> {
        let fetch = Fetch::new(prefetch);
        state.in_flight.insert(index, fetch.clone());
        state.queue.push_back((index, fetch.clone()));
        self.work.notify_one();
        fetch
    }

    pub(super) fn prefetch_following(&self, index: u64) {
        let mut state = lock(&self.state);
        if self.disposed.load(Ordering::Acquire) {
            return;
        }
        let last = (index + self.prefetch_blocks).min(self.last_block());
        for next in index + 1..=last {
            if !state.cache.contains_key(&next) && !state.in_flight.contains_key(&next) {
                self.start_fetch(&mut state, next, true);
            }
        }
    }

    /// A ready block, or the fetch to wait for (joined or started as a demand fetch).
    pub(super) fn get_block(&self, index: u64) -> Result<Result<Block, Arc<Fetch>>, StreamError> {
        let mut state = lock(&self.state);
        if self.disposed.load(Ordering::Acquire) {
            return Err(StreamError::Disposed);
        }
        if let Some(block) = self.find_cached(&mut state, index) {
            return Ok(Ok(block));
        }
        let fetch = match state.in_flight.get(&index) {
            Some(existing) => existing.clone(),
            None => self.start_fetch(&mut state, index, false),
        };
        Ok(Err(fetch))
    }

    /// Waits for a fetch. A read joining failed speculation retries with its own demand fetch.
    pub(super) fn wait_for(&self, index: u64, fetch: Arc<Fetch>) -> Result<Block, StreamError> {
        match fetch.wait() {
            Ok(block) => {
                let mut state = lock(&self.state);
                if self.disposed.load(Ordering::Acquire) {
                    return Err(StreamError::Disposed);
                }
                state.use_clock += 1;
                let clock = state.use_clock;
                if let Some(entry) = state
                    .cache
                    .get_mut(&index)
                    .filter(|entry| Arc::ptr_eq(&entry.data, &block))
                {
                    entry.last_use = clock;
                    // Waiting on speculation isn't a hit on an already-ready prefetched block.
                    entry.prefetched = false;
                }
                Ok(block)
            }
            Err(_) if fetch.prefetch && !self.disposed.load(Ordering::Acquire) => {
                match self.get_block(index)? {
                    Ok(block) => Ok(block),
                    Err(retry) => self.wait_for(index, retry),
                }
            }
            Err(error) => Err(error),
        }
    }

    fn now_ms(&self) -> u64 {
        self.epoch.elapsed().as_millis().min(u128::from(u64::MAX)) as u64
    }

    /// A worker's fetch of one block. Speculation gets one attempt. A demand fetch retries any failure
    /// once at once (a pooled connection the server closed fails its first request); after that a
    /// transient failure retries with backoff while the outage's window lasts (retry_window.rs), and
    /// anything else, or a spent window, belongs to playback recovery.
    fn fetch_block(&self, index: u64, prefetch: bool) -> Result<Block, StreamError> {
        let start = index * BLOCK_SIZE;
        let size = BLOCK_SIZE.min(self.length - start);
        let mut failures = 0;
        loop {
            let failure = match self.fetch_once(start, size) {
                Ok(block) => return Ok(block),
                Err(failure) => failure,
            };
            failures += 1;
            match failure.error {
                // A refresh already happened inside `request`, so another 401 is final; `Busy` already
                // waited out the client's retries (http.rs).
                StreamError::Disposed | StreamError::Unauthorized | StreamError::Busy => {
                    return Err(failure.error);
                }
                _ if prefetch => return Err(failure.error),
                _ if failures == 1 => continue,
                _ if !failure.transient => return Err(failure.error),
                _ => {}
            }
            let decision = lock(&self.retry).failed(self.now_ms(), start);
            if decision.renewed {
                media_fault::count(&media_fault::RANGE_RENEWALS);
            }
            let Some(delay) = decision.delay_ms else {
                media_fault::count(&media_fault::RANGE_GIVEN_UP);
                return Err(failure.error);
            };
            media_fault::count(&media_fault::RANGE_RETRIES);
            if !self
                .client
                .sleep_unless_closed(Duration::from_millis(delay))
            {
                return Err(StreamError::Disposed);
            }
        }
    }

    fn fetch_once(&self, start: u64, size: u64) -> Result<Block, Failure> {
        if self.disposed.load(Ordering::Acquire) {
            return Err(StreamError::Disposed.into());
        }
        self.counters.block_fetches.fetch_add(1, Ordering::Relaxed);
        let response = self.request(&format!("bytes={}-{}", start, start + size - 1))?;
        if !response.status().is_success() {
            return Err(Failure {
                error: StreamError::Status,
                transient: retryable_status(response.status().as_u16()),
            });
        }
        let content_range = response
            .headers()
            .get("content-range")
            .and_then(|value| value.to_str().ok());
        match (
            response.status().as_u16(),
            parse_content_range(content_range, start),
        ) {
            (206, Some((to, total))) if total == self.length && to == start + size - 1 => {}
            _ => return Err(StreamError::InvalidRange.into()),
        }
        let mut data = if size == BLOCK_SIZE {
            match lock(&self.state).free.pop() {
                Some(buffer) => {
                    self.counters.block_reuses.fetch_add(1, Ordering::Relaxed);
                    buffer
                }
                None => {
                    self.counters
                        .block_allocations
                        .fetch_add(1, Ordering::Relaxed);
                    vec![0; BLOCK_SIZE as usize]
                }
            }
        } else {
            vec![0; size as usize]
        };
        let mut body = response
            .into_body()
            .into_with_config()
            .limit(u64::MAX)
            .reader();
        let mut downloaded = 0;
        let outcome = loop {
            if downloaded == data.len() {
                break Ok(());
            }
            if self.disposed.load(Ordering::Acquire) {
                break Err(StreamError::Disposed.into());
            }
            match self.read_network(&mut body, &mut data[downloaded..]) {
                // A body that ended early is a premature end, resumable for a direct play.
                Ok(0) => {
                    break Err(Failure {
                        error: StreamError::ShortBody,
                        transient: true,
                    });
                }
                Ok(count) => downloaded += count,
                Err(error) => break Err(error.into()),
            }
        };
        // Read to the end of the response. ureq returns a connection to its pool only once a body
        // reports its end; stopping at the last expected byte closed it, so every block paid a new
        // TCP + TLS handshake and slow start (console: ~10x slower blocks, many more stream waits).
        let outcome = outcome.and_then(|()| {
            let mut end = [0u8; 1];
            match body.read(&mut end) {
                Ok(0) => Ok(()),
                Ok(_) => Err(StreamError::InvalidRange.into()),
                Err(_) => Err(StreamError::Network.into()),
            }
        });
        match outcome {
            Ok(()) => Ok(Arc::new(data)),
            Err(error) => {
                self.recycle(&mut lock(&self.state), data);
                Err(error)
            }
        }
    }

    fn recycle(&self, state: &mut State, data: Vec<u8>) {
        if data.len() as u64 == BLOCK_SIZE && state.free.len() < FREE_BLOCKS {
            state.free.push(data);
        }
    }

    /// Caches a fetched block, evicting the least recently used beyond capacity. An evicted block
    /// still held by a reader stays alive until that reader drops it.
    fn add_block(&self, state: &mut State, index: u64, block: &Block, prefetch: bool) {
        state.use_clock += 1;
        let clock = state.use_clock;
        state.cache.insert(
            index,
            CacheEntry {
                data: block.clone(),
                prefetched: prefetch,
                last_use: clock,
            },
        );
        if state.cache.len() > CACHE_CAPACITY {
            let oldest = state
                .cache
                .iter()
                .min_by_key(|(_, entry)| entry.last_use)
                .map(|(index, _)| *index);
            if let Some(evicted) = oldest.and_then(|oldest| state.cache.remove(&oldest))
                && let Ok(data) = Arc::try_unwrap(evicted.data)
            {
                self.recycle(state, data);
            }
        }
    }

    /// One of the three fetch workers: takes queued fetches in order until the stream is disposed.
    pub(super) fn work(self: Arc<Self>) {
        loop {
            let (index, fetch) = {
                let mut state = lock(&self.state);
                loop {
                    if self.disposed.load(Ordering::Acquire) {
                        return;
                    }
                    if let Some(job) = state.queue.pop_front() {
                        break job;
                    }
                    state = self
                        .work
                        .wait(state)
                        .unwrap_or_else(PoisonError::into_inner);
                }
            };
            let result = self.fetch_block(index, fetch.prefetch);
            if let Ok(block) = &result {
                lock(&self.retry).delivered(self.now_ms(), block.len() as u64);
            }
            {
                let mut state = lock(&self.state);
                state.in_flight.remove(&index);
                let result = match result {
                    Ok(block) if !self.disposed.load(Ordering::Acquire) => {
                        self.add_block(&mut state, index, &block, fetch.prefetch);
                        Ok(block)
                    }
                    Ok(_) => Err(StreamError::Disposed),
                    Err(error) => Err(error),
                };
                fetch.finish(result);
            }
        }
    }
}
