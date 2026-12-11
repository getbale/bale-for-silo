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

// ---- Blocks ----

/// BlockGroup of a Block (track, time, payload) and more children.
fn block_group(number: u8, rel: i16, flags: u8, payload: &[u8], more: &[Vec<u8>]) -> Vec<u8> {
    let mut b = vec![0x80 | number];
    b.extend_from_slice(&rel.to_be_bytes());
    b.push(flags);
    b.extend_from_slice(payload);
    el(0xA0, &[el(0xA1, &b), more.concat()].concat())
}

/// B8: a frame of zero bytes is no packet; the frames around it keep their times.
#[test]
fn empty_frames_are_no_packets() {
    let t = tracks_of(&[video(1, &[uint_el(0x23E383, 40_000_000)]), pcm(2, &[])]);
    // Xiph lacing: 3 frames of 192, 0 and 192 bytes.
    let mut laces = vec![2, 192, 0];
    laces.extend([7; 384]);
    let mut laced = vec![0x82, 0, 0, 0x82];
    laced.extend(&laces);
    let c = cluster(
        0,
        &[
            simple_block(1, 0, true, &[1; 20]),
            simple_block(1, 40, false, &[]),
            block_group(1, 80, 0, &[], &[]),
            simple_block(1, 120, false, &[2; 20]),
            el(0xA3, &laced),
            block_group(2, 10, 2, &laces, &[]),
        ],
    );
    let rows = rows_of(mkv(&[info(1_000_000), t, c]));
    let got: Vec<_> = rows.iter().map(|r| (r.0, r.1, r.3)).collect();
    assert_eq!(
        got,
        [
            (0, 0, 20),
            (0, 120, 20),
            (1, 0, 192),
            (1, 1, 192),
            (1, 10, 192),
            (1, 11, 192)
        ]
    );
}

/// HDR10+ as the codec draft's 6.2.3 allows it: any BlockMore, any BlockAddID mapped to T.35.
#[test]
fn hdr10_plus_is_found() {
    let hdr = [&[0xB5, 0, 0x3C, 0, 1, 4][..], &[9; 20]].concat();
    let more = |id: Option<u64>, data: &[u8]| {
        let id = id.map_or(Vec::new(), |i| uint_el(0xEE, i));
        el(0xA6, &[id, el(0xA5, data)].concat())
    };
    let mapping = |value: u64, ty: u64| {
        el(
            0x41E4,
            &[uint_el(0x41F0, value), uint_el(0x41E7, ty)].concat(),
        )
    };
    let other = [1, 2, 3].as_slice();
    for (mappings, mores, want) in [
        (vec![], vec![more(Some(4), &hdr)], (4, &hdr[..])),
        (
            vec![mapping(5, 4)],
            vec![more(Some(5), &hdr)],
            (4, &hdr[..]),
        ),
        (
            vec![mapping(2, 0x79), mapping(4, 4)],
            vec![more(Some(2), other), more(Some(4), &hdr)],
            (4, &hdr[..]),
        ),
        (
            vec![mapping(4, 4), mapping(6, 4)],
            vec![more(Some(4), other), more(Some(6), &hdr)],
            (4, &hdr[..]),
        ),
        // Not HDR10+: the first BlockMore, as it is.
        (
            vec![],
            vec![more(None, other), more(Some(5), &hdr)],
            (1, other),
        ),
    ] {
        let t = tracks_of(&[video(1, &mappings)]);
        let group = block_group(1, 0, 0, &[1; 20], &[el(0x75A1, &mores.concat())]);
        let (mut h, live) = open(mkv(&[info(1_000_000), t, cluster(0, &[group])]), false);
        let mut p = h.read_packet().unwrap().unwrap();
        let (id, data) = p.block_additional.take().unwrap();
        assert_eq!((id, &data[..]), want);
        free(p.data.take().unwrap());
        live.set(live.get() - 1);
    }
}

/// B9: a Segment size that is too small, or a second file joined to the first, doesn't end the reading; other
/// bytes after the Segment do.
#[test]
fn reading_goes_on_past_the_segment() {
    let whole = file(&[], 8);
    let size_at = el(0x1A45DFA3, &str_el(0x4282, "matroska")).len() + 4;
    let clusters: Vec<usize> = whole
        .windows(4)
        .enumerate()
        .filter(|(_, w)| *w == [0x1F, 0x43, 0xB6, 0x75])
        .map(|(i, _)| i)
        .collect();
    let all = rows_of(whole.clone());
    assert_eq!(all.len(), 16);
    // The Segment ends before a cluster, inside one, and before the first.
    for end in [clusters[2], clusters[5] + 40, clusters[0]] {
        let mut short = whole.clone();
        let size = (end - size_at - 8) as u64;
        short[size_at + 1..size_at + 8].copy_from_slice(&size.to_be_bytes()[1..]);
        assert_eq!(rows_of(short.clone()), all, "{end}");
        assert_eq!(landing(&short, &seek_to(250)), (0, 240));
    }
    let twice: Vec<Row> = [&all[..], &all].concat();
    let joined = [whole.clone(), whole.clone()].concat();
    assert_eq!(rows_of(joined.clone()), twice);
    assert_eq!(landing(&joined, &seek_to(250)), (0, 240));
    let (mut h, live) = open(joined, true);
    assert_eq!(drain(&mut h, &live), (twice.clone(), None));
    // Unknown sizes: the first file's Segment and last Cluster.
    let mut live = whole.clone();
    for at in [size_at, clusters[7] + 4] {
        live[at..at + 8].copy_from_slice(&[0x01, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF]);
    }
    assert_eq!(rows_of([live, whole.clone()].concat()), twice);
    for junk in [&[0xA3, 0x81, 0x81][..], &[0; 100], b"TAG and some text"] {
        assert_eq!(rows_of([whole.clone(), junk.to_vec()].concat()), all);
    }
}

// ---- Defaults and small rules ----

/// B10, B11: an empty element has its default value (RFC 8794 6.1); a TimestampScale of 0 has it too, and a
/// Duration of 0 states none.
#[test]
fn empty_elements_have_their_defaults() {
    let duration = |x: f64| el(0x4489, &x.to_be_bytes());
    for (children, scale, want) in [
        (vec![uint_el(0x2AD7B1, 0), duration(5.0)], 1000, Some(5000)),
        (vec![el(0x2AD7B1, &[]), duration(5.0)], 1000, Some(5000)),
        (vec![uint_el(0x2AD7B1, 2_000_000)], 500, None),
        (vec![duration(0.0)], 1000, None),
        (vec![duration(-1.0)], 1000, None),
        (vec![el(0x4489, &[])], 1000, None),
    ] {
        let c = cluster(0, &[simple_block(1, 0, true, &[0; 192])]);
        let t = tracks_of(&[pcm(1, &[])]);
        let h = try_open(mkv(&[el(INFO, &children.concat()), t, c]), false).unwrap();
        assert_eq!(h.tracks()[0].time_base, (1, scale), "{children:?}");
        assert_eq!(h.format().duration, want, "{children:?}");
    }
    let audio = el(0xE1, &el(0x9F, &[]));
    let t = tracks_of(&[
        track(
            1,
            2,
            Some("A_AC3"),
            &[audio, el(0x88, &[]), el(0x22B59C, &[])],
        ),
        track(2, 2, Some("A_AC3"), &[uint_el(0x88, 0)]),
    ]);
    let c = cluster(0, &[simple_block(1, 0, true, &[0; 20])]);
    let h = try_open(mkv(&[info(1_000_000), t, c]), false).unwrap();
    assert_eq!(h.tracks()[0].channels, 1);
    assert_eq!(h.tracks()[0].disposition & 1, 1);
    assert_eq!(&h.tracks()[0].language[..3], b"eng");
    assert_eq!(h.tracks()[1].disposition & 1, 0);
}

/// B12: a BlockDuration of 0 is none: DefaultDuration, or the frames' own length, times the laces.
#[test]
fn block_duration_of_zero_is_none() {
    for (default, duration, want) in [
        (10_000_000, 0, [0, 10, 20]),
        (10_000_000, 6, [0, 2, 4]),
        (0, 0, [0, 1, 2]),
    ] {
        let t = tracks_of(&[pcm(1, &[uint_el(0x23E383, default)])]);
        // Fixed-size lacing, 3 frames.
        let payload = [vec![2], vec![0; 576]].concat();
        let group = block_group(1, 0, 4, &payload, &[uint_el(0x9B, duration)]);
        let rows = rows_of(mkv(&[info(1_000_000), t, cluster(0, &[group])]));
        let got: Vec<i64> = rows.iter().map(|r| r.1).collect();
        assert_eq!(got, want, "{default} {duration}");
    }
}

/// B13: a negative DiscardPadding trims the block's start; the first packet's CodecDelay comes first.
#[test]
fn negative_discard_padding_trims_the_start() {
    for (delay, want) in [(0, [240, 240]), (10_000_000, [480, 240])] {
        let t = tracks_of(&[pcm(1, &[uint_el(0x56AA, delay)])]);
        let padding = el(0x75A2, &(-5_000_000i64).to_be_bytes());
        let groups: Vec<Vec<u8>> = [0, 10]
            .iter()
            .map(|&at| block_group(1, at, 0, &[0; 1920], std::slice::from_ref(&padding)))
            .collect();
        let (mut h, live) = open(mkv(&[info(1_000_000), t, cluster(0, &groups)]), false);
        // The trimmed start moves no start time.
        assert_eq!(h.starts().0, [0]);
        for w in want {
            let mut p = h.read_packet().unwrap().unwrap();
            assert_eq!((p.skip_samples, p.discard_padding), (w, 0));
            free(p.data.take().unwrap());
            live.set(live.get() - 1);
        }
    }
}

/// B16: A_PCM/INT/BIG of 8 bits is unsigned bytes (codec draft).
#[test]
fn big_endian_pcm_of_one_byte_is_unsigned() {
    let audio = el(0xE1, &uint_el(0x6264, 8));
    let t = tracks_of(&[track(1, 2, Some("A_PCM/INT/BIG"), &[audio])]);
    let c = cluster(0, &[simple_block(1, 0, true, &[0; 20])]);
    let h = try_open(mkv(&[info(1_000_000), t, c]), false).unwrap();
    assert_eq!(h.tracks()[0].codec_name, c"pcm_u8");
}

/// B20: CodecDelay moves the timestamps of every kind of track.
#[test]
fn codec_delay_on_video_and_text() {
    let delay = uint_el(0x56AA, 100_000_000);
    let t = tracks_of(&[
        video(1, std::slice::from_ref(&delay)),
        track(2, 17, Some("S_TEXT/UTF8"), &[delay]),
    ]);
    let c = cluster(
        0,
        &[
            simple_block(1, 200, true, &[1; 20]),
            simple_block(2, 240, true, &[1; 20]),
        ],
    );
    let rows = rows_of(mkv(&[info(1_000_000), t, c]));
    assert_eq!((rows[0].1, rows[1].1), (100, 140));
}

// ---- Damage ----

/// Bytes missing at a Cluster's end: its last block (here an audio block, then a video block) runs over the next
/// Cluster's header. Only packets of the cut block are lost, and the packets of the next Cluster are not.
#[test]
fn bytes_missing_at_a_clusters_end_cost_that_block_only() {
    let whole = file(&[], 8);
    let starts: Vec<usize> = (0..whole.len() - 4)
        .filter(|&i| whole[i..i + 4] == 0x1F43B675u32.to_be_bytes())
        .collect();
    for n in [1, 2, 3, 5, 11, 12, 13, 30, 60, 100, 150, 250] {
        let mut data = whole.clone();
        data.drain(starts[3] - n..starts[3]);
        let (mut h, live) = open(data.clone(), false);
        let (mut rows, mut errors) = (Vec::new(), 0);
        loop {
            let (r, e) = drain(&mut h, &live);
            rows.extend(r);
            match e {
                None => break,
                Some(e) => assert_eq!(e, Error::Data, "{n}"),
            }
            errors += 1;
            assert!(errors < 10, "{n}");
        }
        for c in [0, 1, 4, 5, 6, 7] {
            assert_eq!(
                rows.iter().filter(|r| r.1 == c * 40).count(),
                2,
                "{n}: cluster {c}"
            );
        }
        assert!(rows.iter().any(|r| r.0 == 0 && r.1 == 120), "{n}");
        assert!(errors <= 2, "{n}: {errors}");
        // The end stays the end.
        assert!(matches!(h.read_packet(), Ok(None)));
        h.close();
        assert_eq!(live.get(), 0);
    }
}

/// Damage that reads as a block larger than the rest of the file isn't the end of it; a file cut off anywhere is,
/// without an error.
#[test]
fn an_element_past_the_end_is_the_end_only_without_a_later_cluster() {
    let whole = file(&[], 6);
    let starts: Vec<usize> = (0..whole.len() - 4)
        .filter(|&i| whole[i..i + 4] == 0x1F43B675u32.to_be_bytes())
        .collect();
    // The video block of cluster 2 claims 16 MB; its Cluster's size is unknown, so nothing else tells.
    let mut data = whole.clone();
    data[starts[2] + 4..starts[2] + 12].copy_from_slice(&[0x01, 255, 255, 255, 255, 255, 255, 255]);
    let block = (starts[2]..)
        .find(|&i| data[i..i + 2] == [0xA3, 1])
        .unwrap();
    data[block + 6] = 1;
    let (mut h, live) = open(data, false);
    let (first, e) = drain(&mut h, &live);
    assert_eq!((first.len(), e), (4, Some(Error::Data)));
    let (rest, e) = drain(&mut h, &live);
    assert_eq!((rest.len(), e), (6, None));
    h.close();

    // Cut off inside the last block, of either kind, and inside its header.
    let len = whole.len();
    let (all, _) = {
        let (mut h, live) = open(whole.clone(), false);
        drain(&mut h, &live)
    };
    for n in [1, 100, 195, 200, 208, 230, 300] {
        let (mut h, live) = open(whole[..len - n].to_vec(), false);
        let (rows, e) = drain(&mut h, &live);
        assert_eq!(e, None, "{n}");
        assert_eq!(rows.len(), if n < 205 { 11 } else { 10 }, "{n}");
        assert_eq!(rows[..], all[..rows.len()]);
        assert!(matches!(h.read_packet(), Ok(None)));
        h.close();
        assert_eq!(live.get(), 0);
    }
}

/// The search for a later Cluster stops at it: one damaged block doesn't read the rest of the file.
#[test]
fn the_search_after_damage_reads_no_further_than_the_next_cluster() {
    let mut data = file(&[], 400);
    let len = data.len() as u64;
    let start = (0..)
        .filter(|&i| data[i..i + 4] == 0x1F43B675u32.to_be_bytes())
        .nth(2)
        .unwrap();
    data.drain(start - 40..start);
    let limits = Limits {
        read_chunk: 4096,
        ..Limits::default()
    };
    let (mut h, live) = open_with(MemSource::new(data, false), limits);
    assert_eq!(drain(&mut h, &live).1, Some(Error::Data));
    assert!(h.ctx.reader.stats.read_bytes < len / 4);
    let (rows, e) = drain(&mut h, &live);
    assert_eq!(e, None);
    assert_eq!(rows.last().unwrap().1, 399 * 40);
    h.close();
}

/// Where each Cluster of `data` starts.
fn cluster_starts(data: &[u8]) -> Vec<usize> {
    (0..data.len() - 4)
        .filter(|&i| data[i..i + 4] == 0x1F43B675u32.to_be_bytes())
        .collect()
}

/// [`cued`], with the Cues turned into a Void when `cues` is false.
fn five_keys(cues: bool) -> Vec<u8> {
    let mut data = cued(&[(0, 0)]);
    if !cues {
        for id in [CUES, SEEK_HEAD] {
            let at = data
                .windows(4)
                .rposition(|w| w == id.to_be_bytes())
                .unwrap();
            let size = u64::from_be_bytes(data[at + 4..at + 12].try_into().unwrap());
            data[at] = 0xEC;
            // The four-byte ID's place: a Void's one-byte ID and an eight-byte size, three bytes longer.
            data[at + 1..at + 9].copy_from_slice(&size_of_void(size).to_be_bytes());
            assert_eq!(data[at + 1], 1);
        }
    }
    data
}

/// The size field of a Void over an element with a four-byte ID and `size` bytes of data.
fn size_of_void(size: u64) -> u64 {
    ((size & ((1 << 56) - 1)) + 3) | (1 << 56)
}

/// Damage in a Cluster costs a seek past it no more than it costs playback: the walk for keyframes goes on at
/// the next Cluster. Without Cues (the scan) and past the last cue (the walk from there).
#[test]
fn a_seek_past_damage_lands() {
    // A keyframe every 200 ms, four Clusters of a second each.
    type Damage = fn(&mut Vec<u8>, &[usize]);
    let damages: [(&str, Damage); 12] = [
        ("cluster id", |d, c| d[c[1]..c[1] + 4].fill(0)),
        ("cluster size 0", |d, c| d[c[1] + 4] = 0),
        ("cluster size huge", |d, c| {
            d[c[1] + 4..c[1] + 12].copy_from_slice(&[1, 0, 1, 0, 0, 0, 0, 0])
        }),
        ("cluster size over the next", |d, c| d[c[1] + 10] += 4),
        ("cluster size small", |d, c| {
            d[c[1] + 10] = 0;
            d[c[1] + 11] = 100;
        }),
        ("zeros in the cluster", |d, c| {
            d[c[1] + 300..c[1] + 900].fill(0)
        }),
        ("bytes missing at the end", |d, c| {
            d.drain(c[2] - 50..c[2]);
        }),
        ("half missing", |d, c| {
            d.drain(c[1] + 3000..c[2]);
        }),
        ("a block over the rest of the file", |d, c| {
            // Its Cluster's size unknown, so nothing else tells.
            d[c[1] + 4..c[1] + 12].copy_from_slice(&[1, 255, 255, 255, 255, 255, 255, 255]);
            let b = (c[1]..).find(|&i| d[i..i + 2] == [0xA3, 1]).unwrap();
            d[b + 4] = 1;
        }),
        ("a block without a size", |d, c| {
            let b = (c[1]..).find(|&i| d[i..i + 2] == [0xA3, 1]).unwrap();
            d[b + 2..b + 9].fill(255);
        }),
        ("a cluster timestamp too large", |d, c| d[c[1] + 12 + 8] = 9),
        ("junk between clusters", |d, c| {
            let junk: Vec<u8> = (0..3000u32).map(|i| (i * 37 + 11) as u8).collect();
            d.splice(c[1]..c[1], junk);
        }),
    ];
    for cues in [false, true] {
        let whole = five_keys(cues);
        let starts = cluster_starts(&whole);
        assert_eq!(starts.len(), 4);
        for (what, damage) in damages {
            let mut data = whole.clone();
            damage(&mut data, &starts);
            for (req, want) in [
                (seek_to(700), 600),
                (seek_to(2500), 2400),
                (seek_to(3500), 3400),
                (seek_to(9999), 3800),
                (forward_to(2100), 2200),
                (forward_to(3500), 3600),
            ] {
                assert_eq!(landing(&data, &req), (0, want), "{what} {cues} {req:?}");
            }
            // Nothing after it.
            let (mut h, _) = open(data, false);
            assert_eq!(h.seek(&forward_to(5000)), Err(Error::Seek), "{what}");
        }
    }
}

/// A file cut off in its last Cluster ends there for a seek as for playback.
#[test]
fn a_seek_in_a_cut_off_file_lands() {
    for cues in [false, true] {
        let whole = five_keys(cues);
        let end = cluster_starts(&whole)[3];
        for cut in [1, 3, 8, 11, 12, 500, 3000] {
            let data = whole[..end + cut].to_vec();
            let last = if cut < 3000 { 2800 } else { 3000 };
            let (_, pts) = landing(&data, &seek_to(9999));
            assert!((last..=3400).contains(&pts), "{cut}: {pts}");
            assert_eq!(landing(&data, &forward_to(2100)), (0, 2200));
            let (mut h, _) = open(data, false);
            assert_eq!(h.seek(&forward_to(5000)), Err(Error::Seek), "{cut}");
        }
    }
}

/// Damage everywhere doesn't make a seek read the file over and over, and a read error in the search for the next
/// Cluster is still one.
#[test]
fn a_seek_over_much_damage_reads_on_once() {
    let mut data = file(&[], 2000);
    for at in cluster_starts(&data) {
        // The first block's size runs past its Cluster.
        let b = (at..).find(|&i| data[i..i + 2] == [0xA3, 1]).unwrap();
        data[b + 6] = 1;
    }
    let len = data.len() as u64;
    let limits = Limits {
        read_chunk: 4096,
        ..Limits::default()
    };
    let (mut h, _) = open_with(MemSource::new(data.clone(), false), limits);
    let before = h.ctx.reader.stats.read_bytes;
    assert_eq!(h.seek(&forward_to(60_000)), Err(Error::Seek));
    let read = h.ctx.reader.stats.read_bytes - before;
    // Each search moves back to just inside the damaged Cluster and rereads no more than a buffer from there.
    assert!(read < 2000 * 2 * 4096, "{read} of {len}");
    let src = MemSource::new(data, false);
    let fail = src.fail_later.clone();
    let (mut h, _) = open_with(src, limits);
    fail.set(Some((len / 2, len / 2 + 1)));
    assert_eq!(h.seek(&forward_to(60_000)), Err(Error::Io));
}

/// A read that fails while the getters read ahead is reported once, after the packets read before it; reading then goes on.
#[test]
fn a_failed_read_ahead_is_reported() {
    let data = file(&[], 60);
    let at = data.len() as u64 / 2;
    for forward in [false, true] {
        let mut src = MemSource::new(data.clone(), forward);
        src.fail = Some((at, at + 1));
        src.fail_once = true;
        let limits = Limits {
            read_chunk: 4096,
            ..Limits::default()
        };
        let (mut h, live) = open_with(src, limits);
        // The search for a keyframe that isn't there runs to the failure.
        h.timings();
        assert!(h.first_keyframe(7).is_none());
        let (rows, e) = drain(&mut h, &live);
        assert_eq!(e, Some(Error::Io));
        assert!(rows.len() > 10 && rows.len() < 120);
        let (rest, e) = drain(&mut h, &live);
        if forward {
            assert_eq!((rest.len(), e), (0, Some(Error::Seek)));
        } else {
            assert_eq!(e, None);
            assert!(
                rows.len() + rest.len() >= 118,
                "{} {}",
                rows.len(),
                rest.len()
            );
        }
        h.close();
        assert_eq!(live.get(), 0);
    }
    // A seek leaves the failure behind.
    let mut src = MemSource::new(data, false);
    src.fail = Some((at, at + 1));
    src.fail_once = true;
    let limits = Limits {
        read_chunk: 4096,
        ..Limits::default()
    };
    let (mut h, live) = open_with(src, limits);
    h.first_keyframe(7);
    h.seek(&seek_to(0)).unwrap();
    let (rows, e) = drain(&mut h, &live);
    assert_eq!((rows.len(), e), (120, None));
    h.close();
    assert_eq!(live.get(), 0);
}

/// The frames of one BlockGroup are limited together, not only each.
#[test]
fn a_block_group_is_limited_as_a_whole() {
    let limits = Limits {
        max_packet_bytes: 1000,
        ..Limits::default()
    };
    let parse = |each: usize| {
        // 16 fixed-size laces.
        let body = [vec![15u8], vec![7; 16 * each]].concat();
        let group = |rel, body: &[u8]| block_group(2, rel, 0x04, body, &[]);
        let data = mkv(&[
            info(1_000_000),
            tracks_of(&[video(1, &[]), pcm(2, &[])]),
            cluster(0, &[group(0, &body)]),
            cluster(1000, &[simple_block(2, 0, true, &[1; 8])]),
        ]);
        let (mut h, live) = open_with(MemSource::new(data, false), limits);
        let (first, e) = drain(&mut h, &live);
        let (rest, _) = drain(&mut h, &live);
        h.close();
        assert_eq!(live.get(), 0);
        (first.len(), e, rest.len())
    };
    assert_eq!(parse(60), (17, None, 0));
    assert_eq!(parse(200), (0, Some(Error::Data), 1));
}

/// A cue on a block that is no keyframe: a backward seek goes back to the keyframe before, a forward one on to the next.
#[test]
fn a_cue_on_a_block_that_is_no_keyframe() {
    // Keyframes every 200 ms, up to 3800.
    let data = cued(&[(0, 0), (440, 0), (1080, 1), (2000, 2), (3880, 3)]);
    for (req, want) in [
        (seek_to(500), 400),
        (seek_to(1100), 1000),
        (seek_to(1190), 1000),
        (seek_to(1300), 1200),
        (seek_to(2000), 2000),
        (seek_to(3880), 3800),
        (forward_to(300), 600),
        (forward_to(1001), 1200),
    ] {
        assert_eq!(landing(&data, &req), (0, want), "{req:?}");
    }
    // Nothing after it to land on: the last keyframe, unless that is before the range.
    assert_eq!(
        landing(
            &data,
            &SeekRequest {
                min_ts: 3500,
                ..forward_to(3850)
            }
        ),
        (0, 3800)
    );
    let (mut h, live) = open(data, false);
    // Nothing in the range at all: from the cue.
    h.seek(&SeekRequest {
        min_ts: 3850,
        ..forward_to(3850)
    })
    .unwrap();
    let (rows, e) = drain(&mut h, &live);
    assert_eq!((rows[0].1, rows.len(), e), (3880, 6, None));
    h.seek(&seek_to(0)).unwrap();
    assert_eq!(drain(&mut h, &live).0.len(), 200);
    h.close();
    assert_eq!(live.get(), 0);
}

/// A file that marks no keyframes plays from its cues.
#[test]
fn cues_without_keyframes_still_play() {
    let mut data = cued(&[(0, 0), (1000, 1), (2000, 2)]);
    let mut blocks = 0;
    for i in 0..data.len() - 13 {
        if data[i] == 0xA3 && data[i + 1] == 1 && data[i + 9] == 0x81 {
            data[i + 12] = 0;
            blocks += 1;
        }
    }
    assert_eq!(blocks, 100);
    let (mut h, live) = open(data, false);
    h.seek(&seek_to(2500)).unwrap();
    let (rows, e) = drain(&mut h, &live);
    assert_eq!((rows[0].1, rows.len(), e), (2000, 100, None));
    h.close();
    assert_eq!(live.get(), 0);
}

/// Cues that point at no Cluster: the Clusters near them, then a scan of the file, take their place.
#[test]
fn cues_at_no_cluster_still_land() {
    let whole = cued(&[(0, 0), (1000, 1), (2000, 2), (3000, 3)]);
    // Moves the position of the cues from the `first` on by three bytes.
    let moved = |first: usize, by: i64| {
        let mut data = whole.clone();
        let at: Vec<usize> = (0..data.len() - 9)
            .filter(|&i| data[i..i + 9] == [0xF1, 1, 0, 0, 0, 0, 0, 0, 8])
            .collect();
        assert_eq!(at.len(), 4);
        for &i in &at[first..] {
            let v = i64::from_be_bytes(data[i + 9..i + 17].try_into().unwrap()) + by;
            data[i + 9..i + 17].copy_from_slice(&v.to_be_bytes());
        }
        data
    };
    for (first, by) in [(0, 3), (0, 1 << 40), (2, 3), (3, -5)] {
        let data = moved(first, by);
        for (ts, want) in [(2500, 2400), (3000, 3000), (2000, 2000)] {
            let (_, at) = landing(&data, &seek_to(ts));
            // A good cue stands for its own block only.
            let cue = ts / 1000 * 1000;
            let good = (cue / 1000) < first as i64;
            assert_eq!(at, if good { cue } else { want }, "{first} {by} {ts}");
        }
    }
    assert_eq!(landing(&moved(0, 3), &forward_to(1300)), (0, 1400));
}

/// Checking a cue costs an ordinary seek no read.
#[test]
fn a_good_cue_is_not_read_twice() {
    let data = cued(&[(0, 0), (1000, 1), (2000, 2), (3000, 3)]);
    let limits = Limits {
        read_chunk: 512,
        ..Limits::default()
    };
    let (mut h, live) = open_with(MemSource::new(data, false), limits);
    h.seek(&seek_to(0)).unwrap();
    for ts in [2100, 1500, 2999] {
        let before = h.ctx.reader.stats.read_bytes;
        h.seek(&seek_to(ts)).unwrap();
        assert_eq!(h.ctx.reader.stats.read_bytes, before);
        let mut p = h.read_packet().unwrap().unwrap();
        assert_eq!(p.pts, ts / 1000 * 1000);
        free(p.data.take().unwrap());
        live.set(live.get() - 1);
        assert_eq!(h.ctx.reader.stats.read_bytes, before + 512);
    }
    h.close();
    assert_eq!(live.get(), 0);
}

/// Two files joined, the second's times running on: a forward seek past the first's last keyframe finds the
/// second's; a backward one stays in the first (both as FFmpeg 9.1).
#[test]
fn a_forward_seek_crosses_into_a_joined_file() {
    let parts = |from: u64| {
        let clusters =
            (0..3).map(|c| cluster(from + c * 1000, &[simple_block(1, 0, true, &[1; 50])]));
        let head = [info(1_000_000), tracks_of(&[video(1, &[])])];
        mkv(&head.into_iter().chain(clusters).collect::<Vec<_>>())
    };
    let late = [parts(0), parts(3000)].concat();
    let again = [parts(0), parts(0)].concat();
    let far = |ts| SeekRequest {
        min_ts: 1500,
        ..forward_to(ts)
    };
    for (data, req, want) in [
        (&late, far(2500), 3000),
        (&late, far(5000), 5000),
        (&late, far(9000), 5000),
        (&late, seek_to(4500), 2000),
        (&late, forward_to(900), 1000),
        (&again, far(2500), 2000),
        (&again, far(1900), 2000),
    ] {
        assert_eq!(landing(data, &req), (0, want), "{req:?}");
    }
}

/// A Matroska file of `n` Clusters of 20 kB and a second each from `from` s on: a video keyframe (but in the third of
/// every four Clusters), another block, and audio. `unknown`: Clusters without a size.
fn long_file(from: u64, n: u64, cues: bool, unknown: bool) -> Vec<u8> {
    let mut parts = vec![info(1_000_000), tracks_of(&[video(1, &[]), pcm(2, &[])])];
    let mut at = seek_head(&[(CUES, 0)]).len() + parts.concat().len();
    let mut points = Vec::new();
    for i in 0..n {
        let time = (from + i) * 1000;
        let key = i % 4 != 2;
        let mut c = cluster(
            time,
            &[
                simple_block(2, 0, true, &[0; 192]),
                simple_block(1, 40, key, &[i as u8; 10_000]),
                simple_block(1, 80, false, &[i as u8; 10_000]),
            ],
        );
        if unknown {
            c[4..12].copy_from_slice(&[1, 255, 255, 255, 255, 255, 255, 255]);
        }
        if key {
            let place = [uint_el(0xF7, 1), uint_el(0xF1, at as u64)].concat();
            points.extend(el(
                0xBB,
                &[uint_el(0xB3, time + 40), el(0xB7, &place)].concat(),
            ));
        }
        at += c.len();
        parts.push(c);
    }
    if cues {
        parts.push(el(CUES, &points));
        parts.insert(0, seek_head(&[(CUES, at)]));
    } else {
        parts.insert(0, el(0xEC, &[0; 40]));
    }
    mkv(&parts)
}

/// The walk to a keyframe stops after 64 kB, three Clusters of [`long_file`].
fn short_walk() -> Limits {
    Limits {
        read_chunk: 4096,
        max_key_walk_bytes: 64 << 10,
        ..Limits::default()
    }
}

/// The first packet of a seek, or its error, and the bytes read for the seek.
fn seek_in(h: &mut Handle, live: &Rc<Cell<i64>>, req: &SeekRequest) -> (Result<i64>, u64) {
    let before = h.ctx.reader.stats.read_bytes;
    let seek = h.seek(req);
    let read = h.ctx.reader.stats.read_bytes - before;
    let first = seek.map(|()| {
        let mut p = h.read_packet().unwrap().unwrap();
        free(p.data.take().unwrap());
        live.set(live.get() - 1);
        assert!(p.key(), "{req:?}");
        p.pts
    });
    (first, read)
}

/// Seeks far into joined files, further than the walk over block headers may go: forward ones from anywhere, and
/// backward ones once playback or a seek has come to the file. With Cues in each of the files and without, reading
/// a small part of the file once and next to nothing from then on.
#[test]
fn seeks_far_into_joined_files() {
    for cues in [false, true] {
        let files = [(0, 20), (20, 200), (220, 100)].map(|(at, n)| long_file(at, n, cues, false));
        let data = files.concat();
        let last = (319 * 1000 + 40, 319 * 1000 + 1040);
        let seeks = [
            (forward_to(150_000), Ok(151_040), true),
            (forward_to(151_500), Ok(152_040), false),
            (seek_to(150_500), Ok(149_040), false),
            (seek_to(152_500), Ok(152_040), false),
            (seek_to(20_030), Ok(19_040), false),
            (forward_to(300_000), Ok(300_040), true),
            (seek_to(301_000), Ok(300_040), false),
            (seek_to(170_000), Ok(169_040), false),
            (seek_to(10_500), Ok(9_040), false),
            (forward_to(last.0 + 5), Ok(last.0), false),
            (forward_to(last.1 + 100_000), Err(Error::Seek), false),
            (seek_to(i64::MAX / 2), Ok(last.0), false),
        ];
        let (mut h, live) = open_with(MemSource::new(data.clone(), false), short_walk());
        for (req, want, first) in &seeks {
            let (got, read) = seek_in(&mut h, &live, req);
            assert_eq!(got, *want, "{cues} {req:?}");
            let limit = match (cues, first) {
                (false, true) => 160 * 4096 + (100 << 10),
                _ => 120 << 10,
            };
            assert!(read < limit, "{cues} {req:?}: {read} of {}", data.len());
        }
        // Each on its own: a backward one stays in the files come to.
        for (req, want, _) in &seeks {
            let (mut h, live) = open_with(MemSource::new(data.clone(), false), short_walk());
            let (got, _) = seek_in(&mut h, &live, req);
            let own = if req.max_ts == i64::MAX {
                *want
            } else {
                Ok(want.unwrap_or(0).min(19_040))
            };
            assert_eq!(got, own, "{cues} {req:?}");
        }
        // Playback comes to it too.
        let (mut h, live) = open_with(MemSource::new(data.clone(), false), short_walk());
        loop {
            let mut p = h.read_packet().unwrap().unwrap();
            let pts = p.pts;
            free(p.data.take().unwrap());
            live.set(live.get() - 1);
            if pts >= 100_000 {
                break;
            }
        }
        assert_eq!(seek_in(&mut h, &live, &seek_to(95_000)).0, Ok(93_040));
        assert_eq!(seek_in(&mut h, &live, &seek_to(15_100)).0, Ok(15_040));
    }
}

/// Times that start over in the joined file: backward seeks stay in the first; a forward one past it finds the
/// keyframe in the second.
#[test]
fn seeks_in_joined_files_that_start_over() {
    for cues in [false, true] {
        let data = [long_file(0, 20, cues, false), long_file(0, 60, cues, false)].concat();
        let (mut h, live) = open_with(MemSource::new(data, false), short_walk());
        for (req, want) in [
            (forward_to(10_100), Ok(11_040)),
            (seek_to(10_100), Ok(9_040)),
            (forward_to(40_100), Ok(41_040)),
            (seek_to(40_500), Ok(19_040)),
            (seek_to(15_100), Ok(15_040)),
            (forward_to(70_000), Err(Error::Seek)),
        ] {
            assert_eq!(seek_in(&mut h, &live, &req).0, want, "{cues} {req:?}");
        }
    }
}

/// Joined files with something wrong: Cues that point nowhere, a damaged Cluster on the way, no Cluster sizes
/// (which end the search at the cap), a first file that says it is longer or shorter, a second one cut off.
#[test]
fn seeks_into_damaged_joined_files() {
    let first = long_file(0, 20, false, false);
    let plain = long_file(20, 100, false, false);
    let starts = cluster_starts(&plain);
    let at = first.len();
    let land = |data: Vec<u8>, req: SeekRequest| {
        let (mut h, live) = open_with(MemSource::new(data, false), short_walk());
        seek_in(&mut h, &live, &req).0
    };
    let mut bad_cues = long_file(20, 100, true, false);
    let cue = bad_cues
        .windows(4)
        .rposition(|w| w == CUES.to_be_bytes())
        .unwrap();
    for i in cue..bad_cues.len() - 9 {
        if bad_cues[i..i + 2] == [0xF1, 1] {
            bad_cues[i + 16] ^= 0x15;
        }
    }
    let damaged = |f: &dyn Fn(&mut Vec<u8>)| {
        let mut data = [first.clone(), plain.clone()].concat();
        f(&mut data);
        data
    };
    for (what, data) in [
        ("cues", [first.clone(), bad_cues].concat()),
        ("id", damaged(&|d| d[at + starts[30]] = 0)),
        ("size", damaged(&|d| d[at + starts[30] + 10] = 0)),
        ("huge", damaged(&|d| d[at + starts[30] + 5] = 1)),
        (
            "missing",
            damaged(&|d| _ = d.drain(at + starts[30] - 99..at + starts[30])),
        ),
        (
            "junk",
            damaged(&|d| _ = d.splice(at + starts[30]..at + starts[30], [0; 999])),
        ),
        ("cut off", damaged(&|d| d.truncate(at + starts[95]))),
    ] {
        assert_eq!(
            land(data.clone(), forward_to(100_100)),
            Ok(101_040),
            "{what}"
        );
        assert_eq!(
            land(data.clone(), forward_to(119_500)),
            Err(Error::Seek),
            "{what}"
        );
    }
    let unknown = long_file(20, 100, false, true);
    let data = [first.clone(), unknown].concat();
    assert_eq!(land(data.clone(), forward_to(21_500)), Ok(23_040));
    assert_eq!(land(data, forward_to(100_100)), Err(Error::Seek));
    let data = [long_file(0, 20, false, true), plain.clone()].concat();
    assert_eq!(land(data, forward_to(100_100)), Ok(101_040));
}

/// Nothing is read for joined files in a file that has none.
#[test]
fn one_file_alone_is_searched_no_further() {
    for cues in [false, true] {
        let data = long_file(0, 100, cues, false);
        let mut h = open_with(MemSource::new(data, false), short_walk()).0;
        _ = h.seek(&seek_to(0));
        let before = h.ctx.reader.stats.read_bytes;
        assert_eq!(h.seek(&forward_to(101_000)), Err(Error::Seek));
        assert!(h.ctx.reader.stats.read_bytes - before < 8 * 4096);
    }
}

/// Audio stored ahead of the first keyframe comes with a seek to the start, with Cues and without; before later
/// keyframes it is dropped (as FFmpeg 9.1).
#[test]
fn a_seek_to_the_start_keeps_the_audio_before_the_keyframe() {
    let audio = |rel| simple_block(2, rel, true, &[1; 192]);
    let key = |rel| simple_block(1, rel, true, &[2; 50]);
    let clusters = [
        cluster(
            0,
            &[
                audio(0),
                audio(20),
                simple_block(1, 0, false, &[9; 9]),
                key(10),
                audio(40),
            ],
        ),
        cluster(1000, &[audio(0), audio(20), key(10), audio(40)]),
    ];
    let head = [info(1_000_000), tracks_of(&[video(1, &[]), pcm(2, &[])])];
    let parts: Vec<Vec<u8>> = head.into_iter().chain(clusters).collect();
    let point = |time, at: usize| {
        let place = [uint_el(0xF7, 1), uint_el(0xF1, at as u64)].concat();
        el(0xBB, &[uint_el(0xB3, time), el(0xB7, &place)].concat())
    };
    let sh = seek_head(&[(CUES, 0)]).len();
    let at = |n: usize| sh + parts[..n].concat().len();
    let cues = el(CUES, &[point(10, at(2)), point(1010, at(3))].concat());
    let with = mkv(&[seek_head(&[(CUES, at(4))]), parts.concat(), cues]);
    for data in [mkv(&parts), with] {
        let after = |req: SeekRequest| {
            let (mut h, live) = open(data.clone(), false);
            h.seek(&req).unwrap();
            let (rows, _) = drain(&mut h, &live);
            h.close();
            assert_eq!(live.get(), 0);
            rows.iter().map(|r| (r.0, r.1)).collect::<Vec<_>>()
        };
        let second = [(0, 1010), (1, 1040)];
        let first = [
            (1, 20),
            (0, 10),
            (1, 40),
            (1, 1000),
            (1, 1020),
            (0, 1010),
            (1, 1040),
        ];
        assert_eq!(after(seek_to(0)), first);
        assert_eq!(after(seek_to(500)), first);
        assert_eq!(after(forward_to(0)), first);
        assert_eq!(after(forward_to(11)), second);
        assert_eq!(after(seek_to(1500)), second);
    }
}
