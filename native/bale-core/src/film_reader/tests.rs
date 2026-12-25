//! A film through the engine's reader, over a server on this machine. The C# side's tests (`FilmReaderTests`) have the
//! sign-in, the errors and closing.

use super::*;
use crate::media_fault;
use crate::test_http::{Reply, TestServer};
use std::sync::Arc;

fn payload(len: usize) -> Arc<Vec<u8>> {
    Arc::new((0..len).map(|i| (i * 31 % 251) as u8).collect())
}

fn film(server: &TestServer) -> Film {
    Film {
        url: format!("{}/api/v2/stream/f", server.base),
        headers: vec![("Authorization".into(), "Bearer one".into())],
        place: Duration::ZERO,
        duration: None,
    }
}

#[test]
fn both_readers_read_the_same_film() {
    let _faults = media_fault::tests::exclusive();
    let data = payload(5 << 20);
    let served = data.clone();
    let server = TestServer::start(move |request| Reply::ranged(&served, request.range.as_deref()));
    let readers = [
        FilmReader::open(film(&server)).unwrap(),
        FilmReader::open_older(film(&server), 2).unwrap(),
    ];
    for reader in readers {
        assert!(reader.supports_ranges());
        assert_eq!(reader.length(), data.len() as u64);
        let mut buffer = vec![0; 100_000];
        for position in [0, 4 << 20, 1 << 20, (5 << 20) - 7] {
            let count = reader.read(position as u64, &mut buffer).unwrap();
            assert!(count > 0);
            assert_eq!(buffer[..count], data[position..position + count]);
        }
        assert_eq!(reader.read(data.len() as u64, &mut buffer), Ok(0));
        assert_eq!(reader.read(0, &mut []), Ok(0));
        let stats = reader.stats();
        assert!(stats.reads >= 4 && stats.block_fetches > 0 && stats.downloaded_bytes > 0);
        assert_eq!(stats.http3_bytes, 0);
        reader.close();
        assert_eq!(reader.read(0, &mut buffer), Err(StreamError::Disposed));
        assert!(!reader.set_refresher(Box::new(|_| {})));
    }
    let signed = |request: &crate::test_http::Request| {
        let sent = |(name, value): &(String, String)| {
            name.eq_ignore_ascii_case("authorization") && value == "Bearer one"
        };
        request.headers.iter().any(sent)
    };
    assert!(server.requests().iter().all(signed));
}

#[test]
fn a_server_without_ranges_is_read_from_one_body() {
    let _faults = media_fault::tests::exclusive();
    let data = payload(3 << 20);
    let served = data.clone();
    let server = TestServer::start(move |_| Reply::ok(served.to_vec()));
    let reader = FilmReader::open(film(&server)).unwrap();
    assert!(!reader.supports_ranges());
    let (mut read, mut buffer) = (0, vec![0; 100_000]);
    while read < data.len() {
        let count = reader.read(read as u64, &mut buffer).unwrap();
        assert!(count > 0);
        assert_eq!(buffer[..count], data[read..read + count]);
        read += count;
    }
}

#[cfg(feature = "debug-probes")]
#[test]
fn a_debug_outage_takes_the_line_from_open_films_until_it_ends() {
    let _faults = media_fault::tests::exclusive();
    let data = payload(80 << 20);
    let served = data.clone();
    let server = TestServer::start(move |request| Reply::ranged(&served, request.range.as_deref()));
    let reader = FilmReader::open(film(&server)).unwrap();
    let arm = |outage_seconds| {
        media_fault::set(media_fault::SetArgs {
            outage_seconds: Some(outage_seconds),
            ..Default::default()
        });
    };
    arm(1);
    let started = std::time::Instant::now();
    let (place, mut buffer) = (70 << 20, vec![0; 1000]);
    let count = reader.read(place as u64, &mut buffer).unwrap();
    assert!(started.elapsed() >= Duration::from_millis(900));
    assert_eq!(buffer[..count], data[place..place + count]);
    assert!(reader.stats().retries > 0);
    // A film that opens meanwhile has no line either, until somebody ends the outage.
    arm(60);
    let opening = std::thread::spawn({
        let film = film(&server);
        move || FilmReader::open(film).map(|reader| reader.length())
    });
    std::thread::sleep(Duration::from_millis(200));
    assert!(!opening.is_finished());
    arm(0);
    assert_eq!(opening.join().unwrap(), Ok(data.len() as u64));
}
