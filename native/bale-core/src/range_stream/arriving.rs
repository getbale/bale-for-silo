//! A block on its way from the server. The worker appends what arrives and readers copy it from there, so the
//! player has a block's first bytes one round trip after it asked for them, not once the whole block is in.
//!
//! Lock order: the stream's state before a block's, never the other way round.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};

use super::{Block, StreamError, copy_from, lock};

/// Shared by every reader of the block and by the worker fetching it.
pub(super) struct Arriving {
    /// Where in the block the fetch began (blocks.rs `State::goes_forward`): what lies before it never arrives.
    pub(super) from: usize,
    /// Fetched ahead of the player: it gets one attempt, and a read that needs it then asks anew.
    pub(super) ahead: bool,
    size: usize,
    state: Mutex<State>,
    moved: Condvar,
    /// The player has read from it, so once complete it isn't a block that was ready ahead.
    read: AtomicBool,
    /// The player has waited for it, and for how long in all.
    waited: AtomicBool,
    waited_us: AtomicU64,
}

#[derive(Default)]
struct State {
    /// What is there, from the block's start (zeros before `from`); empty once the block has ended.
    data: Vec<u8>,
    end: Option<Result<Block, StreamError>>,
}

impl Arriving {
    pub(super) fn new(size: usize, from: usize, ahead: bool) -> Arc<Self> {
        Arc::new(Arriving {
            from,
            ahead,
            size,
            state: Mutex::default(),
            moved: Condvar::new(),
            read: AtomicBool::new(false),
            waited: AtomicBool::new(false),
            waited_us: AtomicU64::new(0),
        })
    }

    pub(super) fn size(&self) -> usize {
        self.size
    }

    /// How far the block is there. A broken attempt leaves its bytes, and the next one goes on after them.
    pub(super) fn len(&self) -> usize {
        lock(&self.state).data.len().max(self.from)
    }

    /// False until [`Arriving::begin`]; the memory of a broken attempt serves the next one.
    pub(super) fn has_memory(&self) -> bool {
        lock(&self.state).data.capacity() > 0
    }

    pub(super) fn begin(&self, mut memory: Vec<u8>) {
        memory.resize(self.from, 0);
        lock(&self.state).data = memory;
    }

    /// Adds what has arrived; false when the block has ended meanwhile (the stream was closed).
    pub(super) fn append(&self, bytes: &[u8]) -> bool {
        let mut state = lock(&self.state);
        if state.end.is_some() {
            return false;
        }
        state.data.extend_from_slice(bytes);
        self.moved.notify_all();
        true
    }

    /// Ends the block, which is all there.
    pub(super) fn complete(&self) -> Block {
        let mut state = lock(&self.state);
        let block = Arc::new(std::mem::take(&mut state.data));
        state.end = Some(Ok(block.clone()));
        self.moved.notify_all();
        block
    }

    /// Ends the block with an error, for a reader that waits too; gives its memory back.
    pub(super) fn fail(&self, error: StreamError) -> Vec<u8> {
        let mut state = lock(&self.state);
        state.end.get_or_insert(Err(error));
        self.moved.notify_all();
        std::mem::take(&mut state.data)
    }

    fn wanted(&self, offset: usize, length: usize) -> usize {
        (offset + length).min(self.size)
    }

    /// Whether a read of `length` bytes from `offset` on would not have to wait.
    pub(super) fn has(&self, offset: usize, length: usize) -> bool {
        let state = lock(&self.state);
        state.end.is_some() || state.data.len() >= self.wanted(offset, length)
    }

    /// Fills `buffer` from `offset` on as far as the block goes, waiting for the bytes.
    pub(super) fn copy(&self, offset: usize, buffer: &mut [u8]) -> Result<usize, StreamError> {
        let wanted = self.wanted(offset, buffer.len());
        let mut state = lock(&self.state);
        loop {
            match &state.end {
                Some(Ok(block)) => return Ok(copy_from(block, offset, buffer)),
                Some(Err(error)) => return Err(*error),
                None if state.data.len() >= wanted => {
                    return Ok(copy_from(&state.data, offset, buffer));
                }
                None => {
                    state = self
                        .moved
                        .wait(state)
                        .unwrap_or_else(PoisonError::into_inner);
                }
            }
        }
    }

    /// The player reads from it from now on; true for its first read.
    pub(super) fn mark_read(&self) -> bool {
        !self.read.swap(true, Ordering::AcqRel)
    }

    pub(super) fn was_read(&self) -> bool {
        self.read.load(Ordering::Acquire)
    }

    /// True for the first wait on this block: however many reads follow its arrival, the player waited for it once.
    pub(super) fn first_wait(&self) -> bool {
        !self.waited.swap(true, Ordering::Relaxed)
    }

    /// Adds a wait's time and returns the block's waits in all, in microseconds.
    pub(super) fn add_wait(&self, elapsed_us: u64) -> u64 {
        self.waited_us.fetch_add(elapsed_us, Ordering::Relaxed) + elapsed_us
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn block(size: usize) -> Arc<Arriving> {
        let block = Arriving::new(size, 0, false);
        block.begin(Vec::with_capacity(size));
        block
    }

    #[test]
    fn a_read_has_its_bytes_before_the_block_is_complete() {
        let block = block(10);
        let mut buffer = [0; 3];
        assert!(!block.has(0, 3));
        assert!(block.append(&[1, 2, 3, 4]));
        assert!(block.has(0, 3));
        assert_eq!(block.copy(0, &mut buffer), Ok(3));
        assert_eq!(buffer, [1, 2, 3]);
        assert!(!block.has(2, 3));
    }

    #[test]
    fn a_read_waits_for_all_it_asks_of_the_block() {
        let block = block(6);
        block.append(&[1, 2]);
        let reader = {
            let block = block.clone();
            std::thread::spawn(move || {
                let mut buffer = [0; 100];
                let count = block.copy(1, &mut buffer).unwrap();
                buffer[..count].to_vec()
            })
        };
        std::thread::sleep(Duration::from_millis(20));
        block.append(&[3, 4]);
        std::thread::sleep(Duration::from_millis(20));
        assert!(!reader.is_finished());
        block.append(&[5, 6]);
        // The block ends before the buffer does.
        assert_eq!(reader.join().unwrap(), [2, 3, 4, 5, 6]);
        assert_eq!(*block.complete(), [1, 2, 3, 4, 5, 6]);
        let mut last = [0; 2];
        assert_eq!(block.copy(5, &mut last), Ok(1));
        assert_eq!(last, [6, 0]);
    }

    #[test]
    fn an_end_wakes_a_waiting_read_and_stops_the_worker() {
        let block = block(6);
        block.append(&[1, 2]);
        let reader = {
            let block = block.clone();
            std::thread::spawn(move || block.copy(0, &mut [0; 6]))
        };
        assert_eq!(block.fail(StreamError::Disposed), [1, 2]);
        assert_eq!(reader.join().unwrap(), Err(StreamError::Disposed));
        assert!(!block.append(&[3]));
        // The first end stands.
        assert!(block.fail(StreamError::Network).is_empty());
        assert_eq!(block.copy(0, &mut [0; 1]), Err(StreamError::Disposed));
    }

    #[test]
    fn a_new_attempt_keeps_what_the_broken_one_brought() {
        let block = Arriving::new(4, 0, false);
        assert!(!block.has_memory());
        block.begin(Vec::with_capacity(4));
        block.append(&[1, 2]);
        assert!(block.has_memory());
        assert_eq!(block.len(), 2);
        block.append(&[3, 4]);
        assert_eq!(*block.complete(), [1, 2, 3, 4]);
    }

    #[test]
    fn a_block_fetched_from_a_place_has_what_follows_it() {
        let block = Arriving::new(6, 3, false);
        assert_eq!(block.len(), 3);
        block.begin(Vec::with_capacity(6));
        assert_eq!(block.len(), 3);
        assert!(!block.has(3, 1));
        block.append(&[4, 5]);
        assert!(block.has(3, 2));
        let mut buffer = [0; 2];
        assert_eq!(block.copy(3, &mut buffer), Ok(2));
        assert_eq!(buffer, [4, 5]);
        block.append(&[6]);
        assert_eq!(block.complete()[3..], [4, 5, 6]);
    }

    #[test]
    fn the_first_read_and_the_first_wait_are_told_apart() {
        let block = block(4);
        assert!(!block.was_read());
        assert!(block.mark_read());
        assert!(!block.mark_read());
        assert!(block.was_read());
        assert!(block.first_wait());
        assert!(!block.first_wait());
        assert_eq!(block.add_wait(30), 30);
        assert_eq!(block.add_wait(12), 42);
    }
}
