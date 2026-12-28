use super::parse_content_range as parse;
use super::{BLOCK_SIZE, RangeStream, StreamError};
use crate::http::{Pool, with_agent};
use crate::media_fault;
use crate::resume_ahead::tests::{LONG, Layout, Made, make};
use crate::retry_window::Policy;
use crate::test_http::{Reply, Request, TestServer};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

mod answers;
mod cache;
mod waits;
mod without_ranges;

const MIB: u64 = BLOCK_SIZE;

fn payload(len: usize) -> Arc<Vec<u8>> {
    Arc::new((0..len).map(|i| (i * 31 % 251) as u8).collect())
}

/// Where a block request starts; a broken block's next one starts after the bytes that arrived.
fn start(request: &Request) -> Option<u64> {
    let range = request.range.as_deref()?.strip_prefix("bytes=")?;
    let (from, to) = range.split_once('-')?;
    (!to.is_empty()).then(|| from.parse().ok())?
}

/// A block, how many of its requests fail, and how.
type Fault = (u64, usize, fn(&[u8], &Request) -> Reply);

/// A server whose requests for each faulty block get its fault for the first requests; everything else is answered
/// normally.
fn server(payload: &Arc<Vec<u8>>, faults: Vec<Fault>) -> TestServer {
    let payload = payload.clone();
    let seen: Vec<_> = faults.iter().map(|_| AtomicUsize::new(0)).collect();
    TestServer::start(move |request| {
        if let Some(start) = start(request) {
            for ((block, failures, fault), seen) in faults.iter().zip(&seen) {
                if start / MIB == *block && seen.fetch_add(1, Ordering::SeqCst) < *failures {
                    return fault(&payload, request);
                }
            }
        }
        Reply::ranged(&payload, request.range.as_deref())
    })
}

/// A server that holds back the rest of some blocks after their first `sent` bytes, each until the test sends.
fn holding(payload: &Arc<Vec<u8>>, blocks: &[u64], sent: usize) -> (TestServer, Vec<Sender<()>>) {
    let starts: Vec<_> = blocks.iter().map(|block| block * MIB).collect();
    holding_from(payload, &starts, sent)
}

/// [`holding`] for the requests that start at `starts`.
fn holding_from(
    payload: &Arc<Vec<u8>>,
    starts: &[u64],
    sent: usize,
) -> (TestServer, Vec<Sender<()>>) {
    let payload = payload.clone();
    let (resume, held): (Vec<_>, Vec<_>) = starts.iter().map(|_| channel()).unzip();
    let held: Vec<(u64, Mutex<Option<Receiver<()>>>)> = starts
        .iter()
        .copied()
        .zip(held.into_iter().map(|held| Mutex::new(Some(held))))
        .collect();
    let server = TestServer::start(move |request| {
        let resume = held
            .iter()
            .find(|(from, _)| start(request) == Some(*from))
            .and_then(|(_, held)| held.lock().unwrap().take());
        match (Reply::ranged(&payload, request.range.as_deref()), resume) {
            (Reply::Full { headers, body, .. }, Some(resume)) => Reply::Held {
                headers,
                body,
                sent,
                resume,
            },
            (reply, _) => reply,
        }
    });
    (server, resume)
}

fn wait_until(what: &str, condition: impl Fn() -> bool) {
    let started = Instant::now();
    while !condition() {
        assert!(started.elapsed() < Duration::from_secs(10), "{what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// A stream of a signed-in owner that fetches `depth` blocks ahead.
fn open_ahead(server: &TestServer, depth: u32) -> RangeStream {
    let headers = vec![
        ("Authorization".into(), "Bearer one".into()),
        ("X-Profile-Id".into(), "profile".into()),
    ];
    let url = format!("{}/api/v2/stream/f", server.base);
    RangeStream::open(url, headers, depth, Duration::ZERO).expect("open")
}

fn open(server: &TestServer, policy: Policy) -> RangeStream {
    open_at(server, 0.0, policy)
}

fn open_at(server: &TestServer, seconds: f64, policy: Policy) -> RangeStream {
    RangeStream::open_with_policy(
        format!("{}/api/v2/stream/f", server.base),
        Vec::new(),
        2,
        Duration::from_secs_f64(seconds),
        policy,
    )
    .expect("open")
}

fn quick(window_ms: u64) -> Policy {
    Policy {
        window_ms,
        recovery_bytes: 2 * MIB,
        recovery_interval_ms: 40,
        backoff_ms: [20, 20, 20, 20],
    }
}

fn read_block(stream: &RangeStream, payload: &[u8], at: u64) -> Result<(), StreamError> {
    let mut buffer = vec![0; 4096];
    let count = stream.read(at, &mut buffer)?;
    assert!(count > 0);
    assert_eq!(&buffer[..count], &payload[at as usize..at as usize + count]);
    Ok(())
}

/// Reads all of a block that starts at `at`.
fn read_whole_block(stream: &RangeStream, payload: &[u8], at: u64) {
    let mut buffer = vec![0; MIB as usize];
    assert_eq!(stream.read(at, &mut buffer), Ok(MIB as usize));
    assert!(buffer == payload[at as usize..(at + MIB) as usize]);
}

#[test]
fn opening_brings_the_first_block() {
    let _faults = media_fault::tests::exclusive();
    let data = payload(4 * MIB as usize);
    let server = server(&data, Vec::new());
    let stream = open(&server, Policy::DIRECT_PLAY);
    assert_eq!(stream.length(), 4 * MIB);
    read_whole_block(&stream, &data, 0);
    assert_eq!(server.count(|r| start(r) == Some(0)), 1);
    assert_eq!(
        server.requests()[0].range.as_deref(),
        Some("bytes=0-1048575")
    );
}

#[test]
fn a_film_leaves_the_menus_connections_alone() {
    let _faults = media_fault::tests::exclusive();
    let data = payload(4 * MIB as usize);
    let server = server(&data, Vec::new());
    let menu = format!("{}/menu", server.base);
    let ask = || {
        let answer = with_agent(Pool::Menus, &menu, |agent| agent.get(&menu).call());
        answer.unwrap().into_body().read_to_vec().unwrap();
    };
    ask();
    let stream = open(&server, Policy::DIRECT_PLAY);
    for block in 0..4 {
        read_whole_block(&stream, &data, block * MIB);
    }
    ask();
    for request in server.requests() {
        let from_menus = request.target == "/menu";
        assert_eq!(request.connection == 0, from_menus, "{request:?}");
    }
}

#[test]
fn a_film_shorter_than_a_block_comes_with_the_opening() {
    let _faults = media_fault::tests::exclusive();
    let data = payload(12_345);
    let server = server(&data, Vec::new());
    let stream = open(&server, Policy::DIRECT_PLAY);
    assert_eq!(stream.length(), 12_345);
    let mut buffer = vec![0; 20_000];
    assert_eq!(stream.read(0, &mut buffer), Ok(12_345));
    assert!(buffer[..12_345] == data[..]);
    assert_eq!(server.requests().len(), 1);
}

#[test]
fn an_opening_answered_with_another_range_gives_the_length_only() {
    let _faults = media_fault::tests::exclusive();
    let data = payload(2 * MIB as usize);
    let whole = data.clone();
    let server = TestServer::start(move |request| match request.connection {
        0 => Reply::ranged(&whole, Some("bytes=0-")),
        _ => Reply::ranged(&whole, request.range.as_deref()),
    });
    let stream = open(&server, Policy::DIRECT_PLAY);
    assert_eq!(stream.length(), 2 * MIB);
    read_whole_block(&stream, &data, 0);
    assert_eq!(server.count(|r| start(r) == Some(0)), 2);
}

#[test]
fn a_read_has_its_bytes_before_the_rest_of_the_block() {
    let _faults = media_fault::tests::exclusive();
    let data = payload(4 * MIB as usize);
    // The opening's own block, and one the player jumps to.
    for block in [0, 2] {
        let (server, resume) = holding(&data, &[block], 100_000);
        let stream = Arc::new(open(&server, Policy::DIRECT_PLAY));
        let at = block * MIB;
        read_block(&stream, &data, at).expect("the first bytes");
        read_block(&stream, &data, at + 90_000).expect("what else is there");
        let waits = stream.stats().demand_waits;
        assert!(waits <= 1);
        let rest = {
            let (stream, data) = (stream.clone(), data.clone());
            std::thread::spawn(move || read_block(&stream, &data, at + 500_000))
        };
        std::thread::sleep(Duration::from_millis(50));
        assert!(!rest.is_finished());
        resume[0].send(()).unwrap();
        rest.join().unwrap().expect("the rest");
        // The player waited for this block once, in one or two parts.
        assert_eq!(stream.stats().demand_waits, 1);
        read_whole_block(&stream, &data, at);
        assert_eq!(server.count(|r| start(r) == Some(at)), 1);
    }
}

/// The player already needs other places while the rest of the first block still arrives.
#[test]
fn the_opening_takes_no_worker_from_the_player() {
    let _faults = media_fault::tests::exclusive();
    let data = payload(12 * MIB as usize);
    let (server, resume) = holding(&data, &[0, 5, 8], 10_000);
    let stream = open(&server, Policy::DIRECT_PLAY);
    let started = Instant::now();
    for block in [0, 5, 8, 11] {
        read_block(&stream, &data, block * MIB).expect("its first bytes");
    }
    // The server gives up holding them after ten seconds.
    assert!(started.elapsed() < Duration::from_secs(5));
    drop(resume);
}

#[test]
fn closing_ends_a_read_that_waits_for_the_rest_of_a_block() {
    let _faults = media_fault::tests::exclusive();
    let data = payload(4 * MIB as usize);
    let (server, resume) = holding(&data, &[0], 1000);
    let stream = Arc::new(open(&server, Policy::DIRECT_PLAY));
    let rest = {
        let stream = stream.clone();
        std::thread::spawn(move || stream.read(5000, &mut [0; 100]))
    };
    std::thread::sleep(Duration::from_millis(20));
    stream.close();
    assert_eq!(rest.join().unwrap(), Err(StreamError::Disposed));
    assert!(!stream.last_read_failed());
    drop(resume);
}

#[test]
fn a_block_the_player_waits_for_goes_before_those_fetched_ahead() {
    let _faults = media_fault::tests::exclusive();
    let data = payload(24 * MIB as usize);
    // One that still waits for a worker, and one nobody asked for.
    for sought in [10, 20] {
        let (server, resume) = holding(&data, &[1, 2, 3], 0);
        let stream = Arc::new(
            RangeStream::open_with_policy(
                format!("{}/f", server.base),
                Vec::new(),
                16,
                Duration::ZERO,
                Policy::DIRECT_PLAY,
            )
            .expect("open"),
        );
        read_block(&stream, &data, 0).expect("the head");
        wait_until("three workers wait", || server.requests().len() == 4);
        let read = {
            let (stream, data) = (stream.clone(), data.clone());
            std::thread::spawn(move || read_block(&stream, &data, sought * MIB))
        };
        wait_until("the player waits", || stream.stats().reads == 2);
        std::thread::sleep(Duration::from_millis(20));
        resume[0].send(()).unwrap();
        read.join().unwrap().expect("the block");
        assert_eq!(start(&server.requests()[4]), Some(sought * MIB));
    }
}

/// Where the requests so far start, in ascending order.
fn starts(server: &TestServer) -> Vec<u64> {
    let mut starts: Vec<_> = server.requests().iter().filter_map(start).collect();
    starts.sort_unstable();
    starts
}

/// The blocks asked for so far, in ascending order.
fn blocks(server: &TestServer) -> Vec<u64> {
    starts(server).iter().map(|at| at / MIB).collect()
}

#[test]
fn a_resumed_film_is_on_its_way_before_anything_reads_it() {
    let _faults = media_fault::tests::exclusive();
    let made = make(&LONG);
    let data = Arc::new(made.bytes);
    let server = server(&data, Vec::new());
    let stream = open_at(&server, 125.0, Policy::DIRECT_PLAY);
    let (place, end) = (made.clusters[12], made.index / MIB);
    assert_eq!(made.chapters / MIB, end);
    // The head, what follows the clusters, and the place, each from its first byte on.
    let needed = [0, place / MIB, end];
    wait_until("the three blocks", || blocks(&server) == needed);
    assert_eq!(starts(&server), [0, place, made.chapters]);
    // The demuxer reads these to open the film: nothing comes twice, and nothing it doesn't need.
    for at in [0, made.chapters, made.index, 60_000] {
        read_block(&stream, &data, at).expect("what opening the film reads");
    }
    std::thread::sleep(Duration::from_millis(50));
    assert_eq!(blocks(&server), needed);
    // From its place on the film plays.
    read_block(&stream, &data, place).expect("the place");
    let after = place / MIB;
    wait_until("the blocks after the place", || {
        blocks(&server) == [0, after, after + 1, after + 2, end]
    });
}

#[test]
fn the_first_second_at_a_resumed_place_has_the_line_to_itself() {
    let _faults = media_fault::tests::exclusive();
    let made = make(&LONG);
    let data = Arc::new(made.bytes);
    let place = made.clusters[12];
    let (server, resume) = holding_from(&data, &[place], 10_000);
    let stream = open_at(&server, 125.0, Policy::DIRECT_PLAY);
    let opening = [0, place, made.chapters];
    wait_until("the place", || starts(&server) == opening);
    read_block(&stream, &data, place).expect("its first bytes");
    std::thread::sleep(Duration::from_millis(50));
    assert_eq!(starts(&server), opening);
    resume[0].send(()).unwrap();
    wait_until("the rest of its block", || stream.shared.is_ready(place));
    read_block(&stream, &data, place).expect("the place");
    let (after, end) = (place / MIB, made.chapters / MIB);
    wait_until("the blocks after it", || {
        blocks(&server) == [0, after, after + 1, after + 2, end]
    });
}

#[test]
fn a_film_from_its_start_reads_on_from_the_first_block() {
    let _faults = media_fault::tests::exclusive();
    let made = make(&LONG);
    let data = Arc::new(made.bytes);
    let server = server(&data, Vec::new());
    let stream = open(&server, Policy::DIRECT_PLAY);
    let end = made.chapters / MIB;
    wait_until("the chapters", || blocks(&server) == [0, end]);
    // Whether this read comes before or after the look-ahead has seen the head.
    read_block(&stream, &data, 0).expect("the head");
    wait_until("the blocks after the first", || {
        blocks(&server) == [0, 1, 2, end]
    });
}

#[test]
fn a_read_before_the_head_is_understood_still_fetches_what_follows() {
    let _faults = media_fault::tests::exclusive();
    // Not Matroska, and its first bytes arrive only later.
    let data = payload(4 * MIB as usize);
    let (server, resume) = holding(&data, &[0], 4);
    let stream = open_at(&server, 125.0, Policy::DIRECT_PLAY);
    assert_eq!(stream.read(0, &mut [0; 4]), Ok(4));
    std::thread::sleep(Duration::from_millis(30));
    assert_eq!(blocks(&server), [0]);
    resume[0].send(()).unwrap();
    wait_until("the blocks after the first", || {
        blocks(&server) == [0, 1, 2]
    });
}

#[test]
fn a_place_in_the_first_block_is_read_on_from() {
    let _faults = media_fault::tests::exclusive();
    let made = make(&Layout {
        chapters: 0,
        ..LONG
    });
    let data = Arc::new(made.bytes);
    let server = server(&data, Vec::new());
    let stream = open_at(&server, 15.0, Policy::DIRECT_PLAY);
    let end = made.index / MIB;
    wait_until("the index", || blocks(&server) == [0, end]);
    // The index has to be there before the place is known.
    std::thread::sleep(Duration::from_millis(50));
    read_block(&stream, &data, made.clusters[1]).expect("the place");
    wait_until("the blocks after the place", || {
        blocks(&server) == [0, 1, 2, end]
    });
}

/// A film whose head the look-ahead has understood, from its start; the server's faults name blocks.
fn matroska(faults: Vec<Fault>) -> (Made, Arc<Vec<u8>>, TestServer, RangeStream) {
    let mut made = make(&LONG);
    let data = Arc::new(std::mem::take(&mut made.bytes));
    let server = server(&data, faults);
    let stream = open(&server, quick(2_000));
    wait_until("the chapters", || starts(&server) == [0, made.chapters]);
    (made, data, server, stream)
}

#[test]
fn a_jump_in_matroska_is_fetched_from_its_place_on() {
    let _faults = media_fault::tests::exclusive();
    let (made, data, server, stream) = matroska(Vec::new());
    let place = made.clusters[19];
    let block = place / MIB;
    assert!((300_000..700_000).contains(&(place % MIB)));
    read_block(&stream, &data, place).expect("the place");
    let expected = [
        0,
        place,
        (block + 1) * MIB,
        (block + 2) * MIB,
        made.chapters,
    ];
    wait_until("the blocks after it", || starts(&server) == expected);
    // It is read on from there, and played again without a request.
    let rest = ((block + 1) * MIB - place) as usize;
    let mut buffer = vec![0; rest];
    assert_eq!(stream.read(place, &mut buffer), Ok(rest));
    assert!(buffer == data[place as usize..][..rest]);
    read_block(&stream, &data, place).expect("the place again");
    assert_eq!(server.requests().len(), 5);
}

#[test]
fn what_lies_before_a_place_is_fetched_when_it_is_read() {
    let _faults = media_fault::tests::exclusive();
    let (made, data, server, stream) = matroska(Vec::new());
    let place = made.clusters[19];
    let block = place / MIB;
    read_block(&stream, &data, place).expect("the place");
    let before = place - 100_000;
    read_block(&stream, &data, before).expect("a little before it");
    // Now it holds the block from there on, the place too.
    let rest = ((block + 1) * MIB - before) as usize;
    let mut buffer = vec![0; rest];
    assert_eq!(stream.read(before, &mut buffer), Ok(rest));
    assert!(buffer == data[before as usize..][..rest]);
    read_block(&stream, &data, place).expect("the place again");
    // Playing on into the block needs all of it, and it is fetched ahead as if nothing were there.
    read_block(&stream, &data, (block - 1) * MIB).expect("the block before");
    wait_until("the whole block", || {
        starts(&server).contains(&(block * MIB))
    });
    read_whole_block(&stream, &data, block * MIB);
    for at in [before, place, block * MIB] {
        assert_eq!(server.count(|r| start(r) == Some(at)), 1);
    }
}

#[test]
fn a_read_before_a_place_does_not_wait_for_the_place() {
    let _faults = media_fault::tests::exclusive();
    let made = make(&LONG);
    let data = Arc::new(made.bytes);
    let place = made.clusters[19];
    let (server, resume) = holding_from(&data, &[place], 10_000);
    let stream = open(&server, Policy::DIRECT_PLAY);
    wait_until("the chapters", || starts(&server) == [0, made.chapters]);
    read_block(&stream, &data, place).expect("its first bytes");
    let before = place - 100_000;
    read_block(&stream, &data, before).expect("a little before it");
    wait_until("the block from there on", || stream.shared.is_ready(before));
    // The first fetch ends later and has less of the block.
    resume[0].send(()).unwrap();
    std::thread::sleep(Duration::from_millis(50));
    let requests = server.requests().len();
    read_block(&stream, &data, before).expect("what the second fetch brought");
    read_block(&stream, &data, place + 50_000).expect("what both brought");
    assert_eq!(server.requests().len(), requests);
}

#[test]
fn a_cut_block_that_began_at_its_place_goes_on_after_what_arrived() {
    let _faults = media_fault::tests::exclusive();
    let place = make(&LONG).clusters[19];
    let (_, data, server, stream) = matroska(vec![(place / MIB, 2, cut)]);
    read_block(&stream, &data, place).expect("the place");
    let of_the_block = |at: &u64| at / MIB == place / MIB;
    let starts: Vec<_> = starts(&server).into_iter().filter(of_the_block).collect();
    assert_eq!(starts, [place, place + 1000, place + 2000]);
}

/// Where else a demuxer reads a little before its last place, as an MP4's does between sound and picture.
#[test]
fn a_jump_in_another_container_brings_the_whole_block() {
    let _faults = media_fault::tests::exclusive();
    let data = payload(4 * MIB as usize);
    let server = server(&data, Vec::new());
    let stream = open(&server, Policy::DIRECT_PLAY);
    read_block(&stream, &data, 2 * MIB + 500_000).expect("the place");
    assert_eq!(
        blocks(&server).iter().filter(|block| **block == 2).count(),
        1
    );
    assert!(starts(&server).contains(&(2 * MIB)));
}

#[test]
fn closing_ends_a_look_ahead_whose_block_was_fetched_anew() {
    let _faults = media_fault::tests::exclusive();
    let made = make(&LONG);
    let data = Arc::new(made.bytes);
    // The index doesn't arrive, and the look-ahead waits for it.
    let (server, resume) = holding_from(&data, &[made.chapters], 100);
    let stream = open_at(&server, 125.0, Policy::DIRECT_PLAY);
    wait_until("the chapters", || starts(&server) == [0, made.chapters]);
    read_block(&stream, &data, made.chapters - 5_000).expect("the end of the clusters");
    stream.close();
    resume[0].send(()).unwrap();
    wait_until("every thread's end", || {
        Arc::strong_count(&stream.shared) == 1
    });
}

#[test]
fn closing_ends_the_look_ahead_and_the_workers() {
    let _faults = media_fault::tests::exclusive();
    let data = Arc::new(make(&LONG).bytes);
    let (server, resume) = holding(&data, &[0], 10);
    let stream = open_at(&server, 125.0, Policy::DIRECT_PLAY);
    // The stream's own, the opening's, the look-ahead's and the three workers'.
    assert_eq!(Arc::strong_count(&stream.shared), 6);
    stream.close();
    resume[0].send(()).unwrap();
    wait_until("every thread's end", || {
        Arc::strong_count(&stream.shared) == 1
    });
    assert_eq!(blocks(&server), [0]);
}

/// A block's answer that breaks after its first 1000 bytes.
fn cut(payload: &[u8], request: &Request) -> Reply {
    match Reply::ranged(payload, request.range.as_deref()) {
        Reply::Full {
            status,
            headers,
            body,
        } => Reply::Cut {
            status,
            headers,
            body,
            sent: 1000,
        },
        reply => reply,
    }
}

#[test]
fn a_block_the_player_waits_for_rides_out_a_short_outage() {
    let _faults = media_fault::tests::exclusive();
    let data = payload(4 * MIB as usize + 123);
    let server = server(&data, vec![(1, 4, |_, _| Reply::status(500))]);
    let stream = open(&server, quick(2_000));
    // Failure, the immediate retry, then waits until the fifth request succeeds.
    read_block(&stream, &data, MIB).expect("the outage was ridden out");
    assert_eq!(server.count(|r| start(r) == Some(MIB)), 5);
}

#[test]
fn a_dropped_connection_is_transient_too() {
    let _faults = media_fault::tests::exclusive();
    let data = payload(4 * MIB as usize);
    let server = server(&data, vec![(1, 3, |_, _| Reply::Drop)]);
    let stream = open(&server, quick(2_000));
    read_block(&stream, &data, MIB).expect("dropped connections");
}

#[test]
fn a_cut_block_goes_on_after_the_bytes_that_arrived() {
    let _faults = media_fault::tests::exclusive();
    let data = payload(4 * MIB as usize);
    let server = server(&data, vec![(3, 3, cut)]);
    let stream = open(&server, quick(2_000));
    read_whole_block(&stream, &data, 3 * MIB);
    let starts: Vec<_> = server.requests().iter().filter_map(start).collect();
    let expected = [0, 1000, 2000, 3000].map(|brought| 3 * MIB + brought);
    assert_eq!(starts[1..], expected);
}

#[test]
fn a_cut_opening_goes_on_where_it_broke() {
    let _faults = media_fault::tests::exclusive();
    let data = payload(2 * MIB as usize);
    let server = server(&data, vec![(0, 1, cut)]);
    let stream = open(&server, quick(2_000));
    read_whole_block(&stream, &data, 0);
    assert_eq!(server.count(|r| start(r) == Some(0)), 1);
    assert_eq!(server.count(|r| start(r) == Some(1000)), 1);
}

#[test]
fn a_block_still_failing_when_the_window_is_spent_fails_the_read() {
    let _faults = media_fault::tests::exclusive();
    let data = payload(3 * MIB as usize);
    let server = server(&data, vec![(1, usize::MAX, |_, _| Reply::status(502))]);
    let stream = open(&server, quick(200));
    let started = Instant::now();
    assert!(!stream.last_read_failed());
    assert_eq!(read_block(&stream, &data, MIB), Err(StreamError::Status));
    assert!(started.elapsed() < Duration::from_secs(5));
    // The player tells this end of reading from the end of the file; a later good read clears it.
    assert!(stream.last_read_failed());
    read_block(&stream, &data, 0).expect("block 0 still reads");
    assert!(!stream.last_read_failed());
    // The first failure, its immediate retry, and one attempt after each of the window's waits.
    assert!(server.count(|r| start(r) == Some(MIB)) >= 4);
}

#[test]
fn a_wrong_range_or_a_final_status_fails_after_one_retry() {
    let _faults = media_fault::tests::exclusive();
    let data = payload(4 * MIB as usize);
    let wrong_range = |_: &[u8], _: &Request| Reply::Full {
        status: 206,
        headers: vec![("Content-Range".into(), "bytes 7-9/10".into())],
        body: vec![0; 3],
    };
    let refused = |_: &[u8], _: &Request| Reply::status(403);
    for (fault, error) in [
        (
            wrong_range as fn(&[u8], &Request) -> Reply,
            StreamError::InvalidRange,
        ),
        (refused, StreamError::Status),
    ] {
        // The faulty block is read first, so no prefetch reaches it.
        let server = server(&data, vec![(1, usize::MAX, fault)]);
        let stream = open(&server, quick(60_000));
        assert_eq!(read_block(&stream, &data, MIB), Err(error));
        assert_eq!(server.count(|r| start(r) == Some(MIB)), 2);
    }
}

#[test]
fn a_later_outage_after_sustained_progress_gets_a_fresh_window() {
    let _faults = media_fault::tests::exclusive();
    let data = payload(12 * MIB as usize);
    // Each outage needs three or four waits of 60 ms (four when no prefetch used up one of the failures),
    // plus request time. A 500 ms window holds one outage with room for a loaded machine, and the
    // second outage starts at 800 ms, after the first window is spent, so only a fresh window can carry it.
    let server = server(
        &data,
        vec![
            (1, 4, |_, _| Reply::status(500)),
            (9, 6, |_, _| Reply::status(500)),
        ],
    );
    let policy = Policy {
        window_ms: 500,
        recovery_bytes: 2 * MIB,
        recovery_interval_ms: 40,
        backoff_ms: [60, 60, 60, 60],
    };
    let stream = open(&server, policy);
    let renewals = media_fault::RANGE_RENEWALS.load(Ordering::Relaxed);
    let started = Instant::now();
    read_block(&stream, &data, MIB).expect("first outage");
    // Sustained progress far from the first outage, then the first window is long spent.
    for block in 2..=7 {
        std::thread::sleep(Duration::from_millis(15));
        read_block(&stream, &data, block * MIB).expect("recovered");
    }
    std::thread::sleep(Duration::from_millis(800).saturating_sub(started.elapsed()));
    read_block(&stream, &data, 9 * MIB).expect("the later outage got a window of its own");
    assert!(media_fault::RANGE_RENEWALS.load(Ordering::Relaxed) > renewals);
}

#[cfg(feature = "debug-probes")]
#[test]
fn a_debug_outage_fails_requests_and_reads_until_it_ends() {
    let _faults = media_fault::tests::exclusive();
    let data = payload(3 * MIB as usize);
    let server = server(&data, Vec::new());
    let stream = open(&server, Policy::DIRECT_PLAY);
    media_fault::set(media_fault::SetArgs {
        outage_seconds: Some(1),
        ..Default::default()
    });
    let started = Instant::now();
    let result = read_block(&stream, &data, 2 * MIB);
    media_fault::set(media_fault::SetArgs {
        outage_seconds: Some(0),
        ..Default::default()
    });
    result.expect("the window outlasted a one-second outage");
    assert!(started.elapsed() >= Duration::from_millis(900));
    // No request reached the server while the outage lasted.
    assert!(server.count(|r| start(r) == Some(2 * MIB)) <= 2);
}

#[test]
fn content_ranges() {
    assert_eq!(parse(Some("bytes 0-1023/5000"), 0), Some((1023, 5000)));
    assert_eq!(parse(Some("Bytes 10-19/20"), 10), Some((19, 20)));
    assert_eq!(parse(Some("bytes 10-19/19"), 10), None); // the total must exceed the end
    assert_eq!(parse(Some("BYTES 10-19/21"), 10), Some((19, 21)));
    assert_eq!(parse(Some("bytes 5-4/10"), 5), None);
    assert_eq!(parse(Some("bytes 0-9/*"), 0), None);
    assert_eq!(parse(Some("items 0-9/10"), 0), None);
    assert_eq!(parse(Some("bytes 1-9/10"), 0), None);
    assert_eq!(parse(None, 0), None);
}
