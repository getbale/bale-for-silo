use super::parse_content_range as parse;
use super::{BLOCK_SIZE, RangeStream, StreamError};
use crate::media_fault;
use crate::retry_window::Policy;
use crate::test_http::{Reply, Request, TestServer};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

const MIB: u64 = BLOCK_SIZE;

fn payload(len: usize) -> Arc<Vec<u8>> {
    Arc::new((0..len).map(|i| (i * 31 % 251) as u8).collect())
}

fn block_start(request: &Request) -> Option<u64> {
    let range = request.range.as_deref()?.strip_prefix("bytes=")?;
    let (from, to) = range.split_once('-')?;
    (!to.is_empty()).then(|| from.parse().ok())?
}

/// A block's start, how many of its ranged requests fail, and how.
type Fault = (u64, usize, fn() -> Reply);

/// A server whose ranged requests for each faulty block get its fault for the first requests;
/// everything else is answered normally.
fn server(payload: &Arc<Vec<u8>>, faults: Vec<Fault>) -> TestServer {
    let payload = payload.clone();
    let seen: Vec<_> = faults.iter().map(|_| AtomicUsize::new(0)).collect();
    TestServer::start(move |request| {
        if let Some(start) = block_start(request) {
            for ((block, failures, fault), seen) in faults.iter().zip(&seen) {
                if start == *block && seen.fetch_add(1, Ordering::SeqCst) < *failures {
                    return fault();
                }
            }
        }
        Reply::ranged(&payload, request.range.as_deref())
    })
}

fn open(server: &TestServer, policy: Policy) -> RangeStream {
    RangeStream::open_with_policy(
        format!("{}/api/v2/stream/f", server.base),
        Vec::new(),
        2,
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

#[test]
fn a_block_the_player_waits_for_rides_out_a_short_outage() {
    let _faults = media_fault::tests::exclusive();
    let data = payload(4 * MIB as usize + 123);
    let server = server(&data, vec![(MIB, 4, || Reply::status(500))]);
    let stream = open(&server, quick(2_000));
    // Failure, the immediate retry, then waits until the fifth request succeeds.
    read_block(&stream, &data, MIB).expect("the outage was ridden out");
    assert_eq!(server.count(|r| block_start(r) == Some(MIB)), 5);
}

#[test]
fn a_dropped_connection_or_a_cut_body_is_transient_too() {
    let _faults = media_fault::tests::exclusive();
    let data = payload(4 * MIB as usize);
    let server = server(
        &data,
        vec![
            (MIB, 3, || Reply::Drop),
            (3 * MIB, 3, || Reply::Cut {
                status: 206,
                headers: vec![(
                    "Content-Range".into(),
                    format!("bytes {}-{}/{}", 3 * MIB, 4 * MIB - 1, 4 * MIB),
                )],
                body: vec![0; MIB as usize],
                sent: 1000,
            }),
        ],
    );
    let stream = open(&server, quick(2_000));
    read_block(&stream, &data, MIB).expect("dropped connections");
    read_block(&stream, &data, 3 * MIB).expect("cut bodies");
}

#[test]
fn a_block_still_failing_when_the_window_is_spent_fails_the_read() {
    let _faults = media_fault::tests::exclusive();
    let data = payload(3 * MIB as usize);
    let server = server(&data, vec![(MIB, usize::MAX, || Reply::status(502))]);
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
    assert!(server.count(|r| block_start(r) == Some(MIB)) >= 4);
}

#[test]
fn a_wrong_range_or_a_final_status_fails_after_one_retry() {
    let _faults = media_fault::tests::exclusive();
    let data = payload(4 * MIB as usize);
    let wrong_range = || Reply::Full {
        status: 206,
        headers: vec![("Content-Range".into(), "bytes 7-9/10".into())],
        body: vec![0; 3],
    };
    for (fault, error) in [
        (wrong_range as fn() -> Reply, StreamError::InvalidRange),
        (|| Reply::status(403), StreamError::Status),
    ] {
        // The faulty block is read first, so no prefetch reaches it.
        let server = server(&data, vec![(MIB, usize::MAX, fault)]);
        let stream = open(&server, quick(60_000));
        assert_eq!(read_block(&stream, &data, MIB), Err(error));
        assert_eq!(server.count(|r| block_start(r) == Some(MIB)), 2);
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
            (MIB, 4, || Reply::status(500)),
            (9 * MIB, 6, || Reply::status(500)),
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
    assert!(server.count(|r| block_start(r) == Some(2 * MIB)) <= 2);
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
