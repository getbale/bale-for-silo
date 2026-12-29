//! Which blocks are asked for and kept: every one once, a few of them ahead, the last 32 of them.

use super::*;
use std::sync::Condvar;

/// Holds the answers to some blocks back until the test lets them go, and counts how many wait at once.
#[derive(Default)]
pub(super) struct Gate {
    state: Mutex<Waiting>,
    changed: Condvar,
}

#[derive(Default)]
struct Waiting {
    now: usize,
    most: usize,
    released: bool,
}

impl Gate {
    fn pass(&self) {
        let mut state = self.state.lock().unwrap();
        state.now += 1;
        state.most = state.most.max(state.now);
        let limit = Duration::from_secs(10);
        let held = |state: &mut Waiting| !state.released;
        state = self
            .changed
            .wait_timeout_while(state, limit, held)
            .unwrap()
            .0;
        state.now -= 1;
    }

    pub(super) fn held(&self) -> usize {
        self.state.lock().unwrap().now
    }

    pub(super) fn release(&self) {
        self.state.lock().unwrap().released = true;
        self.changed.notify_all();
    }

    fn most(&self) -> usize {
        self.state.lock().unwrap().most
    }
}

/// A server that answers the blocks from `first` on only once the gate is released.
pub(super) fn gated(payload: &Arc<Vec<u8>>, first: u64) -> (TestServer, Arc<Gate>) {
    let (payload, gate) = (payload.clone(), Arc::<Gate>::default());
    let held = gate.clone();
    let server = TestServer::start(move |request| {
        if start(request).is_some_and(|start| start / MIB >= first) {
            held.pass();
        }
        Reply::ranged(&payload, request.range.as_deref())
    });
    (server, gate)
}

/// Long enough for a request nobody should have sent to arrive.
pub(super) fn settle() {
    std::thread::sleep(Duration::from_millis(60));
}

#[test]
fn reading_on_asks_for_each_block_once_with_the_owners_headers() {
    let _faults = media_fault::tests::exclusive();
    let data = payload(2 * MIB as usize + 123);
    let server = server(&data, Vec::new());
    let stream = open_ahead(&server, 2);
    let (mut read, mut buffer) = (Vec::new(), vec![0; 81_920]);
    loop {
        let count = stream.read(read.len() as u64, &mut buffer).unwrap();
        if count == 0 {
            break;
        }
        read.extend_from_slice(&buffer[..count]);
    }
    assert!(read == data[..]);
    let mut requests = server.requests();
    requests.sort_by_key(start);
    let ranges: Vec<_> = requests.iter().filter_map(|r| r.range.as_deref()).collect();
    assert_eq!(
        ranges,
        [
            "bytes=0-1048575",
            "bytes=1048576-2097151",
            "bytes=2097152-2097274"
        ]
    );
    for request in &requests {
        for (name, value) in [("authorization", "Bearer one"), ("x-profile-id", "profile")] {
            let sent = |(sent, with): &(String, String)| {
                sent.eq_ignore_ascii_case(name) && with.as_str() == value
            };
            assert!(request.headers.iter().any(sent), "{name}");
        }
    }
    let stats = stream.stats();
    assert_eq!(
        (stats.block_fetches, stats.bytes_read, stats.retries),
        (3, data.len() as u64, 0)
    );
    // One read takes what several blocks have, up to the film's end.
    // A block's last bytes can be read just before all of it is kept.
    wait_until("all blocks", || {
        [0, MIB, 2 * MIB]
            .into_iter()
            .all(|at| stream.shared.is_ready(at))
    });
    let mut across = vec![0; MIB as usize + 200];
    let from = MIB - 17;
    assert_eq!(stream.read(from, &mut across), Ok(MIB as usize + 140));
    assert!(across[..MIB as usize + 140] == data[from as usize..]);
    assert_eq!(server.requests().len(), 3);
}

/// A connection per block would pay a new handshake and slow start each time: on the console that made a film's blocks
/// ten times slower.
#[test]
fn a_films_blocks_share_a_connection_per_worker() {
    let _faults = media_fault::tests::exclusive();
    let data = payload(10 * MIB as usize);
    let server = server(&data, Vec::new());
    let stream = open_ahead(&server, 2);
    for block in 0..10 {
        read_whole_block(&stream, &data, block * MIB);
    }
    assert_eq!(stream.stats().block_fetches, 10);
    let connections: std::collections::BTreeSet<_> =
        server.requests().iter().map(|r| r.connection).collect();
    assert!(connections.len() <= 3, "{connections:?}");
}

#[test]
fn what_is_kept_counts_as_read_but_not_as_downloaded() {
    let _faults = media_fault::tests::exclusive();
    let data = payload(MIB as usize);
    let server = server(&data, Vec::new());
    let stream = open_ahead(&server, 2);
    read_whole_block(&stream, &data, 0);
    wait_until("the end of the download", || stream.shared.is_ready(0));
    let first = stream.stats();
    assert_eq!(first.downloaded_bytes, MIB);
    assert!(first.download_us > 0);
    assert_eq!(stream.read(0, &mut [0; 100]), Ok(100));
    let second = stream.stats();
    assert_eq!(second.downloaded_bytes, MIB);
    assert_eq!(second.download_us, first.download_us);
    assert_eq!(second.bytes_read, MIB + 100);
    assert_eq!(second.smallest_read, 100);
}

#[test]
fn reads_far_apart_in_turn_fetch_no_block_again() {
    let _faults = media_fault::tests::exclusive();
    let data = payload(14 * MIB as usize);
    let server = server(&data, Vec::new());
    let stream = open_ahead(&server, 2);
    for read in 0..40 {
        let at = if read % 2 == 0 { 37 } else { 10 * MIB + 73 };
        read_block(&stream, &data, at).unwrap();
    }
    wait_until("both places and what follows them", || {
        blocks(&server) == [0, 1, 2, 10, 11, 12]
    });
    let stats = stream.stats();
    assert_eq!((stats.reads, stats.smallest_read), (40, 4096));
    // The far place's first read waits, and the film's first may.
    assert!((38..=39).contains(&stats.cache_hits), "{stats:?}");
}

#[test]
fn a_jump_asks_for_nothing_but_its_block() {
    let _faults = media_fault::tests::exclusive();
    let data = payload(3 * MIB as usize);
    let server = server(&data, Vec::new());
    let stream = open_ahead(&server, 2);
    settle();
    assert_eq!(blocks(&server), [0]);
    read_block(&stream, &data, 2 * MIB + 17).unwrap();
    settle();
    let ranges: Vec<_> = server.requests().into_iter().map(|r| r.range).collect();
    let asked = ["bytes=0-1048575", "bytes=2097152-3145727"].map(|range| Some(range.to_owned()));
    assert_eq!(ranges, asked);
}

#[test]
fn empty_reads_and_reads_behind_the_end_ask_for_nothing() {
    let _faults = media_fault::tests::exclusive();
    let data = payload(3 * MIB as usize);
    let server = server(&data, Vec::new());
    let stream = open_ahead(&server, 2);
    assert_eq!(stream.read(3 * MIB, &mut [0]), Ok(0));
    assert_eq!(stream.read(3 * MIB + 1, &mut [0]), Ok(0));
    assert_eq!(stream.read(MIB, &mut []), Ok(0));
    settle();
    assert_eq!(blocks(&server), [0]);
    assert_eq!(stream.stats().reads, 0);
}

#[test]
fn blocks_fetched_ahead_are_there_when_the_player_comes() {
    let _faults = media_fault::tests::exclusive();
    let data = payload(3 * MIB as usize);
    let server = server(&data, Vec::new());
    let stream = open_ahead(&server, 2);
    read_block(&stream, &data, 0).unwrap();
    wait_until("both blocks", || {
        [MIB, 2 * MIB]
            .into_iter()
            .all(|at| stream.shared.is_ready(at))
    });
    let waits = stream.stats().demand_waits;
    read_block(&stream, &data, MIB).unwrap();
    read_block(&stream, &data, 2 * MIB).unwrap();
    let stats = stream.stats();
    assert_eq!((stats.prefetch_hits, stats.demand_waits), (2, waits));
    assert_eq!(stats.downloaded_bytes, 3 * MIB);
    assert_eq!(server.requests().len(), 3);
}

#[test]
fn as_many_blocks_as_asked_come_ahead_three_at_a_time() {
    let _faults = media_fault::tests::exclusive();
    let data = payload(20 * MIB as usize);
    // Fewer than two and more than sixteen are never fetched ahead.
    for (asked, depth) in [(0, 2), (2, 2), (4, 4), (16, 16), (17, 16)] {
        let (server, gate) = gated(&data, 1);
        let stream = open_ahead(&server, asked);
        read_block(&stream, &data, 0).unwrap();
        let at_once = depth.min(3);
        wait_until("the first of them", || gate.held() as u64 == at_once);
        settle();
        assert_eq!(blocks(&server), Vec::from_iter(0..=at_once));
        gate.release();
        wait_until("all of them", || blocks(&server).len() as u64 == depth + 1);
        settle();
        assert_eq!(blocks(&server), Vec::from_iter(0..=depth));
        assert_eq!(gate.most() as u64, at_once);
    }
}

#[test]
fn closing_starts_none_of_the_fetches_still_waiting() {
    let _faults = media_fault::tests::exclusive();
    let data = payload(20 * MIB as usize);
    let (server, gate) = gated(&data, 1);
    let stream = Arc::new(open_ahead(&server, 4));
    read_block(&stream, &data, 0).unwrap();
    wait_until("three fetches", || gate.held() == 3);
    let read = {
        let stream = stream.clone();
        std::thread::spawn(move || stream.read(MIB, &mut [0; 100]))
    };
    wait_until("the read", || stream.stats().reads == 2);
    stream.close();
    assert_eq!(read.join().unwrap(), Err(StreamError::Disposed));
    gate.release();
    wait_until("every thread's end", || {
        Arc::strong_count(&stream.shared) == 1
    });
    assert_eq!(blocks(&server), [0, 1, 2, 3]);
    // Closing twice is fine, and a closed stream reads nothing, not even what it had.
    stream.close();
    assert_eq!(stream.read(0, &mut [0]), Err(StreamError::Disposed));
    assert!(!stream.last_read_failed());
}

#[test]
fn the_blocks_read_longest_ago_leave_after_thirty_two() {
    let _faults = media_fault::tests::exclusive();
    let data = payload(40 * MIB as usize);
    let server = server(&data, Vec::new());
    let stream = open_ahead(&server, 2);
    for block in 0..=34 {
        read_block(&stream, &data, block * MIB).unwrap();
        wait_until("the block and the two after it", || {
            (block..=block + 2).all(|block| stream.shared.is_ready(block * MIB))
        });
        if block == 20 {
            // Read again, so blocks 1 to 5 are older and go first.
            read_block(&stream, &data, 0).unwrap();
        }
    }
    // Blocks 0 to 36 have come: five more than are kept.
    let asked = |block: u64| server.count(|r| start(r) == Some(block * MIB));
    read_block(&stream, &data, 0).unwrap();
    read_block(&stream, &data, 34 * MIB).unwrap();
    assert_eq!((asked(0), asked(34)), (1, 1));
    read_block(&stream, &data, MIB).unwrap();
    assert_eq!(asked(1), 2);
}

#[test]
fn memory_of_blocks_that_left_is_used_again() {
    let _faults = media_fault::tests::exclusive();
    // The last block is shorter than the memory it gets.
    let data = payload(40 * MIB as usize + 321);
    for depth in [2, 16] {
        let server = server(&data, Vec::new());
        let stream = open_ahead(&server, depth);
        for block in (0..40).chain(0..40) {
            read_whole_block(&stream, &data, block * MIB);
        }
        // The 32 kept, those on their way and the few that wait to be used again.
        let stats = stream.stats();
        assert!(
            stats.block_allocations <= u64::from(32 + depth + 4),
            "{stats:?}"
        );
        assert!(stats.block_reuses > 0);
        let mut end = vec![0; MIB as usize];
        assert_eq!(stream.read(40 * MIB, &mut end), Ok(321));
        assert!(end[..321] == data[40 * MIB as usize..]);
    }
}
