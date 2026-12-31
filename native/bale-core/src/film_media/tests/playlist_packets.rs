//! A playlist that HuitzilAV reads through Bale's own requests, as FFmpegInteropX takes it.

use std::sync::Arc;
use std::time::{Duration, Instant};

use huitzil_packet_source::types::END;

use super::read_packets;
use super::readers::{Viewer, begin, values};
use crate::api::Stop;
use crate::film_media::MediaReader;
use crate::film_media::reader::PACKETS_FAILED;
use crate::film_order::{Cancel, Failure};
use crate::test_http::{Reply, TestServer};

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

/// Without this the second connection took the first one's place, and the playlist waited for a new one.
#[test]
fn the_playlist_comes_on_the_connection_that_waits() {
    let server = TestServer::start(|request| {
        if !request.path().ends_with(".m3u8") {
            return Reply::ok(SEGMENT.into());
        }
        std::thread::sleep(Duration::from_millis(300));
        Reply::ok(PLAYLIST.into())
    });
    let health = format!("{}/api/v1/health", server.base);
    let settle = || {
        let began = Instant::now();
        while crate::http::warming(&health) != 0 {
            assert!(began.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    crate::http::warm(health.clone());
    settle();
    open(&server, 0.0).unwrap();
    settle();
    let requests = server.requests();
    let of = |end: &str| {
        let ours = requests
            .iter()
            .filter(|request| request.path().ends_with(end));
        ours.map(|request| request.connection).collect::<Vec<_>>()
    };
    assert_eq!(of(".m3u8"), [0]);
    assert_eq!(of("health"), [0, 1]);
}
