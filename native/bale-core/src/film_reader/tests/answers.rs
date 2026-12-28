//! The engine's reader when an answer isn't the film's bytes: the sign-in, busy and missing films, other ranges; and
//! closing it.

use super::*;
use crate::test_http::Request;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::channel;
use std::time::Instant;

const MIB: u64 = 1 << 20;
/// Longer than what is read ahead, so a place near its end is always asked for.
const FILM: usize = 60 << 20;
const PLACE: u64 = 45 * MIB;

fn first(request: &Request) -> u64 {
    let range = request.range.as_deref().unwrap_or_default();
    let from = range.strip_prefix("bytes=").unwrap_or_default();
    let from = from.split('-').next().unwrap_or_default();
    from.parse().unwrap_or(0)
}

/// The film, unless `fault` answers a request for what lies behind the first 40 MiB; it gets the number of such a request.
fn serve(
    data: &Arc<Vec<u8>>,
    fault: impl Fn(&Request, usize) -> Option<Reply> + Send + Sync + 'static,
) -> TestServer {
    let (data, asked) = (data.clone(), AtomicUsize::new(0));
    TestServer::start(move |request| {
        let fault = (first(request) >= 40 * MIB)
            .then(|| fault(request, asked.fetch_add(1, Ordering::SeqCst)))
            .flatten();
        fault.unwrap_or_else(|| Reply::ranged(&data, request.range.as_deref()))
    })
}

fn read_at(reader: &FilmReader, data: &[u8], at: u64) -> Result<(), StreamError> {
    let mut buffer = [0; 100];
    let count = reader.read(at, &mut buffer)?;
    assert!(count > 0);
    assert_eq!(buffer[..count], data[at as usize..][..count]);
    Ok(())
}

fn signed(request: &Request, bearer: &str) -> bool {
    let sent = |(name, value): &(String, String)| {
        name.eq_ignore_ascii_case("authorization") && value == bearer
    };
    request.headers.iter().any(sent)
}

#[test]
fn reads_all_over_the_film_have_its_bytes() {
    let _faults = media_fault::tests::exclusive();
    let data = payload(FILM);
    let server = serve(&data, |_, _| None);
    let reader = FilmReader::open(film(&server)).unwrap();
    let (mut place, mut buffer) = (12_345_u64, vec![0; 200_000]);
    for read in 0..150_u64 {
        // Near by, far off, and now and then across the film's end.
        place = match read % 5 {
            0..3 => place + 150_000,
            3 => place * 2_654_435_761 % FILM as u64,
            _ => FILM as u64 - 1 - read,
        }
        .min(FILM as u64 - 1);
        let size = 1 + (read * 7919 % 200_000) as usize;
        let count = reader.read(place, &mut buffer[..size]).unwrap();
        assert!(count > 0);
        assert!(buffer[..count] == data[place as usize..][..count]);
    }
    assert!(!reader.last_read_failed());
}

#[test]
fn a_rejected_sign_in_is_renewed_once_and_the_film_goes_on() {
    let _faults = media_fault::tests::exclusive();
    let data = payload(FILM);
    let server = serve(&data, |request, _| {
        (!signed(request, "Bearer two")).then(|| Reply::status(401))
    });
    let reader = Arc::new(FilmReader::open(film(&server)).unwrap());
    let (asked, asks) = channel();
    let owner = Arc::downgrade(&reader);
    assert!(reader.set_refresher(Box::new(move |generation| {
        asked.send(generation).unwrap();
        let owner = owner.clone();
        std::thread::spawn(move || {
            if let Some(reader) = owner.upgrade() {
                reader.set_headers(vec![("Authorization".into(), "Bearer two".into())]);
            }
        });
    })));
    read_at(&reader, &data, 0).unwrap();
    read_at(&reader, &data, PLACE).unwrap();
    assert_eq!(asks.try_iter().count(), 1);
    assert!(!reader.last_read_failed());
}

#[test]
fn a_sign_in_that_stays_rejected_fails_the_read() {
    let _faults = media_fault::tests::exclusive();
    let data = payload(FILM);
    let server = serve(&data, |_, _| Some(Reply::status(401)));
    let reader = Arc::new(FilmReader::open(film(&server)).unwrap());
    let owner = Arc::downgrade(&reader);
    reader.set_refresher(Box::new(move |_| {
        let owner = owner.clone();
        std::thread::spawn(move || {
            if let Some(reader) = owner.upgrade() {
                reader.set_headers(vec![("Authorization".into(), "Bearer two".into())]);
            }
        });
    }));
    let read = read_at(&reader, &data, PLACE);
    assert_eq!(read, Err(StreamError::Unauthorized));
    assert!(reader.last_read_failed());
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
        let started = Instant::now();
        assert_eq!(FilmReader::open(film(&server)).err(), Some(error));
        assert!(started.elapsed() < Duration::from_secs(2), "{status}");
    }
}

#[test]
fn a_busy_server_is_asked_again() {
    let _faults = media_fault::tests::exclusive();
    let data = payload(FILM);
    let server = serve(&data, |_, asked| {
        (asked < 2).then(|| Reply::Full {
            status: 503,
            headers: vec![("Retry-After".into(), "1".into())],
            body: Vec::new(),
        })
    });
    let reader = FilmReader::open(film(&server)).unwrap();
    read_at(&reader, &data, PLACE).unwrap();
    assert!(!reader.last_read_failed());
}

#[test]
fn another_range_than_asked_never_reaches_the_player() {
    let _faults = media_fault::tests::exclusive();
    let data = payload(FILM);
    let whole = data.clone();
    let server = serve(&data, move |request, _| {
        let from = first(request);
        let Reply::Full { body, .. } = Reply::ranged(&whole, request.range.as_deref()) else {
            return None;
        };
        let range = format!("bytes {}-{}/{FILM}", from + 1, from + body.len() as u64);
        Some(Reply::Full {
            status: 206,
            headers: vec![("Content-Range".into(), range)],
            body,
        })
    });
    let reader = FilmReader::open(film(&server)).unwrap();
    let read = read_at(&reader, &data, PLACE);
    assert_eq!(read, Err(StreamError::InvalidRange));
    assert!(reader.last_read_failed());
}

#[test]
fn closing_ends_a_read_whose_answer_does_not_come() {
    let _faults = media_fault::tests::exclusive();
    let data = payload(FILM);
    let server = serve(&data, |_, _| {
        std::thread::sleep(Duration::from_secs(5));
        Some(Reply::Drop)
    });
    let reader = Arc::new(FilmReader::open(film(&server)).unwrap());
    let read = {
        let reader = reader.clone();
        std::thread::spawn(move || reader.read(PLACE, &mut [0; 100]))
    };
    std::thread::sleep(Duration::from_millis(200));
    assert!(!read.is_finished());
    let started = Instant::now();
    reader.close();
    assert_eq!(read.join().unwrap(), Err(StreamError::Disposed));
    assert!(started.elapsed() < Duration::from_secs(2));
    assert_eq!(reader.read(0, &mut [0]), Err(StreamError::Disposed));
}
