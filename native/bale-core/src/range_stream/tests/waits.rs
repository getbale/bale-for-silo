//! What counts as the player waiting for a block.

use super::cache::{gated, settle};
use super::*;

/// Reads a byte in a thread of its own.
fn reading(
    stream: &Arc<RangeStream>,
    at: u64,
) -> std::thread::JoinHandle<Result<usize, StreamError>> {
    let stream = stream.clone();
    std::thread::spawn(move || stream.read(at, &mut [0]))
}

#[test]
fn a_wait_counts_at_once_and_is_timed_when_it_ends() {
    let _faults = media_fault::tests::exclusive();
    let data = payload(MIB as usize + 32_768);
    let (server, gate) = gated(&data, 1);
    let stream = Arc::new(open_ahead(&server, 2));
    let waited = || {
        let stats = stream.stats();
        (
            stats.demand_waits,
            stats.demand_wait_us,
            stats.max_demand_wait_us,
        )
    };
    assert_eq!(waited(), (0, 0, 0));
    let read = reading(&stream, MIB);
    wait_until("the wait", || waited().0 == 1);
    assert_eq!(waited(), (1, 0, 0));
    settle();
    gate.release();
    assert_eq!(read.join().unwrap(), Ok(1));
    wait_until("the block", || stream.shared.is_ready(MIB));
    let (_, total, longest) = waited();
    assert!(total >= 50_000);
    assert_eq!(total, longest);
    // What is there, nothing at all and the end of the film take no wait.
    read_block(&stream, &data, MIB).unwrap();
    assert_eq!(stream.read(MIB, &mut []), Ok(0));
    assert_eq!(stream.read(stream.length(), &mut [0]), Ok(0));
    assert_eq!(waited(), (1, total, longest));
}

#[test]
fn a_block_still_on_its_way_is_waited_for_not_asked_for_again() {
    let _faults = media_fault::tests::exclusive();
    let data = payload(3 * MIB as usize);
    let (server, gate) = gated(&data, 2);
    let stream = Arc::new(open_ahead(&server, 2));
    assert_eq!(reading(&stream, MIB).join().unwrap(), Ok(1));
    wait_until("the block after it", || gate.held() == 1);
    let before = stream.stats();
    let read = reading(&stream, 2 * MIB);
    wait_until("the wait", || {
        stream.stats().demand_waits == before.demand_waits + 1
    });
    settle();
    gate.release();
    assert_eq!(read.join().unwrap(), Ok(1));
    let after = stream.stats();
    assert_eq!(server.count(|r| start(r) == Some(2 * MIB)), 1);
    // It came ahead, but not in time.
    assert_eq!(after.prefetch_hits, 0);
    assert!(after.demand_wait_us >= before.demand_wait_us + 50_000);
    assert!(after.max_demand_wait_us <= after.demand_wait_us);
}

#[test]
fn a_wait_lasts_over_a_failed_fetch_ahead_and_those_after_it() {
    let _faults = media_fault::tests::exclusive();
    let data = payload(3 * MIB as usize);
    let (whole, failures) = (data.clone(), AtomicUsize::new(0));
    let (release, held) = channel::<()>();
    let held = Mutex::new(held);
    let server = TestServer::start(move |request| {
        if start(request) == Some(MIB) {
            match failures.fetch_add(1, Ordering::SeqCst) {
                0 => {
                    let _ = held.lock().unwrap().recv_timeout(Duration::from_secs(10));
                    return Reply::status(500);
                }
                1 => return Reply::status(500),
                _ => {}
            }
        }
        Reply::ranged(&whole, request.range.as_deref())
    });
    let stream = Arc::new(open_ahead(&server, 2));
    read_block(&stream, &data, 0).unwrap();
    let asked = || server.count(|r| start(r) == Some(MIB));
    wait_until("the fetch ahead", || asked() == 1);
    let waits = stream.stats().demand_waits;
    let read = reading(&stream, MIB);
    wait_until("the wait", || stream.stats().demand_waits == waits + 1);
    release.send(()).unwrap();
    assert_eq!(read.join().unwrap(), Ok(1));
    // The one ahead, the player's own and its retry at once: still one wait.
    assert_eq!(asked(), 3);
    assert_eq!(stream.stats().demand_waits, waits + 1);
}

#[test]
fn a_failed_fetch_ahead_is_left_until_the_player_comes() {
    let _faults = media_fault::tests::exclusive();
    let data = payload(3 * MIB as usize);
    let server = server(&data, vec![(1, 2, |_, _| Reply::status(500))]);
    let stream = open_ahead(&server, 2);
    read_block(&stream, &data, 0).unwrap();
    wait_until("the block after it", || stream.shared.is_ready(2 * MIB));
    settle();
    let asked = || server.count(|r| start(r) == Some(MIB));
    assert_eq!(asked(), 1);
    assert!(!stream.last_read_failed());
    // The player's fetch fails once more and is sent again at once.
    read_block(&stream, &data, MIB).unwrap();
    assert_eq!(asked(), 3);
}
