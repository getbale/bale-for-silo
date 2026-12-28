//! A server that ignores ranges: the whole film in one body.

use super::cache::settle;
use super::*;

/// The whole film for every request; the n-th answer ends after `cuts[n]` bytes, if there is such a one.
fn whole(payload: &Arc<Vec<u8>>, cuts: &'static [usize]) -> TestServer {
    let (payload, answers) = (payload.clone(), AtomicUsize::new(0));
    TestServer::start(move |_| {
        let body = payload.to_vec();
        match cuts.get(answers.fetch_add(1, Ordering::SeqCst)) {
            Some(&sent) => Reply::Cut {
                status: 200,
                headers: Vec::new(),
                body,
                sent,
            },
            None => Reply::ok(body),
        }
    })
}

/// Reads all of `count` bytes at `at`.
fn read_all(
    stream: &RangeStream,
    payload: &[u8],
    at: usize,
    count: usize,
) -> Result<(), StreamError> {
    let (mut read, mut buffer) = (0, vec![0; count]);
    while read < count {
        let more = stream.read((at + read) as u64, &mut buffer[read..])?;
        assert!(more > 0);
        read += more;
    }
    assert!(buffer == payload[at..at + count]);
    Ok(())
}

fn ranges(server: &TestServer) -> Vec<String> {
    let requests = server.requests();
    requests.into_iter().filter_map(|r| r.range).collect()
}

const OPENING: &str = "bytes=0-1048575";
const AGAIN: &str = "bytes=0-";

#[test]
fn the_film_is_read_from_one_body() {
    let _faults = media_fault::tests::exclusive();
    let data = payload(3 * MIB as usize);
    let server = whole(&data, &[]);
    let stream = open_ahead(&server, 2);
    assert!(!stream.supports_ranges());
    assert_eq!(stream.length(), 3 * MIB);
    read_all(&stream, &data, 0, data.len()).unwrap();
    assert_eq!(stream.read(3 * MIB, &mut [0]), Ok(0));
    settle();
    assert_eq!(ranges(&server), [OPENING]);
    assert_eq!(stream.stats().block_fetches, 0);
    stream.close();
    assert_eq!(stream.read(0, &mut [0]), Err(StreamError::Disposed));
}

#[test]
fn a_small_step_forward_is_skipped_in_the_same_body() {
    let _faults = media_fault::tests::exclusive();
    let data = payload(3 * MIB as usize);
    for step in [1, 256 * 1024] {
        let server = whole(&data, &[]);
        let stream = open_ahead(&server, 2);
        read_all(&stream, &data, 0, 1024).unwrap();
        read_all(&stream, &data, 1024 + step, 1024).unwrap();
        assert_eq!(ranges(&server), [OPENING]);
        // What was skipped came over the line, and the player never waited for a block.
        let stats = stream.stats();
        assert_eq!(stats.downloaded_bytes, 2048 + step as u64);
        assert_eq!(stats.bytes_read, 2048);
        assert_eq!((stats.demand_waits, stats.demand_wait_us), (0, 0));
    }
}

#[test]
fn a_long_step_or_one_back_opens_the_film_again() {
    let _faults = media_fault::tests::exclusive();
    let data = payload(3 * MIB as usize);
    let server = whole(&data, &[]);
    let stream = open_ahead(&server, 2);
    for at in [256 * 1024 + 1, 10] {
        read_all(&stream, &data, at, 100).unwrap();
    }
    assert_eq!(ranges(&server), [OPENING, AGAIN, AGAIN]);
}

#[test]
fn a_body_that_breaks_is_opened_again_once() {
    let _faults = media_fault::tests::exclusive();
    let data = payload(MIB as usize);
    // While it is read, and while it is skipped to the place.
    for at in [0, 32 * 1024] {
        let server = whole(&data, &[8192]);
        let stream = open_ahead(&server, 2);
        read_all(&stream, &data, at, data.len() - at).unwrap();
        assert_eq!(ranges(&server), [OPENING, AGAIN]);
    }
}

#[test]
fn a_body_that_breaks_again_fails_the_read() {
    let _faults = media_fault::tests::exclusive();
    let data = payload(MIB as usize);
    let server = whole(&data, &[8192, 0, 0]);
    let stream = open_ahead(&server, 2);
    read_all(&stream, &data, 0, 8192).unwrap();
    assert!(stream.read(8192, &mut [0; 100]).is_err());
    assert!(stream.last_read_failed());
    assert_eq!(ranges(&server), [OPENING, AGAIN]);
}

#[test]
fn a_film_that_changed_its_length_is_not_read_on() {
    let _faults = media_fault::tests::exclusive();
    let data = payload(MIB as usize);
    let (first, answers) = (data.clone(), AtomicUsize::new(0));
    let server = TestServer::start(move |_| match answers.fetch_add(1, Ordering::SeqCst) {
        0 => Reply::ok(first.to_vec()),
        _ => Reply::ok(first[1..].to_vec()),
    });
    let stream = open_ahead(&server, 2);
    read_all(&stream, &data, 1000, 100).unwrap();
    assert_eq!(stream.read(0, &mut [0]), Err(StreamError::InvalidRange));
}
