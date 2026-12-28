//! A film's playlist as Silo sends it (a master naming one variant, whose addresses carry the session's query), opened
//! as the player opens it.

use super::*;
use crate::progressive_stream::ProgressiveStream;
use crate::test_http::{Reply, TestServer};
use std::sync::atomic::{AtomicUsize, Ordering};

const FOLDER: &str = "/api/v2/stream/session/";
const MASTER: &str = "#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-MEDIA:TYPE=SUBTITLES,GROUP-ID=\"subs\",NAME=\"S\",URI=\"subs.m3u8\"\n\
    #EXT-X-STREAM-INF:BANDWIDTH=9000000,SUBTITLES=\"subs\"\nvideo/index.m3u8?st=token\n";

/// The first `count` segments of six seconds each.
fn list(count: usize, ended: bool) -> String {
    let kind = if ended { "VOD" } else { "EVENT" };
    let mut list = format!(
        "#EXTM3U\n#EXT-X-VERSION:8\n#EXT-X-DEFINE:NAME=\"silo_query\",VALUE=\"st=token\"\n#EXT-X-TARGETDURATION:1\n\
         #EXT-X-MEDIA-SEQUENCE:0\n#EXT-X-PLAYLIST-TYPE:{kind}\n#EXT-X-MAP:URI=\"init.mp4?{{$silo_query}}\"\n"
    );
    for index in 0..count {
        list.push_str(&format!(
            "#EXTINF:6.000000,\nseg_{index}.m4s?{{$silo_query}}\n"
        ));
    }
    if ended {
        list.push_str("#EXT-X-ENDLIST\n");
    }
    list
}

/// `lists` in turn, the last one again and again; `fault` may answer the n-th request for a segment.
fn serve(
    lists: Vec<String>,
    fault: impl Fn(&str, usize) -> Option<Reply> + Send + Sync + 'static,
) -> TestServer {
    let (listed, asked) = (AtomicUsize::new(0), AtomicUsize::new(0));
    TestServer::start(move |request| {
        let name = request.path().strip_prefix(FOLDER).unwrap_or_default();
        match name {
            "master.m3u8" => Reply::ok(MASTER.into()),
            "video/index.m3u8" => {
                let turn = listed.fetch_add(1, Ordering::SeqCst).min(lists.len() - 1);
                Reply::ok(lists[turn].clone().into_bytes())
            }
            "video/init.mp4" => Reply::ok(b"init ".to_vec()),
            name => {
                let reply = fault(name, asked.fetch_add(1, Ordering::SeqCst));
                reply.unwrap_or_else(|| Reply::ok(format!("{name} ").into_bytes()))
            }
        }
    })
}

fn open(server: &TestServer, place: f64) -> Result<(ProgressiveStream, f64), StreamError> {
    let url = format!("{}{FOLDER}master.m3u8", server.base);
    ProgressiveStream::open_hls(&url, &server.base, Vec::new(), place)
}

fn read_all(stream: &ProgressiveStream) -> String {
    let (mut read, mut buffer) = (Vec::new(), [0; 4096]);
    loop {
        match stream.read(&mut buffer) {
            0 => return String::from_utf8(read).unwrap(),
            count => read.extend_from_slice(&buffer[..count]),
        }
    }
}

#[test]
fn the_start_of_the_file_comes_first_and_then_every_segment() {
    let _faults = media_fault::tests::exclusive();
    let server = serve(vec![list(3, true)], |_, _| None);
    let (stream, starts_at) = open(&server, 0.0).unwrap();
    assert_eq!(starts_at, 0.0);
    let all = "init video/seg_0.m4s video/seg_1.m4s video/seg_2.m4s ";
    assert_eq!(read_all(&stream), all);
    let stats = stream.stats();
    assert_eq!((stats.completed, stats.faulted), (1, 0));
    assert_eq!(stats.downloaded_bytes, all.len() as u64);
    assert_eq!(stats.buffered_bytes, 0);
    // Bodies that came within a second say nothing about the line.
    assert_eq!((stats.transfer_bytes, stats.transfer_us), (0, 0));
    // The query was filled in, and nobody asked for the subtitles.
    let targets: Vec<_> = server.requests().into_iter().map(|r| r.target).collect();
    let expected = [
        "master.m3u8",
        "video/index.m3u8?st=token",
        "video/init.mp4?st=token",
        "video/seg_0.m4s?st=token",
        "video/seg_1.m4s?st=token",
        "video/seg_2.m4s?st=token",
    ];
    assert_eq!(targets, expected.map(|name| format!("{FOLDER}{name}")));
}

#[test]
fn a_film_starts_at_the_segment_that_holds_its_place() {
    let _faults = media_fault::tests::exclusive();
    let server = serve(vec![list(3, true)], |_, _| None);
    let (stream, starts_at) = open(&server, 7.5).unwrap();
    assert_eq!(starts_at, 6.0);
    assert_eq!(read_all(&stream), "init video/seg_1.m4s video/seg_2.m4s ");
    assert_eq!(server.count(|r| r.path().ends_with("seg_0.m4s")), 0);
}

#[test]
fn a_growing_playlist_is_read_until_its_end() {
    let _faults = media_fault::tests::exclusive();
    let lists = vec![
        list(1, false),
        list(2, false),
        list(2, false),
        list(3, true),
    ];
    let server = serve(lists, |_, _| None);
    let (stream, _) = open(&server, 0.0).unwrap();
    let all = "init video/seg_0.m4s video/seg_1.m4s video/seg_2.m4s ";
    assert_eq!(read_all(&stream), all);
    assert_eq!(stream.stats().completed, 1);
}

#[test]
fn closing_ends_the_wait_for_a_playlist_to_grow() {
    let _faults = media_fault::tests::exclusive();
    let server = serve(vec![list(1, false)], |_, _| None);
    let stream = Arc::new(open(&server, 0.0).unwrap().0);
    let had = "init video/seg_0.m4s ".len() as u64;
    while stream.stats().position < had {
        assert!(stream.read(&mut [0; 64]) > 0);
    }
    let waiting = {
        let stream = stream.clone();
        std::thread::spawn(move || stream.read(&mut [0; 64]))
    };
    std::thread::sleep(Duration::from_millis(200));
    assert!(!waiting.is_finished());
    let started = Instant::now();
    stream.close();
    assert_eq!(waiting.join().unwrap(), 0);
    assert!(started.elapsed() < Duration::from_secs(2));
    assert_eq!(stream.stats().faulted, 1);
}

#[test]
fn a_busy_segment_is_asked_for_again() {
    let _faults = media_fault::tests::exclusive();
    let server = serve(vec![list(2, true)], |_, asked| {
        (asked == 1).then(|| Reply::Full {
            status: 503,
            headers: vec![("Retry-After".into(), "0".into())],
            body: Vec::new(),
        })
    });
    let (stream, _) = open(&server, 0.0).unwrap();
    assert_eq!(read_all(&stream), "init video/seg_0.m4s video/seg_1.m4s ");
    assert_eq!(server.count(|r| r.path().ends_with("seg_1.m4s")), 2);
}

#[test]
fn a_playlist_it_cannot_play_does_not_open() {
    let _faults = media_fault::tests::exclusive();
    let init = "init.mp4?{$silo_query}";
    let before = |tag: &str| list(3, true).replace("#EXT-X-MAP", &format!("{tag}\n#EXT-X-MAP"));
    let instead = |address: &str| list(3, true).replace(init, address);
    for list in [
        before("#EXT-X-KEY:METHOD=AES-128,URI=\"key\""),
        before("#EXT-X-DISCONTINUITY"),
        // Addresses off the routes a film's files are on.
        instead("../../../users/me"),
        instead("/api/v2/users/me"),
        instead("https://elsewhere.example/api/v2/stream/session/video/seg.m4s"),
    ] {
        let server = serve(vec![list.clone()], |_, _| None);
        let refused = open(&server, 0.0).err();
        assert_eq!(refused, Some(StreamError::HlsUnsupported), "{list}");
        assert_eq!(server.requests().len(), 2);
    }
}
