//! Readers against a server on this machine: whose login they send, and what they do when it is refused.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::json;

use super::addresses::plan;
use crate::api::Stop;
use crate::auth_client::Refresher;
use crate::film_media::header_keeper::{AsksAgain, HeaderKeeper, Kept};
use crate::film_media::{Begin, Login, Media, MediaReader, ReaderFigures};
use crate::film_order::{Cancel, Failure};
use crate::sign_in::Headers;
use crate::test_http::{Reply, Request, TestServer};

const ROUTE: &str = "/api/v2/stream/session/film";

/// A viewer whose token is renewed when it is refused.
#[derive(Default)]
pub(super) struct Viewer {
    token: Mutex<usize>,
    asked: Mutex<Vec<Option<String>>>,
    fails: Mutex<Option<Failure>>,
}

impl Login for Viewer {
    fn headers(&self, _: &Stop, rejected: Option<&str>) -> Result<Headers, Failure> {
        self.asked.lock().unwrap().push(rejected.map(str::to_owned));
        if let Some(failure) = *self.fails.lock().unwrap() {
            return Err(failure);
        }
        let mut token = self.token.lock().unwrap();
        if rejected == Some(token.to_string().as_str()) {
            *token += 1;
        }
        Ok(bearer(*token))
    }
}

fn bearer(token: usize) -> Headers {
    vec![("Authorization".into(), format!("Bearer {token}"))]
}

pub(super) fn begin(server: &TestServer, delivery: &str, url: &str, viewer: &Arc<Viewer>) -> Begin {
    let plan = plan(json!({
        "delivery": delivery,
        "stream": { "url": url, "headers": { "aUtHoRiZaTiOn": "Bearer plan", "X-Plan": "plan" } },
    }));
    Begin {
        media: Media::of(&plan, &server.base).unwrap(),
        login: viewer.clone(),
        place: 0.0,
        look_ahead: 0.0,
        older: None,
    }
}

fn open(begin: &Begin) -> Result<MediaReader, Failure> {
    MediaReader::open(begin, &Stop::default())
}

pub(super) fn values(request: &Request, name: &str) -> Vec<String> {
    let named = |(key, _): &&(String, String)| key.eq_ignore_ascii_case(name);
    let headers = request.headers.iter().filter(named);
    headers.map(|(_, value)| value.clone()).collect()
}

fn refuses_until(token: usize, body: &'static [u8]) -> TestServer {
    TestServer::start(move |request| {
        if values(request, "authorization") == [format!("Bearer {token}")] {
            Reply::ranged(body, request.range.as_deref())
        } else {
            Reply::status(401)
        }
    })
}

#[test]
fn a_file_is_opened_once_more_with_a_renewed_login() {
    let server = refuses_until(1, b"film");
    let viewer = Arc::new(Viewer::default());
    let reader = open(&begin(&server, "original_http", ROUTE, &viewer)).unwrap();
    let mut bytes = [0; 4];
    let file = reader.file().unwrap();
    assert_eq!(file.read(0, &mut bytes), Ok(4));
    assert_eq!(&bytes, b"film");
    assert_eq!(*viewer.asked.lock().unwrap(), [None, Some("0".into())]);
    for request in server.requests() {
        assert_eq!(values(&request, "x-plan"), ["plan"]);
        assert_eq!(values(&request, "authorization").len(), 1);
    }
    assert!(matches!(reader.figures(), ReaderFigures::File(_)));
    assert!(!reader.has_no_media() && !reader.last_read_failed());
    assert_eq!(reader.starts_at(), 0.0);
}

#[test]
fn a_login_that_stays_refused_is_the_networks_failure() {
    let server = refuses_until(9, b"film");
    let viewer = Arc::new(Viewer::default());
    let failure = open(&begin(&server, "original_http", ROUTE, &viewer)).err();
    assert!(failure.unwrap().is_network());
    assert_eq!(viewer.asked.lock().unwrap().len(), 2);
}

#[test]
fn nothing_is_asked_for_when_another_viewer_acts() {
    let server = refuses_until(0, b"film");
    let viewer = Arc::new(Viewer::default());
    *viewer.fails.lock().unwrap() = Some(Failure::Cancelled);
    let failure = open(&begin(&server, "original_http", ROUTE, &viewer)).err();
    assert_eq!(failure, Some(Failure::Cancelled));
    assert!(server.requests().is_empty());
}

#[test]
fn a_remux_that_refuses_its_range_says_so() {
    let server = TestServer::start(|_| Reply::status(409));
    let viewer = Arc::new(Viewer::default());
    let failure = open(&begin(&server, "server_remux_progressive", ROUTE, &viewer)).err();
    assert_eq!(failure, Some(Failure::RangeRefused));
}

#[test]
fn a_cancel_ends_the_reads_and_a_dropped_reader_is_closed() {
    let server = TestServer::start(|request| match request.path() {
        ROUTE => Reply::Stalled {
            body: vec![1; 64],
            sent: 8,
            hold: Duration::from_secs(20),
        },
        _ => Reply::ok(vec![]),
    });
    let viewer = Arc::new(Viewer::default());
    let reader = open(&begin(&server, "server_remux_progressive", ROUTE, &viewer)).unwrap();
    let cancel = Cancel::default();
    reader.stop_with(&cancel, Arc::new(AtomicBool::new(true)));
    let stream = reader.forward().unwrap().clone();
    let reads = std::thread::spawn(move || {
        let mut bytes = [0; 64];
        while stream.read(&mut bytes) > 0 {}
    });
    let began = Instant::now();
    cancel.cancel();
    reads.join().unwrap();
    assert!(began.elapsed() < Duration::from_secs(5));
    let stream = reader.forward().unwrap().clone();
    drop(reader);
    assert_eq!(stream.stats().faulted, 1);
}

#[test]
fn a_cancel_leaves_the_bytes_of_an_open_film_to_its_close() {
    let server = TestServer::start(|_| Reply::ok(vec![7; 64]));
    let viewer = Arc::new(Viewer::default());
    let reader = open(&begin(&server, "server_remux_progressive", ROUTE, &viewer)).unwrap();
    let (cancel, opens) = (Cancel::default(), Arc::new(AtomicBool::new(true)));
    reader.stop_with(&cancel, opens.clone());
    opens.store(false, Ordering::Release);
    cancel.cancel();
    assert_eq!(reader.forward().unwrap().read(&mut [0; 64]), 64);
}

fn hls_server(token: Arc<AtomicUsize>) -> TestServer {
    TestServer::start(move |request| {
        let good = format!("Bearer {}", token.load(Ordering::Acquire));
        if values(request, "authorization") != [good] {
            return Reply::status(401);
        }
        let list = "#EXTM3U\n#EXT-X-TARGETDURATION:4\n#EXTINF:4,\na.ts\n#EXTINF:4,\nb.ts\n#EXTINF:4,\nc.ts\n#EXT-X-ENDLIST\n";
        Reply::ok(match request.path() {
            path if path.ends_with(".m3u8") => list.into(),
            path => path.rsplit('/').next().unwrap().into(),
        })
    })
}

#[test]
fn an_hls_film_starts_at_a_segment_and_its_login_is_renewed_while_it_plays() {
    let token = Arc::new(AtomicUsize::new(0));
    let server = hls_server(token.clone());
    let viewer = Arc::new(Viewer::default());
    let list = "/api/v2/playback/transcode/session/list.m3u8";
    let mut begin = begin(&server, "transcode_hls", list, &viewer);
    begin.place = 5.0;
    let reader = open(&begin).unwrap();
    assert_eq!(reader.starts_at(), 4.0);
    let stream = reader.forward().unwrap();
    let mut text = Vec::new();
    let mut bytes = [0; 16];
    loop {
        let count = stream.read(&mut bytes);
        if count == 0 {
            break;
        }
        text.extend_from_slice(&bytes[..count]);
    }
    assert_eq!(text, b"b.tsc.ts");

    token.store(1, Ordering::Release);
    let reader = open(&begin).unwrap();
    assert_eq!(reader.starts_at(), 4.0);
    assert!(viewer.asked.lock().unwrap().contains(&Some("0".into())));
}

/// What a reader is told.
#[derive(Default)]
struct Told {
    headers: Mutex<Vec<Headers>>,
    refresher: Mutex<Option<Refresher>>,
}

impl AsksAgain for Told {
    fn set_headers(&self, headers: Headers) {
        self.headers.lock().unwrap().push(headers);
    }

    fn set_refresher(&self, refresher: Refresher) {
        *self.refresher.lock().unwrap() = Some(refresher);
    }
}

fn media() -> Media {
    Media::debug_file(String::new(), &plan(json!({})))
}

fn kept(told: &Arc<Told>, viewer: &Arc<Viewer>) -> Kept {
    Kept {
        reader: told.clone(),
        media: media(),
        login: viewer.clone(),
        stop: Arc::default(),
        headers: bearer(0),
        generation: 0,
    }
}

#[test]
fn a_refused_token_is_renewed_once_however_many_requests_met_it() {
    let (told, viewer) = (Arc::new(Told::default()), Arc::new(Viewer::default()));
    let mut kept = kept(&told, &viewer);
    kept.renew(0);
    kept.renew(0);
    assert_eq!(*told.headers.lock().unwrap(), [bearer(1)]);
    kept.renew(1);
    assert_eq!(*told.headers.lock().unwrap(), [bearer(1), bearer(2)]);
}

#[test]
fn a_renewal_that_fails_gives_the_old_headers_back() {
    let (told, viewer) = (Arc::new(Told::default()), Arc::new(Viewer::default()));
    *viewer.fails.lock().unwrap() = Some(Failure::Panicked);
    kept(&told, &viewer).renew(0);
    assert_eq!(*told.headers.lock().unwrap(), [bearer(0)]);
}

#[test]
fn the_check_hands_over_a_token_that_changed_and_nothing_else() {
    let (told, viewer) = (Arc::new(Told::default()), Arc::new(Viewer::default()));
    let mut kept = kept(&told, &viewer);
    kept.check();
    assert!(told.headers.lock().unwrap().is_empty());
    *viewer.token.lock().unwrap() = 3;
    kept.check();
    assert_eq!(*told.headers.lock().unwrap(), [bearer(3)]);
    *viewer.fails.lock().unwrap() = Some(Failure::Cancelled);
    kept.check();
    assert_eq!(told.headers.lock().unwrap().len(), 1);
}

#[test]
fn a_keeper_answers_its_reader_until_it_is_dropped() {
    let (told, viewer) = (Arc::new(Told::default()), Arc::new(Viewer::default()));
    let keeper = HeaderKeeper::start(told.clone(), media(), viewer, bearer(0)).unwrap();
    let ask = |generation| told.refresher.lock().unwrap().as_ref().unwrap()(generation);
    ask(0);
    let until = Instant::now() + Duration::from_secs(5);
    while told.headers.lock().unwrap().is_empty() {
        assert!(Instant::now() < until, "nobody answered");
        std::thread::sleep(Duration::from_millis(5));
    }
    drop(keeper);
    ask(1);
    std::thread::sleep(Duration::from_millis(50));
    assert_eq!(told.headers.lock().unwrap().len(), 1);
}
