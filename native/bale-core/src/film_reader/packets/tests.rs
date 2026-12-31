use std::sync::mpsc;
use std::time::Instant;

use huitzil_packet_source::types::{CANCELLED, END, Packet, Track};

use super::super::{Film, FilmReader, PacketRepairs};
use super::*;
use crate::media_fault;
use crate::test_http::{Reply, TestServer};

const MKV: &[u8] = include_bytes!("../../../../bale-gpu/tests/data/demux/h264_aac_subs.mkv");
const MP4: &[u8] = include_bytes!("../../../tests/fixtures/h264_aac.mp4");
const VP9: &[u8] = include_bytes!("../../../../bale-gpu/tests/data/demux/vp9_vorbis.webm");

const MPEG2: &[u8] = include_bytes!("../../../../bale-gpu/tests/data/demux/mpeg2_inband.mkv");

const VIDEO: u32 = 1;
const SUBTITLE: u32 = 3;
const KEYFRAME: u32 = 1;

fn serve(file: &'static [u8]) -> TestServer {
    TestServer::start(move |request| Reply::ranged(file, request.range.as_deref()))
}

fn open(server: &TestServer) -> FilmReader {
    FilmReader::open(Film {
        url: format!("{}/film", server.base),
        headers: Vec::new(),
        place: Duration::ZERO,
        duration: None,
    })
    .unwrap()
}

/// What FFmpegInteropX does with the addresses.
struct Consumer(Addresses);

impl Consumer {
    fn api(&self) -> &Api {
        // SAFETY: the engine's table.
        unsafe { &*self.0.api.cast() }
    }

    fn tracks(&self) -> Vec<Track> {
        let mut info = Info::new();
        // SAFETY: the test holds the film, which holds the source.
        let status = unsafe { (self.api().wait_open)(self.0.source, &mut info) };
        assert_eq!(status, OK);
        let track = |index| {
            let mut track = Track::new();
            // SAFETY: as above.
            let status = unsafe { (self.api().track)(self.0.source, index, &mut track) };
            assert_eq!(status, OK);
            track
        };
        (0..info.track_count).map(track).collect()
    }

    /// The next packet's track, flags and time.
    fn next(&self) -> Result<(u32, u32, i64), i32> {
        let mut packet = Packet::new();
        // SAFETY: the source is live, and the packet is given back once.
        match unsafe { (self.api().read)(self.0.source, &mut packet) } {
            OK => {
                assert!(packet.size > 0);
                // SAFETY: as above.
                unsafe { (self.api().free_packet)(packet.token) };
                Ok((packet.track, packet.flags, packet.pts))
            }
            end => Err(end),
        }
    }
}

#[test]
fn a_film_gives_its_packets_with_every_track_in_its_place() {
    let _faults = media_fault::tests::exclusive();
    // FFmpeg also counts the MKV's attached font, behind its tracks.
    for (file, tracks, subtitle) in [(MKV, 4, Some(2)), (MP4, 2, None)] {
        let server = serve(file);
        let film = open(&server);
        let consumer = Consumer(film.open_packets(Duration::ZERO, subtitle, None).unwrap());
        assert_eq!(consumer.0.landed_seconds, 0.0);
        assert_eq!(consumer.tracks().len(), tracks);
        assert_eq!(consumer.tracks()[0].kind, VIDEO);
        let mut packets = 0;
        while consumer.next().is_ok() {
            packets += 1;
        }
        assert!(packets > 40, "{packets}");
        assert_eq!(film.packet_status(), Some(END));
        let stats = film.stats();
        assert!(stats.reads > 0 && stats.bytes_read > 0 && stats.smallest_read < u64::MAX);
    }
}

#[test]
fn it_starts_at_the_keyframe_before_its_place() {
    let _faults = media_fault::tests::exclusive();
    let server = serve(MP4);
    let film = open(&server);
    let consumer = Consumer(
        film.open_packets(Duration::from_millis(1_200), None, None)
            .unwrap(),
    );
    assert_eq!(consumer.0.landed_seconds, 1.0);
    let first_picture = loop {
        let (track, flags, _) = consumer.next().unwrap();
        if track == 0 {
            break flags;
        }
    };
    assert_eq!(first_picture & KEYFRAME, KEYFRAME);
}

#[test]
fn only_the_subtitle_the_player_shows_is_read() {
    let _faults = media_fault::tests::exclusive();
    let server = serve(MKV);
    let film = open(&server);
    let consumer = Consumer(film.open_packets(Duration::ZERO, Some(3), None).unwrap());
    let tracks = consumer.tracks();
    assert!(tracks[2..4].iter().all(|track| track.kind == SUBTITLE));
    assert_eq!([tracks[2].flags, tracks[3].flags], [1, 0]);
}

#[test]
fn a_film_without_the_subtitle_the_player_shows_is_refused() {
    let _faults = media_fault::tests::exclusive();
    let server = serve(MKV);
    let film = open(&server);
    // The sound, and a track that isn't there.
    for number in [1, 4] {
        let refused = film.open_packets(Duration::ZERO, Some(number), None);
        assert_eq!(refused.unwrap_err(), UNSUPPORTED);
        assert_eq!(film.packet_status(), None);
    }
}

#[test]
fn a_film_with_less_sound_than_the_server_knows_of_is_refused() {
    let _faults = media_fault::tests::exclusive();
    let server = serve(MKV);
    let film = open(&server);
    let refused = film.open_packets(Duration::ZERO, None, Some(2));
    assert_eq!(refused.unwrap_err(), UNSUPPORTED);
    assert_eq!(film.packet_status(), None);
    assert!(film.open_packets(Duration::ZERO, None, Some(1)).is_ok());
}

#[test]
fn a_film_whose_sound_it_cant_read_is_refused() {
    let _faults = media_fault::tests::exclusive();
    // Its first subtitle becomes a second sound, in a codec that nobody knows. The engine reads the film without it.
    let mut film = MKV.to_vec();
    let subtitle = film.windows(3).position(|kind| kind == [0x83, 0x81, 17]);
    film[subtitle.unwrap() + 2] = 2;
    let server = serve(film.leak());
    let film = open(&server);
    for sounds in [Some(2), None] {
        let refused = film.open_packets(Duration::ZERO, None, sounds);
        assert_eq!(refused.unwrap_err(), UNSUPPORTED);
    }
    let consumer = Consumer(film.open_packets(Duration::ZERO, None, Some(1)).unwrap());
    let sounds = consumer.tracks().into_iter();
    let sounds = sounds.filter(|track| track.kind == SOUND);
    let flags: Vec<u32> = sounds.map(|track| track.flags & NOT_READ).collect();
    assert_eq!(flags, [0, NOT_READ]);
}

#[test]
fn what_was_put_right_is_counted() {
    let _faults = media_fault::tests::exclusive();
    // The first picture's slice, 766 bytes at the end of its packet. Its last 24 become a unit that is longer than what
    // is left.
    const SLICE: usize = 2_890;
    let mut film = MP4.to_vec();
    assert_eq!(film[SLICE..][..4], 766_u32.to_be_bytes());
    film[SLICE..][..4].copy_from_slice(&742_u32.to_be_bytes());
    film[SLICE + 4 + 742..][..4].copy_from_slice(&[0, 0xFF, 0xFF, 0xFF]);
    for (file, packets) in [(MP4, 0), (film.leak(), 1)] {
        let server = serve(file);
        let film = open(&server);
        assert_eq!(film.packet_repairs(), None);
        let consumer = Consumer(film.open_packets(Duration::ZERO, None, None).unwrap());
        while consumer.next().is_ok() {}
        let repairs = PacketRepairs { packets, times: 0 };
        assert_eq!(film.packet_repairs(), Some(repairs));
    }
}

#[test]
fn what_it_does_not_take_stays_for_the_other_demuxer() {
    let _faults = media_fault::tests::exclusive();
    static NO_FILM: [u8; 4_000] = [7; 4_000];
    // The engine reads VP9 and MPEG-2, and FFmpegInteropX doesn't take their packets.
    for file in [VP9, MPEG2, &NO_FILM, &MKV[..8]] {
        let server = serve(file);
        let film = open(&server);
        assert_eq!(
            film.open_packets(Duration::ZERO, None, None).unwrap_err(),
            UNSUPPORTED
        );
        assert_eq!(film.packet_status(), None);
        let mut head = [0; 8];
        assert_eq!(film.read(0, &mut head), Ok(8));
        assert_eq!(head, file[..8]);
    }
    let server = TestServer::start(|_| Reply::ok(MKV.to_vec()));
    assert_eq!(
        open(&server)
            .open_packets(Duration::ZERO, None, None)
            .unwrap_err(),
        UNSUPPORTED
    );
}

#[test]
fn closing_the_film_ends_the_wait_for_its_packets() {
    let _faults = media_fault::tests::exclusive();
    let silent = std::sync::Mutex::new(Vec::new());
    let server = TestServer::start(move |request| {
        let Reply::Full { headers, body, .. } = Reply::ranged(MKV, request.range.as_deref()) else {
            unreachable!("a range is answered whole")
        };
        let (never, resume) = mpsc::channel();
        silent.lock().unwrap().push(never);
        Reply::Held {
            headers,
            body,
            sent: 100,
            resume,
        }
    });
    let film = open(&server);
    std::thread::scope(|scope| {
        let waiting = scope.spawn(|| film.open_packets(Duration::ZERO, None, None).is_err());
        std::thread::sleep(Duration::from_millis(100));
        assert!(!waiting.is_finished());
        let closed = Instant::now();
        film.close();
        assert!(waiting.join().unwrap());
        assert!(closed.elapsed() < Duration::from_secs(1));
    });
}

#[test]
fn packets_end_with_the_film_even_for_who_still_holds_them() {
    let _faults = media_fault::tests::exclusive();
    let server = serve(MKV);
    let film = open(&server);
    let consumer = Consumer(film.open_packets(Duration::ZERO, None, None).unwrap());
    // SAFETY: the film's reference is live; this one is given back below.
    unsafe { (consumer.api().retain)(consumer.0.source) };
    assert!(consumer.next().is_ok());
    film.close();
    drop(film);
    assert_eq!(consumer.next(), Err(CANCELLED));
    // SAFETY: the reference taken above.
    unsafe { (consumer.api().release)(consumer.0.source) };
}
