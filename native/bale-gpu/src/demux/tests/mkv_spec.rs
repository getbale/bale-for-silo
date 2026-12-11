//! Matroska rules of RFC 9559 and the codec draft, and FFmpeg 9.1's answers to them measured with ffprobe on the
//! same kind of synthetic files.

use super::*;

const SEEK_HEAD: u32 = 0x114D9B74;
const INFO: u32 = 0x1549A966;
const TRACKS: u32 = 0x1654AE6B;

pub fn try_open(data: Vec<u8>, forward: bool) -> Result<Handle> {
    let live = Rc::new(Cell::new(0));
    Handle::open(
        Box::new(MemSource::new(data, forward)),
        Box::new(CountingAlloc { live }),
        Limits::default(),
        1,
    )
}

fn open_error(data: Vec<u8>, forward: bool) -> Option<Error> {
    try_open(data, forward).err()
}

/// EBML header + one Segment.
fn mkv(parts: &[Vec<u8>]) -> Vec<u8> {
    let header = el(0x1A45DFA3, &str_el(0x4282, "matroska"));
    [header, el(0x18538067, &parts.concat())].concat()
}

fn info(scale: u64) -> Vec<u8> {
    el(INFO, &uint_el(0x2AD7B1, scale))
}

fn track(number: u64, kind: u64, codec_id: Option<&str>, extra: &[Vec<u8>]) -> Vec<u8> {
    let mut t = [uint_el(0xD7, number), uint_el(0x83, kind)].concat();
    if let Some(c) = codec_id {
        t.extend(str_el(0x86, c));
    }
    t.extend(extra.concat());
    el(0xAE, &t)
}

fn video(number: u64, extra: &[Vec<u8>]) -> Vec<u8> {
    let size = el(0xE0, &[uint_el(0xB0, 320), uint_el(0xBA, 180)].concat());
    track(
        number,
        1,
        Some("V_VP9"),
        &[vec![size], extra.to_vec()].concat(),
    )
}

/// 48 kHz stereo 16-bit PCM: 192 bytes are 1 ms.
fn pcm(number: u64, extra: &[Vec<u8>]) -> Vec<u8> {
    let audio = [
        el(0xB5, &48000f64.to_be_bytes()),
        uint_el(0x9F, 2),
        uint_el(0x6264, 16),
    ]
    .concat();
    let extra = [vec![el(0xE1, &audio)], extra.to_vec()].concat();
    track(number, 2, Some("A_PCM/INT/LIT"), &extra)
}

fn text(number: u64) -> Vec<u8> {
    track(number, 17, Some("S_TEXT/UTF8"), &[])
}

fn tracks_of(entries: &[Vec<u8>]) -> Vec<u8> {
    el(TRACKS, &entries.concat())
}

/// A SeekHead of (ID, position) entries; its size depends only on their number.
fn seek_head(entries: &[(u32, usize)]) -> Vec<u8> {
    let seeks: Vec<u8> = entries
        .iter()
        .flat_map(|&(id, pos)| {
            el(
                0x4DBB,
                &[el(0x53AB, &id.to_be_bytes()), uint_el(0x53AC, pos as u64)].concat(),
            )
        })
        .collect();
    el(SEEK_HEAD, &seeks)
}

/// A file whose SeekHead lists every one of `parts` with one of the given IDs.
fn mkv_listed(listed: &[u32], parts: &[Vec<u8>]) -> Vec<u8> {
    let find = |base: usize| {
        let mut at = base;
        let mut out = Vec::new();
        for p in parts {
            let id = p
                .get(..4)
                .map_or(0, |b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]));
            if listed.contains(&id) {
                out.push((id, at));
            }
            at += p.len();
        }
        seek_head(&out)
    };
    let base = find(0).len();
    mkv(&[vec![find(base)], parts.to_vec()].concat())
}

fn rows_of(data: Vec<u8>) -> Vec<Row> {
    let (mut h, live) = open(data, false);
    let (rows, err) = drain(&mut h, &live);
    assert_eq!(err, None);
    h.close();
    assert_eq!(live.get(), 0);
    rows
}

// ---- Streams, Info and Tracks ----

/// B7: only video, audio, subtitle and metadata tracks with a CodecID of their type are streams; the blocks of
/// the others are skipped.
#[test]
fn tracks_that_are_no_streams_are_dropped() {
    for (kind, codec_id, want) in [
        (1, Some("V_FOO"), Some(Kind::Video)),
        (1, Some("A_AC3"), None),
        (2, Some("A_FOO"), Some(Kind::Audio)),
        (2, Some("V_VP9"), None),
        (2, None, None),
        (2, Some(""), None),
        (3, Some("V_VP9"), None),
        (16, Some("S_TEXT/UTF8"), None),
        (17, Some("S_FOO"), Some(Kind::Subtitle)),
        (17, Some("A_AC3"), None),
        (18, Some("B_VOBBTN"), None),
        (33, Some("S_FOO"), Some(Kind::Data)),
        (33, Some("S_TEXT/UTF8"), Some(Kind::Subtitle)),
        (33, Some("X_FOO"), None),
    ] {
        let t = tracks_of(&[video(1, &[]), track(2, kind, codec_id, &[]), text(3)]);
        let blocks: Vec<Vec<u8>> = (1..=3)
            .map(|n| simple_block(n, 0, true, &[n; 20]))
            .collect();
        let (mut h, live) = open(mkv(&[info(1_000_000), t, cluster(0, &blocks)]), false);
        let mut kinds = vec![Kind::Video, Kind::Subtitle];
        if let Some(k) = want {
            kinds.insert(1, k);
        }
        let got: Vec<Kind> = h.tracks().iter().map(|t| t.kind).collect();
        assert_eq!(got, kinds, "{kind} {codec_id:?}");
        let (rows, err) = drain(&mut h, &live);
        assert_eq!(err, None);
        let order: Vec<u32> = rows.iter().map(|r| r.0).collect();
        assert_eq!(order, (0..kinds.len() as u32).collect::<Vec<_>>());
    }
}

/// B3: Info and Tracks after the clusters are found through the SeekHead; a forward-only source, or a file with
/// no tracks at all, is refused.
#[test]
fn late_info_and_tracks_are_found() {
    let t = tracks_of(&[video(1, &[]), pcm(2, &[uint_el(0x56AA, 100_000_000)])]);
    let c = cluster(
        100,
        &[
            simple_block(1, 0, true, &[1; 20]),
            simple_block(2, 0, true, &[2; 192]),
        ],
    );
    let i = el(
        INFO,
        &[
            uint_el(0x2AD7B1, 2_000_000),
            el(0x4489, &4000f64.to_be_bytes()),
        ]
        .concat(),
    );
    let early = [i.clone(), t.clone(), c.clone()];
    for parts in [
        early.clone(),
        [i.clone(), c.clone(), t.clone()],
        [t.clone(), c.clone(), i.clone()],
        [c.clone(), t.clone(), i.clone()],
    ] {
        let data = mkv_listed(&[INFO, TRACKS], &parts);
        let (mut h, live) = open(data.clone(), false);
        assert_eq!(h.tracks()[1].time_base, (1, 500));
        assert_eq!(h.format().duration, Some(8_000_000));
        let (rows, err) = drain(&mut h, &live);
        assert_eq!(err, None);
        // CodecDelay: 100 ms are 50 ticks of 2 ms.
        assert_eq!((rows[0].1, rows[1].1), (100, 50));
        let want = (parts != early).then_some(Error::Unsupported);
        assert_eq!(open_error(data, true), want);
    }
    for forward in [false, true] {
        for parts in [
            vec![i.clone(), c.clone()],
            vec![i.clone(), c.clone(), t.clone()],
            vec![i.clone(), tracks_of(&[]), c.clone()],
        ] {
            assert_eq!(open_error(mkv(&parts), forward), Some(Error::Unsupported));
        }
    }
}

/// B19: CodecDelay counts in Info's TimestampScale also when Info follows Tracks.
#[test]
fn codec_delay_with_tracks_before_info() {
    let t = tracks_of(&[pcm(1, &[uint_el(0x56AA, 100_000_000)])]);
    let c = cluster(1000, &[simple_block(1, 0, true, &[0; 192])]);
    let rows = rows_of(mkv(&[t, info(100_000), c]));
    // 100 ms are 1000 ticks of 0.1 ms.
    assert_eq!(rows[0].1, 0);
}
