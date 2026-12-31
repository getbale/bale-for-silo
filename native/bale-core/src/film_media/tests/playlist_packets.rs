//! A playlist that HuitzilAV reads through Bale's own requests, as FFmpegInteropX takes it.

use std::sync::Arc;

use huitzil_packet_source::types::{Api, END, OK, Packet};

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

fn open(server: &TestServer) -> Result<MediaReader, Failure> {
    let list = "/api/v2/playback/transcode/session/list.m3u8";
    let begin = begin(server, "transcode_hls", list, &Arc::new(Viewer::default()));
    MediaReader::open_packets(&begin, 0.0, &Stop::default(), &Cancel::default())
}

#[test]
fn a_playlist_comes_as_packets_until_its_end() {
    let server = serve(SEGMENT);
    let reader = open(&server).unwrap();
    assert_eq!(reader.starts_at(), 0.0);
    let (api, source) = reader.packets().unwrap();
    // SAFETY: HuitzilAV's table, which lives as long as the program.
    let api = unsafe { &*api.cast::<Api>() };
    let mut counts = [0; 2];
    loop {
        let mut packet = Packet::new();
        // SAFETY: the reader holds the source, and each packet is given back once.
        match unsafe { (api.read)(source, &mut packet) } {
            OK => {
                counts[packet.track as usize] += 1;
                // SAFETY: as above.
                unsafe { (api.free_packet)(packet.token) };
            }
            end => {
                assert_eq!(end, END);
                break;
            }
        }
    }
    // The file has one more of sound, which ends where the first picture begins.
    assert_eq!(counts, [50, 94]);
    assert!(!reader.packets_failed() && !reader.has_no_media());
    assert!(reader.landed().unwrap().steps_ms[3] < u32::MAX);
}

#[test]
fn what_is_no_film_is_refused() {
    let server = serve(&[7; 4_000]);
    assert_eq!(open(&server).err(), Some(Failure::refused(PACKETS_FAILED)));
}
