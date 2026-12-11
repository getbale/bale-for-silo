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

// ---- Seeking ----

const CUES: u32 = 0x1C53BB6B;

/// 4 clusters of 1 s: a video and an audio block every 40 ms, a keyframe every 200 ms, and Cues at the end with the
/// given (time, cluster) points of the video track.
fn cued(points: &[(u64, usize)]) -> Vec<u8> {
    let mut parts = vec![info(1_000_000), tracks_of(&[video(1, &[]), pcm(2, &[])])];
    let head = seek_head(&[(CUES, 0)]).len();
    let mut at = head + parts.concat().len();
    let mut places = Vec::new();
    for c in 0..4u64 {
        let blocks: Vec<Vec<u8>> = (0..25i16)
            .flat_map(|i| {
                [
                    simple_block(1, i * 40, i % 5 == 0, &[i as u8; 50]),
                    simple_block(2, i * 40, true, &[i as u8; 192]),
                ]
            })
            .collect();
        let c = cluster(c * 1000, &blocks);
        places.push(at);
        at += c.len();
        parts.push(c);
    }
    let points: Vec<u8> = points
        .iter()
        .flat_map(|&(time, c)| {
            let place = [uint_el(0xF7, 1), uint_el(0xF1, places[c] as u64)].concat();
            el(0xBB, &[uint_el(0xB3, time), el(0xB7, &place)].concat())
        })
        .collect();
    parts.push(el(CUES, &points));
    parts.insert(0, seek_head(&[(CUES, at)]));
    mkv(&parts)
}

/// The first packet after a seek: (track, pts), a keyframe.
fn landing(data: &[u8], req: &SeekRequest) -> (u32, i64) {
    let (mut h, live) = open(data.to_vec(), false);
    h.seek(req).unwrap();
    let (rows, _) = drain(&mut h, &live);
    assert!(rows[0].4, "{req:?}");
    h.close();
    assert_eq!(live.get(), 0);
    (rows[0].0, rows[0].1)
}

/// B1: a seek lands on the cued block, not on the first keyframe of its cluster.
#[test]
fn seek_lands_on_the_cued_block() {
    let data = cued(&[(0, 0), (400, 0), (1000, 1), (1400, 1), (1800, 1), (2400, 2)]);
    for (req, want) in [
        (seek_to(500), 400),
        (seek_to(1000), 1000),
        (seek_to(1399), 1000),
        (seek_to(1400), 1400),
        (seek_to(1999), 1800),
        (forward_to(401), 1000),
        (forward_to(1200), 1400),
        (forward_to(1800), 1800),
        (forward_to(1900), 2400),
    ] {
        assert_eq!(landing(&data, &req), (0, want), "{req:?}");
    }
}

/// A cue's time that fits no block of its cluster costs no more than that cluster; a tick of rounding nothing.
#[test]
fn wrong_cue_times_stay_bounded() {
    let data = cued(&[(0, 0), (1001, 1), (2900, 1), (9000, 3)]);
    assert_eq!(landing(&data, &seek_to(1500)), (0, 1000));
    assert_eq!(landing(&data, &seek_to(2900)), (0, 2000));
    let (mut h, live) = open(cued(&[(0, 0), (9000, 2)]), false);
    h.seek(&seek_to(9000)).unwrap();
    let (rows, _) = drain(&mut h, &live);
    assert_eq!(rows[0].1, 3000);
}

/// One keyframe per cluster and a cue on each, as in ordinary films: the cue's cluster.
#[test]
fn seek_in_one_second_gops() {
    let data = cued(&[(0, 0), (1000, 1), (2000, 2), (3000, 3)]);
    for (req, want) in [
        (seek_to(1500), 1000),
        (seek_to(2000), 2000),
        (forward_to(1001), 2000),
        (forward_to(3000), 3000),
    ] {
        assert_eq!(landing(&data, &req), (0, want), "{req:?}");
    }
}

/// B5: Cues that are cut off, or broken inside, are replaced by the scan.
#[test]
fn damaged_cues_fall_back_to_the_scan() {
    let whole = cued(&[(0, 0), (1000, 1), (2000, 2), (3000, 3)]);
    let cut = whole[..whole.len() - 60].to_vec();
    let mut broken = whole.clone();
    // The third CuePoint's size runs past the Cues.
    let start = whole.windows(4).rposition(|w| w == CUES.to_be_bytes());
    let point = (whole.len() - start.unwrap() - 12) / 4;
    let at = whole.len() - 2 * point;
    assert_eq!(broken[at], 0xBB);
    broken[at + 7] = 0xFF;
    for data in [cut, broken] {
        assert_eq!(landing(&data, &seek_to(2500)), (0, 2400));
        assert_eq!(landing(&data, &forward_to(1300)), (0, 1400));
    }
}

/// B18: past the last cue a backward seek reads on from there, to the last keyframe at or before the target.
#[test]
fn backward_seek_past_the_last_cue() {
    for points in [&[(0, 0)][..], &[(0, 0), (1000, 1)][..]] {
        let data = cued(points);
        for (ts, want) in [(2500, 2400), (3000, 3000), (9999, 3800)] {
            assert_eq!(landing(&data, &seek_to(ts)), (0, want), "{ts}");
        }
        assert_eq!(landing(&data, &seek_to(0)), (0, 0));
    }
}

// ---- Picture geometry ----

/// A handle on a file with one 320x180 video track, with these extra Video children.
fn picture(extra: &[Vec<u8>]) -> Result<Handle> {
    let v = [uint_el(0xB0, 320), uint_el(0xBA, 180), extra.concat()].concat();
    let t = tracks_of(&[track(1, 1, Some("V_VP9"), &[el(0xE0, &v)])]);
    let c = cluster(0, &[simple_block(1, 0, true, &[1; 20])]);
    try_open(mkv(&[info(1_000_000), t, c]), false)
}

/// B4: the rotation FFmpeg reports for a ProjectionPoseRoll (ffprobe's "rotation": av_display_rotation_get).
#[test]
fn rotation_has_ffmpegs_sign() {
    let pose = |roll: f64, more: &[Vec<u8>]| {
        let p = [el(0x7675, &roll.to_be_bytes()), more.concat()].concat();
        picture(&[el(0x7670, &p)]).unwrap().tracks()[0].rotation
    };
    for (roll, want) in [
        (90.0, 90),
        (-90.0, -90),
        (180.0, 180),
        (-180.0, -180),
        (270.0, -90),
        (-270.0, 90),
        (0.0, 0),
        (f64::NAN, 0),
        (1e9, 0),
    ] {
        assert_eq!(pose(roll, &[]), want, "{roll}");
    }
    assert_eq!(pose(90.0, &[uint_el(0x7671, 0)]), 90);
    // A 360 degree video, or one turned out of its plane.
    assert_eq!(pose(90.0, &[uint_el(0x7671, 1)]), 0);
    assert_eq!(pose(90.0, &[el(0x7674, &10f64.to_be_bytes())]), 0);
}

/// B2: the aspect ratios ffprobe reports.
#[test]
fn display_size_and_unit_give_the_aspect_ratio() {
    let (dw, dh, unit) = (0x54B0, 0x54BA, 0x54B2);
    let both = |u: u64| vec![uint_el(dw, 4), uint_el(dh, 3), uint_el(unit, u)];
    for (extra, want) in [
        (vec![], (1, 1)),
        (both(0), (3, 4)),
        (both(1), (3, 4)),
        (both(2), (3, 4)),
        (both(3), (3, 4)),
        (both(4), (0, 0)),
        (both(99), (0, 0)),
        (vec![uint_el(dw, 240)], (3, 4)),
        (vec![uint_el(dh, 240)], (3, 4)),
        (vec![el(dw, &[]), uint_el(dh, 240)], (3, 4)),
        (vec![uint_el(dw, 240), uint_el(unit, 3)], (0, 0)),
        (vec![uint_el(unit, 1)], (0, 0)),
        (vec![uint_el(dw, 0), uint_el(dh, 180)], (0, 0)),
        (vec![uint_el(dw, u64::MAX), uint_el(dh, 1)], (0, 0)),
    ] {
        let h = picture(&extra).unwrap();
        let (c, _) = h.demux.container_video(0).unwrap();
        assert_eq!((c.sar_num, c.sar_den), want, "{extra:?}");
    }
}

// ---- Left to libavformat ----

/// B6, B14, B17 and cropping: the open fails as unsupported, and only then.
#[test]
fn files_with_unsupported_features_are_refused() {
    let file = |entry: Vec<u8>| {
        let t = tracks_of(&[video(1, &[]), entry]);
        let c = cluster(0, &[simple_block(1, 0, true, &[1; 20])]);
        open_error(mkv(&[info(1_000_000), t, c]), false)
    };
    let scale = |x: f64| el(0x23314F, &x.to_be_bytes());
    let no = Some(Error::Unsupported);
    for (entry, want) in [
        (track(2, 1, Some("V_PRORES"), &[]), no),
        (track(2, 17, Some("D_WEBVTT/SUBTITLES"), &[]), no),
        (track(2, 17, Some("S_TEXT/WEBVTT"), &[]), None),
        (track(2, 17, Some("S_TEXT/UTF8"), &[scale(2.0)]), no),
        (track(2, 17, Some("S_TEXT/UTF8"), &[scale(1.0)]), None),
        (
            track(2, 17, Some("S_TEXT/UTF8"), &[el(0x23314F, &[])]),
            None,
        ),
        // A track that is no stream doesn't matter.
        (track(2, 18, Some("V_PRORES"), &[scale(2.0)]), None),
    ] {
        assert_eq!(file(entry.clone()), want, "{entry:?}");
    }
    for crop in [0x54AA, 0x54BB, 0x54CC, 0x54DD] {
        assert_eq!(picture(&[uint_el(crop, 2)]).err(), no);
        assert_eq!(picture(&[uint_el(crop, 0)]).err(), None);
        // Only a video track's crop counts.
        let v = el(0xE0, &uint_el(crop, 2));
        assert_eq!(file(track(2, 17, Some("S_TEXT/UTF8"), &[v])), None);
    }
}
