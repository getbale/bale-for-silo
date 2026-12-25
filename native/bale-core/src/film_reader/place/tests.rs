use super::*;
use crate::resume_ahead::tests::{LONG, Layout, make};
use crate::test_http::{Reply, TestServer};
use huitzil_transport_http::{HttpClient, HttpClientConfig, HttpConfig};

/// A film that is open and read only a little ahead.
fn open(server: &TestServer) -> (Arc<SharedReader>, u64) {
    let mut settings = HttpConfig::new(format!("{}/f", server.base));
    settings.own_connections = true;
    settings.stream_buffer = 256 << 10;
    let client = HttpClient::new(&HttpClientConfig::default()).unwrap();
    let reader = Arc::new(SharedReader::new(&client, settings));
    let length = reader.open().unwrap();
    (reader, length)
}

fn serve(film: Vec<u8>) -> TestServer {
    TestServer::start(move |request| Reply::ranged(&film, request.range.as_deref()))
}

fn comes(reader: &SharedReader, offset: u64, within: Duration) -> bool {
    let started = Instant::now();
    while started.elapsed() < within {
        if reader.resident(offset, 64 << 10) {
            return true;
        }
        std::thread::sleep(LOOK);
    }
    false
}

#[test]
fn the_place_of_a_resumed_film_comes_before_anyone_reads() {
    let made = make(&LONG);
    let server = serve(made.bytes);
    let (reader, length) = open(&server);
    announce(&reader, length, Duration::from_secs(125));
    assert!(comes(&reader, made.clusters[12], Duration::from_secs(10)));
    // The demuxer then finds the index there too.
    assert!(reader.resident(made.index, 1024));
}

#[test]
fn at_a_films_start_what_lies_behind_the_film_is_announced_and_no_place() {
    // They start further from the end than what the engine reads there by itself.
    let made = make(&Layout {
        chapters: 2_000_000,
        ..LONG
    });
    let server = serve(made.bytes);
    let (reader, length) = open(&server);
    announce(&reader, length, Duration::ZERO);
    let until = Instant::now() + Duration::from_secs(10);
    // The demuxer goes there before it opens a film.
    while !reader.resident(made.chapters, 1024) {
        assert!(Instant::now() < until, "the chapters never came");
        std::thread::sleep(LOOK);
    }
    assert!(!comes(
        &reader,
        made.clusters[12],
        Duration::from_millis(300)
    ));
}

#[test]
fn a_film_that_is_closed_ends_the_search() {
    // The head names an index that never comes.
    let made = make(&Layout {
        chapters: 2_000_000,
        ..LONG
    });
    let (film, clusters) = (made.bytes, made.clusters[1]);
    let server = TestServer::start(move |request| {
        let reply = Reply::ranged(&film, request.range.as_deref());
        match &reply {
            Reply::Full { headers, .. } if !headers[0].1.starts_with("bytes 0-") => {
                std::thread::sleep(Duration::from_secs(20));
                reply
            }
            _ => reply,
        }
    });
    let (reader, length) = open(&server);
    let opening = Opening {
        reader: Arc::downgrade(&reader),
        length,
        until: Instant::now() + PATIENCE,
    };
    let search = std::thread::spawn(move || {
        let started = Instant::now();
        assert!(!opening.comes(clusters + (2 << 20), 1024));
        started.elapsed()
    });
    std::thread::sleep(Duration::from_millis(100));
    reader.close();
    assert!(search.join().unwrap() < Duration::from_secs(2));
}
