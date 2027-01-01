//! A playlist that HuitzilAV reads, as FFmpegInteropX takes it.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use huitzil_packet_source::types::{CANCELLED, END};

use super::read_packets;
use super::readers::{Viewer, begin, values};
use crate::api::Stop;
use crate::film_media::reader::PACKETS_FAILED;
use crate::film_media::{MediaReader, ReaderFigures};
use crate::film_order::{Cancel, Failure};
use crate::media_fault;
use crate::progressive_stream::ProgressiveStats;
use crate::range_stream::StreamError;
use crate::test_http::{Reply, Request, TestServer};

/// H.264 and AAC, two seconds.
const SEGMENT: &[u8] = include_bytes!("../../../../bale-gpu/tests/data/demux_ts/ts_h264_aac.ts");
const PLAYLIST: &str =
    "#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:2\n#EXTINF:2,\nfilm.ts\n#EXT-X-ENDLIST\n";

/// Takes no login but the one that a first refusal brings.
fn serve(segment: &'static [u8]) -> TestServer {
    TestServer::start(move |request| {
        if values(request, "authorization") != ["Bearer 1"] {
            return Reply::status(401);
        }
        let is_list = request.path().ends_with(".m3u8");
        Reply::ok(if is_list {
            PLAYLIST.into()
        } else {
            segment.into()
        })
    })
}

fn open(server: &TestServer, place: f64) -> Result<MediaReader, Failure> {
    let list = "/api/v2/playback/transcode/session/list.m3u8";
    let mut begin = begin(server, "transcode_hls", list, &Arc::new(Viewer::default()));
    begin.place = place;
    MediaReader::open_packets(&begin, &Stop::default(), &Cancel::default())
}

#[test]
fn a_playlist_comes_as_packets_until_its_end() {
    let server = serve(SEGMENT);
    let reader = open(&server, 0.0).unwrap();
    assert_eq!(reader.starts_at(), 0.0);
    // The file has one more of sound, which ends where the first picture begins.
    assert_eq!(read_packets(&reader), ([50, 94], END));
    assert!(!reader.packets_failed() && !reader.has_no_media());
    assert!(reader.landed().unwrap().steps_ms[3] < u32::MAX);
}

#[test]
fn what_is_no_film_is_refused() {
    let server = serve(&[7; 4_000]);
    assert_eq!(
        open(&server, 0.0).err(),
        Some(Failure::refused(PACKETS_FAILED))
    );
}

/// The segment has a keyframe every 0.4 s. To look for the last one would take as long as the server needs to make the
/// segment up to there.
#[test]
fn a_playlist_starts_at_the_first_keyframe_of_its_places_segment() {
    let server = serve(SEGMENT);
    let first = open(&server, 0.0).unwrap().landed().unwrap();
    let later = open(&server, 1.5).unwrap().landed().unwrap();
    assert_eq!(later.landed, first.landed);
    assert_eq!(later.starts_at, 0.0);
}

fn stats(reader: &MediaReader) -> ProgressiveStats {
    match reader.figures() {
        ReaderFigures::Forward(stats) => stats,
        ReaderFigures::File(_) => panic!("a playlist isn't a file"),
    }
}

fn is_segment(request: &Request) -> bool {
    request.path().ends_with(".ts")
}

/// Every segment as `segment` answers it, by how many came before.
fn answers(segment: impl Fn(usize) -> Reply + Send + Sync + 'static) -> TestServer {
    let asked = AtomicUsize::new(0);
    TestServer::start(move |request| {
        if is_segment(request) {
            segment(asked.fetch_add(1, Ordering::Relaxed))
        } else {
            Reply::ok(PLAYLIST.into())
        }
    })
}

#[test]
fn a_playlist_keeps_its_end_when_it_is_closed() {
    let server = answers(|_| Reply::ok(SEGMENT.into()));
    let reader = open(&server, 0.0).unwrap();
    assert!(reader.packets_may_be_the_reason());
    assert_eq!(read_packets(&reader).1, END);
    reader.close();
    let stats = stats(&reader);
    assert_eq!((stats.completed, stats.faulted), (1, 0));
    assert!(stats.downloaded_bytes >= SEGMENT.len() as u64);
    assert!(!reader.packets_may_be_the_reason());
}

#[test]
fn a_playlist_that_is_closed_early_has_no_end() {
    // Whole, it could be read to its end before it is closed.
    let server = answers(|_| Reply::Stalled {
        body: SEGMENT.into(),
        sent: SEGMENT.len() / 2,
        hold: Duration::from_secs(20),
    });
    let reader = open(&server, 0.0).unwrap();
    reader.close();
    assert_eq!(read_packets(&reader).1, CANCELLED);
    assert_eq!((stats(&reader).completed, stats(&reader).faulted), (0, 1));
    assert!(!reader.packets_failed() && !reader.packets_may_be_the_reason());
}

#[test]
fn a_segment_that_was_cut_goes_on() {
    let _faults = media_fault::tests::exclusive();
    let server = answers(|before| {
        if before > 0 {
            return Reply::ok(SEGMENT.into());
        }
        Reply::Cut {
            status: 200,
            headers: Vec::new(),
            body: SEGMENT.into(),
            sent: SEGMENT.len() / 2,
        }
    });
    let reader = open(&server, 0.0).unwrap();
    assert_eq!(read_packets(&reader), ([50, 94], END));
    assert_eq!(
        server.requests().iter().filter(|r| is_segment(r)).count(),
        2
    );
}

/// The same failure as with Bale's own reader: nobody asks for this session's playlist again.
#[test]
fn a_playlist_that_is_gone_fails_as_the_servers_answer() {
    let server = TestServer::start(|_| Reply::status(404));
    let failure = open(&server, 0.0).err();
    assert_eq!(failure, Some(Failure::of_forward(StreamError::Status)));
}

#[test]
fn only_the_servers_own_media_are_asked_for() {
    let other = TestServer::start(|_| Reply::ok(SEGMENT.into()));
    let elsewhere = format!("{}/api/v2/stream/session/film.ts", other.base);
    for segment in [elsewhere.as_str(), "/api/v2/account/film.ts"] {
        let list = PLAYLIST.replace("film.ts", segment);
        let server = TestServer::start(move |_| Reply::ok(list.clone().into()));
        let failure = open(&server, 0.0).err();
        assert_eq!(failure, Some(Failure::refused(PACKETS_FAILED)));
        assert!(!server.requests().iter().any(is_segment));
    }
    assert!(other.requests().is_empty());
}
