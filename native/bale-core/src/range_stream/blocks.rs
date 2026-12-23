//! The blocks of a stream whose server has ranges: the cache, what is on its way, and the workers that fetch it.

use std::collections::{HashMap, VecDeque};
use std::io::Read;
use std::sync::atomic::Ordering;
use std::sync::{Arc, PoisonError};
use std::time::{Duration, Instant};

use super::arriving::Arriving;
use super::resume_ahead::Film;
use super::{
    Answer, BLOCK_SIZE, Block, Shared, StreamError, body_of, copy_from, lock, micros, range_of,
};
use crate::media_fault;

const CACHE_CAPACITY: usize = 32;
const FREE_BLOCKS: usize = 4;
/// The most taken from the network before readers get it.
const PIECE: usize = 64 * 1024;
/// The most blocks one element of a film's head or index may ask for early.
const EARLY_BLOCKS: u64 = 8;

struct CacheEntry {
    data: Block,
    /// Where in the block its fetch began.
    from: usize,
    /// Fetched ahead and not yet read: its first use counts as a prefetch hit.
    prefetched: bool,
    last_use: u64,
}

#[derive(Default)]
pub(super) struct State {
    cache: HashMap<u64, CacheEntry>,
    use_clock: u64,
    in_flight: HashMap<u64, Arc<Arriving>>,
    /// Blocks waiting for one of the three workers, the next one first.
    queue: VecDeque<(u64, Arc<Arriving>)>,
    /// Blocks only read to open the film (its head, its index): nothing is fetched after them.
    quiet: Vec<u64>,
    /// A read of the first block fetched nothing after it because the block is quiet.
    held_back: bool,
    /// The film is read on from wherever the player goes in it (Matroska), so a block is fetched from there. What lies
    /// before the place in its block, half a megabyte on average, would only come first.
    goes_forward: bool,
    /// The last block of the first second at the place a film is resumed at. Until a block up to there is here, nothing
    /// beyond it takes a part of the line from it.
    first_second: Option<u64>,
    /// Full-size block buffers reclaimed from evicted blocks no reader still holds.
    free: Vec<Vec<u8>>,
}

impl State {
    /// The first block, which the opening request already asked for. It is quiet until its head says whether the player
    /// reads on from it (resume_ahead.rs).
    pub(super) fn opening(block: &Arc<Arriving>) -> State {
        State {
            in_flight: HashMap::from([(0, block.clone())]),
            quiet: vec![0],
            ..State::default()
        }
    }

    /// Whether the block is there from `offset` on, or on its way.
    fn has(&self, index: u64, offset: usize) -> bool {
        let (cached, arriving) = (self.cache.get(&index), self.in_flight.get(&index));
        cached.is_some_and(|block| block.from <= offset)
            || arriving.is_some_and(|block| block.from <= offset)
    }

    /// Drops everything and ends every read that waits.
    pub(super) fn close(&mut self) {
        self.cache.clear();
        self.free.clear();
        self.queue.clear();
        for (_, block) in self.in_flight.drain() {
            block.fail(StreamError::Disposed);
        }
    }
}

/// How soon a block is needed.
#[derive(Clone, Copy, PartialEq)]
enum Need {
    /// The player waits for it.
    Now,
    /// Opening the film will ask for it.
    Soon,
    /// It follows what the player reads.
    Next,
}

/// Where a read finds its block.
enum Found {
    Ready(Block),
    Arriving {
        block: Arc<Arriving>,
        first_use: bool,
    },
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

/// A position's block and the offset in it.
fn place(position: u64) -> (u64, usize) {
    (position / BLOCK_SIZE, (position % BLOCK_SIZE) as usize)
}

impl Shared {
    fn is_disposed(&self) -> bool {
        self.disposed.load(Ordering::Acquire)
    }

    fn last_block(&self) -> u64 {
        self.length.saturating_sub(1) / BLOCK_SIZE
    }

    /// Reads from `position` on. A read need not fill the buffer: it waits for the first block's bytes, and takes from
    /// the blocks after it what is ready.
    pub(super) fn read_blocks(
        &self,
        position: u64,
        buffer: &mut [u8],
    ) -> Result<usize, StreamError> {
        let (index, offset) = place(position);
        let found = self.get_block(index, offset)?;
        self.prefetch_following(index);
        let mut copied = match found {
            Found::Ready(block) => copy_from(&block, offset, buffer),
            Found::Arriving { block, first_use } => {
                self.read_arriving(index, block, first_use, offset, buffer)?
            }
        };
        while copied < buffer.len() && position + (copied as u64) < self.length {
            let (index, offset) = place(position + copied as u64);
            let Some(block) = self.cached(index, offset)? else {
                break;
            };
            self.prefetch_following(index);
            copied += copy_from(&block, offset, &mut buffer[copied..]);
        }
        Ok(copied)
    }

    /// Reads from a block on its way, waiting for the bytes.
    fn read_arriving(
        &self,
        index: u64,
        mut block: Arc<Arriving>,
        first_use: bool,
        offset: usize,
        buffer: &mut [u8],
    ) -> Result<usize, StreamError> {
        let counters = &self.counters;
        let mut waiting_since = None;
        let result = loop {
            if !block.has(offset, buffer.len()) {
                // The player waits for a block once, however many reads follow its arrival and whether it has to be
                // fetched anew.
                if block.first_wait() && waiting_since.is_none() {
                    counters.demand_waits.fetch_add(1, Ordering::Relaxed);
                }
                waiting_since.get_or_insert_with(Instant::now);
            }
            match block.copy(offset, buffer) {
                // Speculation gets one attempt; the read asks for the block itself.
                Err(_) if block.ahead && !self.is_disposed() => {
                    match self.get_block(index, offset)? {
                        Found::Ready(block) => break Ok(copy_from(&block, offset, buffer)),
                        Found::Arriving { block: anew, .. } => block = anew,
                    }
                }
                result => break result,
            }
        };
        if let Some(since) = waiting_since {
            let elapsed = micros(since);
            counters
                .demand_wait_us
                .fetch_add(elapsed, Ordering::Relaxed);
            counters
                .max_demand_wait_us
                .fetch_max(block.add_wait(elapsed), Ordering::Relaxed);
        } else if result.is_ok() {
            counters.cache_hits.fetch_add(1, Ordering::Relaxed);
            if first_use && block.ahead {
                counters.prefetch_hits.fetch_add(1, Ordering::Relaxed);
            }
        }
        result
    }

    /// Looks a block up for a read from `offset` on, counting a cache hit and a first-use prefetch hit.
    fn find_cached(&self, state: &mut State, index: u64, offset: usize) -> Option<Block> {
        state.use_clock += 1;
        let clock = state.use_clock;
        let entry = state.cache.get_mut(&index)?;
        if entry.from > offset {
            return None;
        }
        entry.last_use = clock;
        self.counters.cache_hits.fetch_add(1, Ordering::Relaxed);
        if entry.prefetched {
            self.counters.prefetch_hits.fetch_add(1, Ordering::Relaxed);
            entry.prefetched = false;
        }
        Some(entry.data.clone())
    }

    fn cached(&self, index: u64, offset: usize) -> Result<Option<Block>, StreamError> {
        let mut state = lock(&self.state);
        if self.is_disposed() {
            return Err(StreamError::Disposed);
        }
        Ok(self.find_cached(&mut state, index, offset))
    }

    /// Fetches a block for a read from `offset` on. One already there or on its way that begins later stays with those
    /// who read it, and this one takes its place.
    fn start_fetch(
        &self,
        state: &mut State,
        index: u64,
        offset: usize,
        need: Need,
    ) -> Arc<Arriving> {
        let size = BLOCK_SIZE.min(self.length - index * BLOCK_SIZE);
        let from = if state.goes_forward { offset } else { 0 };
        let block = Arriving::new(size as usize, from, need != Need::Now);
        state.in_flight.insert(index, block.clone());
        // What the player waits for, or will at once, goes before what follows its last place.
        match need {
            Need::Now | Need::Soon => state.queue.push_front((index, block.clone())),
            Need::Next => state.queue.push_back((index, block.clone())),
        }
        self.work.notify_one();
        block
    }

    fn prefetch_following(&self, index: u64) {
        let mut state = lock(&self.state);
        if self.is_disposed() {
            return;
        }
        if state.quiet.contains(&index) {
            state.held_back |= index == 0;
            return;
        }
        if index > 0 {
            // The film is open and plays.
            state.quiet.clear();
        }
        let mut last = (index + self.prefetch_blocks).min(self.last_block());
        if state.in_flight.contains_key(&index)
            && let Some(end) = state.first_second.filter(|end| index <= *end)
        {
            last = last.min(end);
        }
        for next in index + 1..=last {
            if !state.has(next, 0) {
                self.start_fetch(&mut state, next, 0, Need::Next);
            }
        }
    }

    /// A ready block, or one on its way (joined, or asked for now), for a read from `offset` on.
    fn get_block(&self, index: u64, offset: usize) -> Result<Found, StreamError> {
        let mut state = lock(&self.state);
        if self.is_disposed() {
            return Err(StreamError::Disposed);
        }
        if let Some(block) = self.find_cached(&mut state, index, offset) {
            return Ok(Found::Ready(block));
        }
        let arriving = state.in_flight.get(&index);
        let block = match arriving.filter(|block| block.from <= offset).cloned() {
            Some(existing) => {
                let mut queue = state.queue.iter();
                let queued = queue.position(|(_, queued)| Arc::ptr_eq(queued, &existing));
                if let Some(next) = queued.and_then(|queued| state.queue.remove(queued)) {
                    state.queue.push_front(next);
                }
                existing
            }
            None => self.start_fetch(&mut state, index, offset, Need::Now),
        };
        // Marked under the lock its end takes too: it is either read while it arrives or a prefetch hit later.
        let first_use = block.mark_read();
        Ok(Found::Arriving { block, first_use })
    }

    fn now_ms(&self) -> u64 {
        self.epoch.elapsed().as_millis().min(u128::from(u64::MAX)) as u64
    }

    /// The fetch of one block; `opening` is the opening request's answer, which brings the first one. A new
    /// attempt goes on after the bytes the last one brought. Speculation gets one attempt. A demand fetch retries any
    /// failure once at once (a pooled connection the server closed fails its first request); after that a transient
    /// failure retries with backoff while the outage's window lasts (retry_window.rs), and anything else, or a spent
    /// window, belongs to playback recovery.
    fn fetch_block(
        &self,
        index: u64,
        block: &Arriving,
        mut opening: Option<Answer>,
    ) -> Result<(), StreamError> {
        let start = index * BLOCK_SIZE;
        let mut failures = 0;
        loop {
            let answer = match opening.take() {
                Some(answer) => Ok(answer),
                None => self.request_block(start, block),
            };
            let failure = match answer.and_then(|answer| self.receive(answer, block)) {
                Ok(()) => return Ok(()),
                Err(failure) => failure,
            };
            failures += 1;
            match failure.error {
                // A refresh already happened inside `request`, so another 401 is final; `Busy` already
                // waited out the client's retries (http.rs).
                StreamError::Disposed | StreamError::Unauthorized | StreamError::Busy => {
                    return Err(failure.error);
                }
                _ if block.ahead => return Err(failure.error),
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

    /// Asks for what the block, which lies at `start`, doesn't have yet.
    fn request_block(&self, start: u64, block: &Arriving) -> Result<Answer, Failure> {
        if self.is_disposed() {
            return Err(StreamError::Disposed.into());
        }
        self.counters.block_fetches.fetch_add(1, Ordering::Relaxed);
        let from = start + block.len() as u64;
        let last = start + block.size() as u64 - 1;
        let answer = self.request(&format!("bytes={from}-{last}"))?;
        if !answer.status().is_success() {
            return Err(Failure {
                error: StreamError::Status,
                transient: retryable_status(answer.status().as_u16()),
            });
        }
        match (answer.status().as_u16(), range_of(&answer, from)) {
            (206, Some((to, total))) if total == self.length && to == last => Ok(answer),
            _ => Err(StreamError::InvalidRange.into()),
        }
    }

    /// Hands an answer's bytes to the block as they arrive.
    fn receive(&self, answer: Answer, block: &Arriving) -> Result<(), Failure> {
        if !block.has_memory() {
            block.begin(self.memory(block.size()));
        }
        let mut body = body_of(answer);
        let mut piece = vec![0; PIECE];
        let mut left = block.size() - block.len();
        while left > 0 {
            if self.is_disposed() {
                return Err(StreamError::Disposed.into());
            }
            let count = self.read_network(&mut body, &mut piece[..left.min(PIECE)])?;
            if count == 0 {
                // A body that ended early is a premature end, resumable for a direct play.
                return Err(Failure {
                    error: StreamError::ShortBody,
                    transient: true,
                });
            }
            if !block.append(&piece[..count]) {
                return Err(StreamError::Disposed.into());
            }
            left -= count;
        }
        // Read to the end of the response. ureq returns a connection to its pool only once a body
        // reports its end; stopping at the last expected byte closed it, so every block paid a new
        // TCP + TLS handshake and slow start (console: ~10x slower blocks, many more stream waits).
        // The block has its bytes, so whatever this read says no longer matters.
        let _ = body.read(&mut [0]);
        Ok(())
    }

    fn memory(&self, size: usize) -> Vec<u8> {
        if size as u64 == BLOCK_SIZE {
            if let Some(buffer) = lock(&self.state).free.pop() {
                self.counters.block_reuses.fetch_add(1, Ordering::Relaxed);
                return buffer;
            }
            self.counters
                .block_allocations
                .fetch_add(1, Ordering::Relaxed);
        }
        Vec::with_capacity(size)
    }

    fn recycle(state: &mut State, mut data: Vec<u8>) {
        if data.capacity() as u64 >= BLOCK_SIZE && state.free.len() < FREE_BLOCKS {
            data.clear();
            state.free.push(data);
        }
    }

    /// Caches a fetched block, evicting the least recently used beyond capacity. An evicted block
    /// still held by a reader stays alive until that reader drops it.
    fn add_block(state: &mut State, index: u64, from: usize, data: Block, prefetched: bool) {
        if state
            .cache
            .get(&index)
            .is_some_and(|there| there.from <= from)
        {
            // Another fetch of the block brought more of it.
            return;
        }
        state.use_clock += 1;
        let clock = state.use_clock;
        state.cache.insert(
            index,
            CacheEntry {
                data,
                from,
                prefetched,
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
                Self::recycle(state, data);
            }
        }
    }

    /// Receives the opening request's answer, the first block. On a thread of its own: what else opening the film needs
    /// doesn't wait for a worker until the rest of this block is here.
    pub(super) fn receive_opening(&self, block: &Arriving, answer: Answer) {
        let result = self.fetch_block(0, block, Some(answer));
        self.end_fetch(0, block, result);
    }

    /// One of the three fetch workers: takes queued blocks in order until the stream is closed.
    pub(super) fn work(&self) {
        while let Some((index, block)) = self.next_fetch() {
            let result = self.fetch_block(index, &block, None);
            self.end_fetch(index, &block, result);
        }
    }

    /// The next block to fetch; None once the stream is closed.
    fn next_fetch(&self) -> Option<(u64, Arc<Arriving>)> {
        let mut state = lock(&self.state);
        loop {
            if self.is_disposed() {
                return None;
            }
            if let Some(next) = state.queue.pop_front() {
                return Some(next);
            }
            state = self
                .work
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// Puts a fetched block into the cache, or ends its reads with the error.
    fn end_fetch(&self, index: u64, block: &Arriving, result: Result<(), StreamError>) {
        if result.is_ok() {
            let bytes = (block.size() - block.from) as u64;
            lock(&self.retry).delivered(self.now_ms(), bytes);
        }
        let mut state = lock(&self.state);
        if self.is_disposed() {
            // Closing already ended it, unless another fetch of the block had taken its place.
            block.fail(StreamError::Disposed);
            return;
        }
        let current = state.in_flight.get(&index);
        if current.is_some_and(|current| std::ptr::eq(Arc::as_ptr(current), block)) {
            state.in_flight.remove(&index);
        }
        match result {
            Ok(()) => {
                let unread = block.ahead && !block.was_read();
                Self::add_block(&mut state, index, block.from, block.complete(), unread);
            }
            Err(error) => {
                let memory = block.fail(error);
                Self::recycle(&mut state, memory);
            }
        }
    }
}

#[cfg(test)]
impl Shared {
    pub(super) fn is_ready(&self, position: u64) -> bool {
        let (index, offset) = place(position);
        let state = lock(&self.state);
        let there = state.cache.get(&index);
        there.is_some_and(|block| block.from <= offset)
    }
}

/// The film for [`super::resume_ahead`], whose reads count nowhere and start no fetch.
impl Film for Shared {
    fn length(&self) -> u64 {
        self.length
    }

    fn read(&self, position: u64, buffer: &mut [u8]) -> usize {
        let mut copied = 0;
        while copied < buffer.len() {
            let (index, offset) = place(position + copied as u64);
            let (ready, arriving) = {
                let state = lock(&self.state);
                let ready = state.cache.get(&index).filter(|there| there.from <= offset);
                let arriving = state.in_flight.get(&index);
                (
                    ready.map(|there| there.data.clone()),
                    arriving.filter(|block| block.from <= offset).cloned(),
                )
            };
            let rest = &mut buffer[copied..];
            let count = match (ready, arriving) {
                (Some(block), _) => copy_from(&block, offset, rest),
                (None, Some(block)) => block.copy(offset, rest).unwrap_or(0),
                (None, None) => 0,
            };
            if count == 0 {
                break;
            }
            copied += count;
        }
        copied
    }

    fn goes_forward(&self) {
        lock(&self.state).goes_forward = true;
    }

    fn want(&self, from: u64, to: u64) {
        self.fetch_early(from, to, EARLY_BLOCKS, true);
    }

    fn want_place(&self, from: u64, to: u64) {
        lock(&self.state).first_second = Some(to.saturating_sub(1) / BLOCK_SIZE);
        self.fetch_early(from, to, 1 + self.prefetch_blocks, false);
    }

    fn read_on(&self) {
        let held_back = {
            let mut state = lock(&self.state);
            state.quiet.retain(|block| *block != 0);
            std::mem::take(&mut state.held_back)
        };
        if held_back {
            self.prefetch_following(0);
        }
    }
}

impl Shared {
    /// Fetches the blocks of `from..to`, `most` of them, before any other.
    fn fetch_early(&self, from: u64, to: u64, most: u64, quiet: bool) {
        let to = to.min(self.length);
        if from >= to {
            return;
        }
        let (first, offset) = place(from);
        let last = ((to - 1) / BLOCK_SIZE).min(first + most - 1);
        let mut state = lock(&self.state);
        if self.is_disposed() {
            return;
        }
        for index in (first..=last).rev() {
            if !quiet {
                state.quiet.retain(|block| *block != index);
            }
            let offset = if index == first { offset } else { 0 };
            if !state.has(index, offset) {
                if quiet {
                    state.quiet.push(index);
                }
                self.start_fetch(&mut state, index, offset, Need::Soon);
            }
        }
    }
}
