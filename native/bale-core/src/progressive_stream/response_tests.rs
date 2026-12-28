//! One response over a server on this machine: what is asked for, what is accepted, and how it ends.

use super::*;
use crate::media_fault;
use crate::test_http::{Reply, TestServer};
use std::sync::atomic::AtomicUsize;

fn payload(len: usize) -> Vec<u8> {
    (0..len).map(|i| (i * 17 % 253) as u8).collect()
}

fn address(server: &TestServer) -> String {
    format!("{}/api/v2/stream/s?remux_range=refuse", server.base)
}

fn open(server: &TestServer) -> Result<ProgressiveStream, StreamError> {
    let headers = [("Authorization".to_owned(), "Bearer one".to_owned())];
    ProgressiveStream::open(&address(server), &headers)
}

/// Reads to the end of the data, in reads of all sizes.
fn read_all(stream: &ProgressiveStream) -> Vec<u8> {
    let (mut read, mut buffer) = (Vec::new(), vec![0; 100_003]);
    for size in (1..).map(|n: usize| 1 + n * 7919 % 100_003) {
        let count = stream.read(&mut buffer[..size]);
        if count == 0 {
            break;
        }
        read.extend_from_slice(&buffer[..count]);
    }
    read
}

#[test]
fn the_whole_response_is_read_without_asking_for_a_range() {
    let _faults = media_fault::tests::exclusive();
    let data = payload(3 * 1024 * 1024 + 777);
    let served = data.clone();
    let server = TestServer::start(move |_| Reply::ok(served.clone()));
    let stream = open(&server).unwrap();
    assert!(read_all(&stream) == data);
    let stats = stream.stats();
    assert_eq!((stats.completed, stats.faulted), (1, 0));
    let length = data.len() as u64;
    assert_eq!((stats.downloaded_bytes, stats.position), (length, length));
    assert_eq!(stats.buffered_bytes, 0);
    let requests = server.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].range, None);
    assert_eq!(requests[0].target, "/api/v2/stream/s?remux_range=refuse");
    let signed = |(name, value): &(String, String)| {
        name.eq_ignore_ascii_case("authorization") && value == "Bearer one"
    };
    assert!(requests[0].headers.iter().any(signed));
}

#[test]
fn a_response_that_breaks_ends_the_data_as_a_fault() {
    let _faults = media_fault::tests::exclusive();
    let data = payload(1_000_000);
    let body = data.clone();
    let server = TestServer::start(move |_| Reply::Cut {
        status: 200,
        headers: Vec::new(),
        body: body.clone(),
        sent: 500_000,
    });
    let stream = open(&server).unwrap();
    assert!(read_all(&stream) == data[..500_000]);
    assert_eq!((stream.stats().completed, stream.stats().faulted), (0, 1));
    // FFmpeg reads on at the end: nothing more comes, and nobody asks again.
    assert_eq!(stream.read(&mut [0; 16]), 0);
    assert_eq!(server.requests().len(), 1);
}

#[test]
fn only_a_whole_answer_is_accepted() {
    let _faults = media_fault::tests::exclusive();
    for (status, error) in [
        (409, StreamError::RangeRefused),
        (206, StreamError::InvalidRange),
        (401, StreamError::Unauthorized),
        (410, StreamError::Status),
        (500, StreamError::Status),
    ] {
        let server = TestServer::start(move |_| Reply::status(status));
        assert_eq!(open(&server).err(), Some(error), "{status}");
        assert_eq!(server.requests().len(), 1);
    }
}

#[test]
fn a_busy_server_is_asked_again() {
    let _faults = media_fault::tests::exclusive();
    let answers = AtomicUsize::new(0);
    let server = TestServer::start(move |_| match answers.fetch_add(1, Ordering::SeqCst) {
        0 => Reply::Full {
            status: 503,
            headers: vec![("Retry-After".into(), "0".into())],
            body: Vec::new(),
        },
        _ => Reply::ok(b"film".to_vec()),
    });
    assert_eq!(read_all(&open(&server).unwrap()), b"film");
    let retries = |request: crate::test_http::Request| {
        let mut headers = request.headers.into_iter();
        headers
            .find(|(name, _)| name.eq_ignore_ascii_case("retry-attempt"))
            .map(|(_, value)| value)
    };
    let attempts: Vec<_> = server.requests().into_iter().map(retries).collect();
    assert_eq!(attempts, [None, Some("1".into())]);
}

#[test]
fn closing_ends_a_waiting_read_as_a_fault() {
    let _faults = media_fault::tests::exclusive();
    let server = TestServer::start(|_| Reply::Stalled {
        body: vec![7; 100_000],
        sent: 1000,
        hold: Duration::from_secs(5),
    });
    let stream = Arc::new(open(&server).unwrap());
    let mut read = 0;
    while read < 1000 {
        read += stream.read(&mut [0; 4096]);
    }
    let waiting = {
        let stream = stream.clone();
        std::thread::spawn(move || stream.read(&mut [0; 4096]))
    };
    std::thread::sleep(Duration::from_millis(100));
    assert!(!waiting.is_finished());
    let started = Instant::now();
    stream.close();
    assert_eq!(waiting.join().unwrap(), 0);
    assert!(started.elapsed() < Duration::from_secs(2));
    assert_eq!((stream.stats().completed, stream.stats().faulted), (0, 1));
    assert_eq!(stream.read(&mut [0; 16]), 0);
    stream.close();
    assert_eq!(stream.stats().faulted, 1);
}

#[test]
fn closing_after_the_end_leaves_it_a_clean_one() {
    let _faults = media_fault::tests::exclusive();
    let server = TestServer::start(|_| Reply::ok(b"film".to_vec()));
    let stream = open(&server).unwrap();
    assert_eq!(read_all(&stream), b"film");
    stream.close();
    assert_eq!((stream.stats().completed, stream.stats().faulted), (1, 0));
}

#[test]
fn reading_ahead_stops_at_sixteen_mebibytes() {
    let _faults = media_fault::tests::exclusive();
    let data = payload(24 * 1024 * 1024);
    let served = data.clone();
    let server = TestServer::start(move |_| Reply::ok(served.clone()));
    let stream = open(&server).unwrap();
    let chunks = || lock(&stream.shared.queue).chunks.len();
    let started = Instant::now();
    while chunks() < BUFFER_CHUNKS {
        assert!(started.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(5));
    }
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(chunks(), BUFFER_CHUNKS);
    let stats = stream.stats();
    let limit = (BUFFER_CHUNKS * CHUNK_SIZE) as u64;
    assert!(stats.buffered_bytes <= limit);
    // One more piece may wait in the pump's hands.
    assert!(stats.downloaded_bytes - stats.buffered_bytes <= CHUNK_SIZE as u64);
    assert_eq!(stats.completed, 0);
    // The body goes on where it stood.
    assert!(read_all(&stream) == data);
    assert_eq!(stream.stats().completed, 1);
}

#[test]
fn a_connection_made_ahead_serves_the_next_open() {
    let _faults = media_fault::tests::exclusive();
    let server = TestServer::start(|_| Reply::ok(b"film".to_vec()));
    let health = format!("{}/api/v2/health", server.base);
    crate::http::warm(health.clone());
    let started = Instant::now();
    while crate::http::warming(&health) != 0 {
        assert!(started.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(read_all(&open(&server).unwrap()), b"film");
    let connections: Vec<_> = server.requests().iter().map(|r| r.connection).collect();
    assert_eq!(connections, [0, 0]);
}
