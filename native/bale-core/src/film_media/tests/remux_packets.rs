//! A progressive remux that HuitzilAV reads, as FFmpegInteropX takes it.

use std::sync::Arc;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use huitzil_packet_source::types::{Api, END, INTERRUPTED, NETWORK};

use super::read_packets;
use super::readers::{Viewer, begin};
use crate::api::Stop;
use crate::film_media::reader::PACKETS_FAILED;
use crate::film_media::{MediaReader, ReaderFigures};
use crate::film_order::{Cancel, Failure};
use crate::media_fault;
use crate::progressive_stream::ProgressiveStats;
use crate::range_stream::StreamError;
use crate::test_http::{Reply, Request, TestServer};

/// `h264_aac.mp4` as the server remuxes: `ffmpeg -c copy -movflags delay_moov+default_base_moof -frag_duration 500000`.
/// 20 pictures and 88 packets of sound in four fragments; the third one's begins at byte 8,739.
const REMUX: &[u8] = include_bytes!("../../../tests/fixtures/h264_aac_remux.mp4");

fn open(server: &TestServer, cancel: &Cancel) -> Result<MediaReader, Failure> {
    let route = "/api/v2/stream/session/film";
    let viewer = Arc::new(Viewer::default());
    let begin = begin(server, "server_remux_progressive", route, &viewer);
    MediaReader::open_packets(&begin, &Stop::default(), cancel)
}

fn stats(reader: &MediaReader) -> ProgressiveStats {
    match reader.figures() {
        ReaderFigures::Forward(stats) => stats,
        ReaderFigures::File(_) => panic!("a remux isn't a file"),
    }
}

fn is_film(request: &Request) -> bool {
    request.path().ends_with("film")
}

#[test]
fn a_remux_comes_as_packets_until_its_end() {
    let _faults = media_fault::tests::exclusive();
    let server = TestServer::start(|_| Reply::ok(REMUX.into()));
    let reader = open(&server, &Cancel::default()).unwrap();
    assert_eq!(reader.starts_at(), 0.0);
    assert_eq!(reader.landed().unwrap().landed, 0.0);
    // FFmpegInteropX gets the packets, and nobody else the bytes.
    assert!(reader.forward().is_none() && reader.file().is_none());
    assert_eq!(read_packets(&reader), ([20, 88], END));
    assert!(!reader.packets_failed() && !reader.has_no_media());
    assert_eq!((stats(&reader).completed, stats(&reader).faulted), (1, 0));
    let requests = server.requests();
    let films: Vec<_> = requests.iter().filter(|request| is_film(request)).collect();
    assert_eq!(films.len(), 1);
    assert_eq!(films[0].range, None);
}

#[test]
fn a_response_that_breaks_off_is_the_connections_fault() {
    let _faults = media_fault::tests::exclusive();
    let cut = |sent| {
        TestServer::start(move |_| Reply::Cut {
            status: 200,
            headers: Vec::new(),
            body: REMUX.into(),
            sent,
        })
    };
    // In the third fragment: what came before it plays.
    let reader = open(&cut(9_500), &Cancel::default()).unwrap();
    let (counts, end) = read_packets(&reader);
    assert_eq!(end, NETWORK);
    assert!(counts[0] >= 10 && counts[1] >= 40, "{counts:?}");
    assert!(!reader.packets_failed() && !reader.packets_may_be_the_reason());
    assert_eq!((stats(&reader).completed, stats(&reader).faulted), (0, 1));
    // Before the film has told what it is.
    let failure = open(&cut(300), &Cancel::default()).err();
    assert_eq!(failure, Some(Failure::of_forward(StreamError::Network)));
}

#[test]
fn a_damaged_part_of_a_remux_is_left_out() {
    let _faults = media_fault::tests::exclusive();
    let server = TestServer::start(|_| {
        let mut remux = REMUX.to_vec();
        // The size of the first `traf` in the third fragment.
        remux[8_763..8_767].copy_from_slice(&[0, 0, 0, 3]);
        Reply::ok(remux)
    });
    let reader = open(&server, &Cancel::default()).unwrap();
    // If the decoder fails now, FFmpeg's demuxer may do better. At its end that is over.
    assert!(reader.packets_may_be_the_reason());
    assert_eq!(read_packets(&reader), ([15, 66], END));
    assert!(!reader.packets_failed() && !reader.packets_may_be_the_reason());
}

#[test]
fn what_is_no_remux_is_refused() {
    let _faults = media_fault::tests::exclusive();
    let server = TestServer::start(|_| Reply::ok(vec![7; 4_000]));
    let failure = open(&server, &Cancel::default()).err();
    assert_eq!(failure, Some(Failure::refused(PACKETS_FAILED)));
    let server = TestServer::start(|_| Reply::status(409));
    let failure = open(&server, &Cancel::default()).err();
    assert_eq!(failure, Some(Failure::RangeRefused));
}

/// The server falls silent after `sent` bytes.
fn silent_after(sent: usize) -> TestServer {
    TestServer::start(move |request| {
        if is_film(request) {
            Reply::Stalled {
                body: REMUX.into(),
                sent,
                hold: Duration::from_secs(20),
            }
        } else {
            Reply::ok(Vec::new())
        }
    })
}

#[test]
fn a_cancel_ends_an_opening_that_waits() {
    let _faults = media_fault::tests::exclusive();
    let server = silent_after(300);
    let cancel = Arc::new(Cancel::default());
    let (began, cancels) = (Instant::now(), Arc::clone(&cancel));
    let waits = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        cancels.cancel();
    });
    assert!(open(&server, &cancel).is_err());
    waits.join().unwrap();
    assert!(began.elapsed() < Duration::from_secs(5));
}

#[test]
fn an_interrupted_read_goes_on_where_it_was() {
    let _faults = media_fault::tests::exclusive();
    let server = silent_after(9_500);
    let reader = Arc::new(open(&server, &Cancel::default()).unwrap());
    let (tells, told) = channel();
    let reads = Arc::clone(&reader);
    let waits = std::thread::spawn(move || {
        for _ in 0..2 {
            tells.send(read_packets(&reads)).unwrap();
        }
    });
    let interrupt = |on| {
        let (api, source) = reader.packets().unwrap();
        // SAFETY: HuitzilAV's table, and a source that the reader holds.
        unsafe { ((*api.cast::<Api>()).interrupt_read)(source, on) }
    };
    let moment = Duration::from_millis(300);
    assert!(told.recv_timeout(moment).is_err());
    interrupt(1);
    interrupt(0);
    let (counts, end) = told.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(end, INTERRUPTED);
    assert!(counts[0] >= 10);
    // The second one waits for the rest, until the film closes.
    assert!(told.recv_timeout(moment).is_err());
    reader.close();
    let (counts, _) = told.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(counts, [0, 0]);
    waits.join().unwrap();
}
