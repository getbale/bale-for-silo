//! Answers that aren't the block asked for: other ranges, a rejected sign-in and a busy server.

use super::cache::settle;
use super::*;

/// The film, but the answers `changed` picks get another status and Content-Range.
fn with_range(
    payload: &Arc<Vec<u8>>,
    changed: fn(u64) -> bool,
    status: u16,
    range: Option<&'static str>,
) -> TestServer {
    let payload = payload.clone();
    TestServer::start(
        move |request| match Reply::ranged(&payload, request.range.as_deref()) {
            Reply::Full { body, .. } if start(request).is_some_and(changed) => Reply::Full {
                status,
                headers: Vec::from_iter(
                    range.map(|range| ("Content-Range".to_owned(), range.to_owned())),
                ),
                body,
            },
            reply => reply,
        },
    )
}

#[test]
fn a_block_with_another_range_fails_the_read_after_one_retry() {
    let _faults = media_fault::tests::exclusive();
    let data = payload(3 * MIB as usize);
    let right = "bytes 1048576-2097151/3145728";
    for (status, range) in [
        (206, None),
        (200, Some(right)),
        (206, Some("bytes 1048577-2097151/3145728")),
        (206, Some("bytes 1048576-2097150/3145728")),
        (206, Some("bytes 1048576-2097151/3145729")),
        (206, Some("items 1048576-2097151/3145728")),
    ] {
        let server = with_range(&data, |start| start == MIB, status, range);
        let stream = open_ahead(&server, 2);
        let read = stream.read(MIB, &mut [0; 100]);
        assert_eq!(read, Err(StreamError::InvalidRange), "{status} {range:?}");
        assert!(stream.last_read_failed());
        assert_eq!(stream.stats().bytes_read, 0);
        assert_eq!(server.count(|r| start(r) == Some(MIB)), 2);
    }
}

#[test]
fn an_opening_whose_length_nobody_knows_is_refused() {
    let _faults = media_fault::tests::exclusive();
    let data = payload(3 * MIB as usize);
    for range in [
        None,
        Some("bytes 1-1048575/3145728"),
        Some("items 0-1048575/3145728"),
        Some("bytes 0-1048575/*"),
    ] {
        let server = with_range(&data, |start| start == 0, 206, range);
        assert_eq!(refusal(&server), StreamError::NoLength, "{range:?}");
        assert_eq!(server.requests().len(), 1);
    }
    let server = TestServer::start(|_| Reply::Chunked {
        headers: Vec::new(),
        body: vec![0; 5000],
    });
    assert_eq!(refusal(&server), StreamError::NoLength);
    assert_eq!(server.requests().len(), 1);
}

/// Why the film doesn't open.
fn refusal(server: &TestServer) -> StreamError {
    let url = format!("{}/f", server.base);
    match RangeStream::open(url, Vec::new(), 2, Duration::ZERO) {
        Ok(_) => panic!("it opened"),
        Err(error) => error,
    }
}

#[test]
fn a_film_that_is_gone_or_wants_another_sign_in_does_not_open() {
    let _faults = media_fault::tests::exclusive();
    // Its owner renews the sign-in and opens it again.
    for (status, error) in [
        (401, StreamError::Unauthorized),
        (404, StreamError::Status),
        (410, StreamError::Status),
    ] {
        let server = TestServer::start(move |_| Reply::status(status));
        assert_eq!(refusal(&server), error);
        assert_eq!(server.requests().len(), 1);
    }
}

#[test]
fn the_films_length_is_the_ranges_total() {
    let _faults = media_fault::tests::exclusive();
    let data = payload(3 * MIB as usize);
    let server = with_range(
        &data,
        |start| start == 0,
        206,
        Some("bytes 0-1048575/3146728"),
    );
    assert_eq!(open_ahead(&server, 2).length(), 3 * MIB + 1000);
}

/// The film for whoever sends `accepted` from the block `from` on; the blocks before it are anyone's.
fn signed(payload: &Arc<Vec<u8>>, from: u64, accepted: &'static str) -> TestServer {
    let payload = payload.clone();
    TestServer::start(move |request| {
        let known = |(name, value): &(String, String)| {
            name.eq_ignore_ascii_case("authorization") && value == accepted
        };
        if start(request).is_some_and(|start| start < from * MIB)
            || request.headers.iter().any(known)
        {
            Reply::ranged(&payload, request.range.as_deref())
        } else {
            Reply::status(401)
        }
    })
}

/// A stream whose owner answers each question for another sign-in with `renewed`, and the questions.
fn renewing(server: &TestServer, renewed: &'static str) -> (Arc<RangeStream>, Receiver<u64>) {
    let stream = Arc::new(open_ahead(server, 4));
    let (asked, asks) = channel();
    let owner = Arc::downgrade(&stream);
    assert!(stream.set_refresher(Box::new(move |generation| {
        asked.send(generation).unwrap();
        let owner = owner.clone();
        std::thread::spawn(move || {
            // Long enough for the other blocks' answers to be rejected too.
            settle();
            if let Some(stream) = owner.upgrade() {
                stream.set_headers(vec![("Authorization".into(), renewed.into())]);
            }
        });
    })));
    (stream, asks)
}

#[test]
fn a_rejected_sign_in_is_renewed_once_for_all_blocks() {
    let _faults = media_fault::tests::exclusive();
    let data = payload(12 * MIB as usize);
    let server = signed(&data, 5, "Bearer two");
    let (stream, asks) = renewing(&server, "Bearer two");
    read_block(&stream, &data, 0).unwrap();
    read_block(&stream, &data, 6 * MIB).unwrap();
    wait_until("the blocks after it", || {
        (6..=10).all(|block| stream.shared.is_ready(block * MIB))
    });
    assert_eq!(asks.try_iter().collect::<Vec<_>>(), [0]);
    assert!(!stream.last_read_failed());
}

#[test]
fn a_renewed_sign_in_that_is_rejected_too_fails_the_read() {
    let _faults = media_fault::tests::exclusive();
    let data = payload(12 * MIB as usize);
    let server = signed(&data, 5, "Bearer three");
    let (stream, asks) = renewing(&server, "Bearer two");
    let read = stream.read(6 * MIB, &mut [0]);
    assert_eq!(read, Err(StreamError::Unauthorized));
    assert!(stream.last_read_failed());
    assert_eq!(asks.try_iter().next(), Some(0));
}

/// The Retry-Attempt of each request for the last block.
fn attempts(server: &TestServer, block: u64) -> Vec<Option<String>> {
    let of_block = |request: &Request| start(request) == Some(block * MIB);
    let attempt = |request: Request| {
        let mut headers = request.headers.into_iter();
        headers
            .find(|(name, _)| name.eq_ignore_ascii_case("retry-attempt"))
            .map(|(_, value)| value)
    };
    let requests = server.requests().into_iter();
    requests.filter(of_block).map(attempt).collect()
}

fn busy(status: u16, seconds: u32) -> Reply {
    Reply::Full {
        status,
        headers: vec![("Retry-After".into(), seconds.to_string())],
        body: Vec::new(),
    }
}

#[test]
fn a_busy_server_is_asked_again_when_it_says() {
    let _faults = media_fault::tests::exclusive();
    let data = payload(4 * MIB as usize);
    let (whole, asked) = (data.clone(), AtomicUsize::new(0));
    let server = TestServer::start(move |request| {
        if start(request) == Some(3 * MIB) {
            match asked.fetch_add(1, Ordering::SeqCst) {
                0 => return busy(429, 1),
                1 => return busy(503, 0),
                _ => {}
            }
        }
        Reply::ranged(&whole, request.range.as_deref())
    });
    let stream = open_ahead(&server, 2);
    let started = Instant::now();
    read_block(&stream, &data, 3 * MIB).unwrap();
    assert!(started.elapsed() >= Duration::from_millis(900));
    let expected = [None, Some("1"), Some("2")].map(|attempt| attempt.map(str::to_owned));
    assert_eq!(attempts(&server, 3), expected);
}

#[test]
fn a_server_still_busy_after_three_retries_fails_the_read() {
    let _faults = media_fault::tests::exclusive();
    let data = payload(4 * MIB as usize);
    let server = server(&data, vec![(3, usize::MAX, |_, _| busy(504, 0))]);
    let stream = open_ahead(&server, 2);
    assert_eq!(stream.read(3 * MIB, &mut [0]), Err(StreamError::Busy));
    assert_eq!(attempts(&server, 3).len(), 4);
}

#[test]
fn closing_ends_the_wait_for_a_busy_server() {
    let _faults = media_fault::tests::exclusive();
    let data = payload(4 * MIB as usize);
    let server = server(&data, vec![(3, usize::MAX, |_, _| busy(503, 60))]);
    let stream = Arc::new(open_ahead(&server, 2));
    let read = {
        let stream = stream.clone();
        std::thread::spawn(move || stream.read(3 * MIB, &mut [0]))
    };
    wait_until("its answer", || !attempts(&server, 3).is_empty());
    settle();
    assert!(!read.is_finished());
    let started = Instant::now();
    stream.close();
    assert_eq!(read.join().unwrap(), Err(StreamError::Disposed));
    assert!(started.elapsed() < Duration::from_secs(2));
}
