//! Unit tests of the demux layer: in-memory sources (seekable and forward-only), a counting allocator, and
//! synthetic Matroska files built here.

mod mkv_spec;

use super::demuxer::{Kind, NOPTS, Packet, SeekRequest};
use super::handle::Handle;
use super::io::{Error, Limits, Mem, PADDING, PacketAlloc, Result, Source};
use super::mkv::nearest_ratio;
use std::cell::Cell;
use std::ptr::NonNull;
use std::rc::Rc;

/// In-memory source. Forward-only mode fails any read below the end of the previous one.
pub struct MemSource {
    pub data: Rc<Vec<u8>>,
    pub forward: bool,
    pub at: u64,
    /// Fail reads touching [from, to); once only when fail_once.
    pub fail: Option<(u64, u64)>,
    pub fail_once: bool,
    /// Like `fail`, settable after open through a clone of the Rc.
    pub fail_later: Rc<Cell<Option<(u64, u64)>>>,
    pub backward: Rc<Cell<u32>>,
}

impl MemSource {
    pub fn new(data: Vec<u8>, forward: bool) -> Self {
        Self {
            data: Rc::new(data),
            forward,
            at: 0,
            fail: None,
            fail_once: false,
            fail_later: Rc::new(Cell::new(None)),
            backward: Rc::new(Cell::new(0)),
        }
    }
}

impl Source for MemSource {
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> Result<usize> {
        if self.forward && offset < self.at {
            self.backward.set(self.backward.get() + 1);
            return Err(Error::Io);
        }
        if let Some((a, b)) = self.fail_later.get()
            && offset < b
            && offset + buf.len() as u64 > a
        {
            return Err(Error::Io);
        }
        if let Some((a, b)) = self.fail
            && offset < b
            && offset + buf.len() as u64 > a
        {
            if self.fail_once {
                self.fail = None;
            }
            return Err(Error::Io);
        }
        let len = self.data.len() as u64;
        let start = offset.min(len) as usize;
        let n = buf.len().min(self.data.len() - start);
        buf[..n].copy_from_slice(&self.data[start..start + n]);
        self.at = offset + n as u64;
        Ok(n)
    }
    fn size(&self) -> Option<u64> {
        (!self.forward).then_some(self.data.len() as u64)
    }
    fn seekable(&self) -> bool {
        !self.forward
    }
}

/// Allocator over Box<[u8]> that counts live blocks (leak check).
pub struct CountingAlloc {
    pub live: Rc<Cell<i64>>,
}

impl PacketAlloc for CountingAlloc {
    fn alloc(&mut self, len: usize) -> Option<Mem> {
        let b: Box<[u8]> = vec![0xA5u8; len + PADDING].into_boxed_slice();
        let raw = Box::into_raw(b) as *mut u8;
        self.live.set(self.live.get() + 1);
        Some(Mem {
            ptr: NonNull::new(raw)?,
            len,
            token: raw as *mut _,
        })
    }
    fn release(&mut self, mem: Mem) {
        free(mem);
        self.live.set(self.live.get() - 1);
    }
}

pub fn free(mem: Mem) {
    let slice = std::ptr::slice_from_raw_parts_mut(mem.ptr.as_ptr(), mem.len + PADDING);
    // SAFETY: made by CountingAlloc::alloc from a Box<[u8]> of exactly this length.
    drop(unsafe { Box::from_raw(slice) });
}

pub fn open(data: Vec<u8>, forward: bool) -> (Handle, Rc<Cell<i64>>) {
    open_with(MemSource::new(data, forward), Limits::default())
}

pub fn open_with(src: MemSource, limits: Limits) -> (Handle, Rc<Cell<i64>>) {
    let live = Rc::new(Cell::new(0));
    let h = Handle::open(
        Box::new(src),
        Box::new(CountingAlloc { live: live.clone() }),
        limits,
        1,
    )
    .expect("open");
    (h, live)
}

/// (track, pts, duration, size, key, crc-ish sum) of every packet until EOF or an error.
pub type Row = (u32, i64, i64, usize, bool, u64);

pub fn row(p: &Packet) -> Row {
    let sum = p.data.as_ref().map_or(0, |m| {
        m.data()
            .iter()
            .fold(0u64, |a, &b| a.wrapping_mul(31).wrapping_add(b as u64))
    });
    (p.track, p.pts, p.duration, p.size(), p.key(), sum)
}

pub fn drain(h: &mut Handle, live: &Rc<Cell<i64>>) -> (Vec<Row>, Option<Error>) {
    let mut out = Vec::new();
    loop {
        match h.read_packet() {
            Ok(Some(mut p)) => {
                out.push(row(&p));
                if let Some(m) = p.data.take() {
                    free(m);
                    live.set(live.get() - 1);
                }
            }
            Ok(None) => return (out, None),
            Err(e) => return (out, Some(e)),
        }
    }
}

// ---- A tiny Matroska writer for synthetic files ----

pub fn el(id: u32, body: &[u8]) -> Vec<u8> {
    let mut v = Vec::new();
    let idb = id.to_be_bytes();
    let skip = idb.iter().position(|&b| b != 0).unwrap_or(3);
    v.extend_from_slice(&idb[skip..]);
    v.push(0x01); // 8-byte size
    v.extend_from_slice(&(body.len() as u64).to_be_bytes()[1..]);
    v.extend_from_slice(body);
    v
}

pub fn uint_el(id: u32, x: u64) -> Vec<u8> {
    el(id, &x.to_be_bytes())
}

pub fn str_el(id: u32, s: &str) -> Vec<u8> {
    el(id, s.as_bytes())
}

pub fn simple_block(track: u8, rel: i16, key: bool, payload: &[u8]) -> Vec<u8> {
    let mut b = vec![0x80 | track];
    b.extend_from_slice(&rel.to_be_bytes());
    b.push(if key { 0x80 } else { 0 });
    b.extend_from_slice(payload);
    el(0xA3, &b)
}

/// Video track 1 (V_MPEG4/ISO/AVC, 40 ms) and audio track 2 (A_PCM/INT/LIT 48 kHz stereo 16-bit).
pub fn tracks() -> Vec<u8> {
    let v = [
        uint_el(0xD7, 1),
        uint_el(0x83, 1),
        str_el(0x86, "V_MPEG4/ISO/AVC"),
        uint_el(0x23E383, 40_000_000),
        el(0xE0, &[uint_el(0xB0, 64), uint_el(0xBA, 48)].concat()),
    ]
    .concat();
    let a = [
        uint_el(0xD7, 2),
        uint_el(0x83, 2),
        str_el(0x86, "A_PCM/INT/LIT"),
        str_el(0x22B59C, "fre"),
        el(
            0xE1,
            &[
                el(0xB5, &48000f64.to_be_bytes()),
                uint_el(0x9F, 2),
                uint_el(0x6264, 16),
            ]
            .concat(),
        ),
    ]
    .concat();
    el(0x1654AE6B, &[el(0xAE, &v), el(0xAE, &a)].concat())
}

pub fn cluster(ts: u64, blocks: &[Vec<u8>]) -> Vec<u8> {
    let mut b = uint_el(0xE7, ts);
    for x in blocks {
        b.extend_from_slice(x);
    }
    el(0x1F43B675, &b)
}

/// EBML header + Segment(Info, Tracks, extra, clusters) with `n` clusters of one video key + one audio block.
pub fn file(extra: &[u8], n: u64) -> Vec<u8> {
    let header = el(0x1A45DFA3, &str_el(0x4282, "matroska"));
    let info = el(0x1549A966, &uint_el(0x2AD7B1, 1_000_000));
    let mut seg = [info, tracks(), extra.to_vec()].concat();
    for c in 0..n {
        let v: Vec<u8> = (0..100u8).map(|i| i.wrapping_add(c as u8)).collect();
        seg.extend(cluster(
            c * 40,
            &[
                simple_block(1, 0, true, &v),
                simple_block(2, 0, true, &[c as u8; 192]),
            ],
        ));
    }
    [header, el(0x18538067, &seg)].concat()
}

#[test]
fn synthetic_file_reads_in_order() {
    let (mut h, live) = open(file(&[], 5), false);
    assert_eq!(h.tracks().len(), 2);
    assert_eq!(&h.tracks()[1].language[..3], b"fre");
    assert_eq!(&h.tracks()[0].language[..3], b"eng");
    let (rows, err) = drain(&mut h, &live);
    assert_eq!(err, None);
    assert_eq!(rows.len(), 10);
    assert_eq!(rows[2].0, 0);
    assert_eq!(rows[2].1, 40);
    // PCM duration from the size: 192 bytes / 4 = 48 samples = 1 ms.
    assert_eq!(rows[1].2, 1);
    h.close();
    assert_eq!(live.get(), 0);
}

#[test]
fn forward_only_equals_seekable() {
    let data = file(&[], 7);
    let (mut a, la) = open(data.clone(), false);
    let (mut b, lb) = open(data, true);
    assert_eq!(drain(&mut a, &la), drain(&mut b, &lb));
    assert_eq!(
        b.seek(&SeekRequest {
            track: None,
            min_ts: i64::MIN,
            ts: 0,
            max_ts: 0,
            any: false
        }),
        Err(Error::Seek)
    );
}

#[test]
fn seek_without_cues_scans_clusters() {
    let (mut h, live) = open(file(&[], 6), false);
    let req = SeekRequest {
        track: None,
        min_ts: i64::MIN,
        ts: 130,
        max_ts: 130,
        any: false,
    };
    h.seek(&req).unwrap();
    let (rows, _) = drain(&mut h, &live);
    assert_eq!(rows[0].0, 0);
    assert_eq!(rows[0].1, 120);
    h.close();
    assert_eq!(live.get(), 0);
}

#[test]
fn io_error_is_not_eof_and_reset_resyncs() {
    let data = file(&[], 60);
    let len = data.len() as u64;
    let mut src = MemSource::new(data, false);
    src.fail = Some((len / 2, len / 2 + 1));
    src.fail_once = true;
    let (mut h, live) = open_with(
        src,
        Limits {
            read_chunk: 4096,
            ..Limits::default()
        },
    );
    let (rows, err) = drain(&mut h, &live);
    assert_eq!(err, Some(Error::Io));
    assert!(rows.len() > 10 && rows.len() < 120);
    // After reset the walk resumes at the next cluster after the last complete block: nothing is lost but
    // the cluster holding the failed byte.
    h.reset();
    let (rest, err) = drain(&mut h, &live);
    assert_eq!(err, None);
    assert!(
        rows.len() + rest.len() >= 118 && rows.len() + rest.len() <= 120,
        "{} + {}",
        rows.len(),
        rest.len()
    );
    // Nothing is delivered twice: pts strictly increase per track across the error.
    for t in 0..2 {
        let pts: Vec<i64> = rows
            .iter()
            .chain(&rest)
            .filter(|r| r.0 == t)
            .map(|r| r.1)
            .collect();
        assert!(pts.windows(2).all(|w| w[0] < w[1]));
    }
    assert_eq!(rest.last().map(|r| r.1), Some(59 * 40));
    h.close();
    assert_eq!(live.get(), 0);
}

#[test]
fn corrupt_block_resyncs_at_next_cluster() {
    let mut data = file(&[], 6);
    // Break the third cluster's first SimpleBlock size field into an overrun.
    let c = data
        .windows(4)
        .enumerate()
        .filter(|(_, w)| *w == [0x1F, 0x43, 0xB6, 0x75])
        .nth(2)
        .unwrap()
        .0;
    let sb = c + 12 + 17; // cluster header (12), Timestamp (17)
    assert_eq!(data[sb], 0xA3);
    data[sb + 1] = 0x01;
    data[sb + 2..sb + 9].copy_from_slice(&[0xFF; 7]);
    let (mut h, live) = open(data, false);
    let mut rows = Vec::new();
    let mut errors = 0;
    loop {
        match h.read_packet() {
            Ok(Some(mut p)) => {
                rows.push(row(&p));
                free(p.data.take().unwrap());
                live.set(live.get() - 1);
            }
            Ok(None) => break,
            Err(Error::Data) => errors += 1,
            Err(e) => panic!("{e:?}"),
        }
        assert!(errors < 5);
    }
    assert_eq!(errors, 1);
    assert_eq!(rows.len(), 10);
    assert_eq!(h.ctx.reader.stats.resyncs, 1);
}

#[test]
fn packet_limit_skips_the_block() {
    let (mut h, live) = open_with(
        MemSource::new(file(&[], 3), false),
        Limits {
            max_packet_bytes: 150,
            ..Limits::default()
        },
    );
    let mut kinds = Vec::new();
    loop {
        match h.read_packet() {
            Ok(Some(mut p)) => {
                kinds.push(p.track);
                if let Some(m) = p.data.take() {
                    free(m);
                    live.set(live.get() - 1);
                }
            }
            Ok(None) => break,
            Err(e) => {
                assert_eq!(e, Error::Limit);
                kinds.push(99);
            }
        }
    }
    // Video (100 bytes) passes, audio (192 bytes) is over the limit.
    assert_eq!(kinds, [0, 99, 0, 99, 0, 99]);
}

#[test]
fn discard_skips_without_allocation_and_counts() {
    let (mut h, live) = open(file(&[], 4), false);
    h.set_discard(1, true);
    let (rows, _) = drain(&mut h, &live);
    assert!(rows.iter().all(|r| r.0 == 0));
    assert_eq!(rows.len(), 4);
    assert_eq!(h.ctx.reader.stats.dropped, 4);
}

#[test]
fn start_times_and_first_keyframe_stay_queued() {
    let (mut h, live) = open(file(&[], 4), false);
    let (starts, fmt) = h.starts().clone();
    assert_eq!(starts, vec![0, 0]);
    assert_eq!(fmt, 0);
    let reads = h.ctx.reader.stats.read_calls;
    assert_eq!(h.first_keyframe(0).map(<[u8]>::len), Some(100));
    let (rows, _) = drain(&mut h, &live);
    assert_eq!(rows.len(), 8);
    assert_eq!(h.ctx.reader.stats.read_calls, reads);
    assert_eq!(h.tracks()[0].kind, Kind::Video);
    assert_ne!(starts[0], NOPTS);
}

/// A film as `file`, with a third track of picture subtitles whose first packet comes after 60 clusters, and an
/// attachment of a kind FFmpeg has no codec for.
fn file_with_a_late_subtitle() -> Vec<u8> {
    let subtitle = [
        uint_el(0xD7, 3),
        uint_el(0x83, 0x11),
        str_el(0x86, "S_HDMV/PGS"),
    ]
    .concat();
    let attachment = el(
        0x1941A469,
        &el(
            0x61A7,
            &[
                str_el(0x466E, "notes.txt"),
                str_el(0x4660, "application/x-notes"),
                el(0x465C, b"notes"),
            ]
            .concat(),
        ),
    );
    // Tracks is a master element: its body is followed by one more TrackEntry.
    let mut tracks = tracks();
    let body = tracks.split_off(4 + 8);
    let tracks = el(0x1654AE6B, &[body, el(0xAE, &subtitle)].concat());
    let mut segment = [
        el(0x1549A966, &uint_el(0x2AD7B1, 1_000_000)),
        tracks,
        attachment,
    ]
    .concat();
    for index in 0..80 {
        let mut blocks = vec![
            simple_block(1, 0, true, &[7; 100]),
            simple_block(2, 0, true, &[0; 192]),
        ];
        if index == 60 {
            // A display set begins with its presentation composition segment: 1920x1080.
            let set = [0x16, 0, 11, 0x07, 0x80, 0x04, 0x38, 0x10, 0, 0, 0, 0, 0, 0];
            blocks.push(simple_block(3, 0, true, &set));
        }
        segment.extend(cluster(index * 40, &blocks));
    }
    [
        el(0x1A45DFA3, &str_el(0x4282, "matroska")),
        el(0x18538067, &segment),
    ]
    .concat()
}

/// FFmpeg reads on until a picture subtitle track has a packet, and to its bounds for an attachment it has no codec
/// for: up to 5 MB of a film before it can start. Playback needs neither.
#[test]
fn opening_reads_on_for_a_late_subtitle_only_to_compare_with_ffmpeg() {
    let read = |whole_probe| {
        let limits = Limits {
            read_chunk: 4096,
            whole_probe,
            ..Limits::default()
        };
        let source = MemSource::new(file_with_a_late_subtitle(), false);
        let (mut h, live) = open_with(source, limits);
        let kinds: Vec<Kind> = h.tracks().iter().map(|t| t.kind).collect();
        assert_eq!(
            kinds,
            [Kind::Video, Kind::Audio, Kind::Subtitle, Kind::Attachment]
        );
        let timings = h.timings().clone();
        let bytes = h.ctx.reader.stats.read_bytes;
        let (rows, _) = drain(&mut h, &live);
        assert_eq!(rows.len(), 161);
        (timings, bytes)
    };
    let (played, few) = read(false);
    let (compared, all) = read(true);
    assert_eq!(played.size[2], None);
    assert_eq!(compared.size[2], Some((1920, 1080)));
    assert!(few <= 8192, "{few} bytes");
    assert!(all > 4 * few, "{all} bytes");
    // The film's own start and length are the same; the subtitle's is the film's until its first packet is read.
    assert_eq!(played.starts.1, compared.starts.1);
    assert_eq!(played.starts.0, [0, 0, 0, 0]);
    assert_eq!(compared.starts.0[..3], [0, 0, 60 * 40]);
    assert_eq!(played.format_duration, compared.format_duration);
}

#[test]
fn attachments_are_lazy_and_cover_art_readable() {
    let font = vec![7u8; 5000];
    let jpeg = vec![0xFFu8, 0xD8, 1, 2, 3];
    let att = el(
        0x1941A469,
        &[
            el(
                0x61A7,
                &[
                    str_el(0x466E, "a.ttf"),
                    str_el(0x4660, "font/ttf"),
                    el(0x465C, &font),
                ]
                .concat(),
            ),
            el(
                0x61A7,
                &[
                    str_el(0x466E, "cover.jpg"),
                    str_el(0x4660, "image/jpeg"),
                    el(0x465C, &jpeg),
                ]
                .concat(),
            ),
        ]
        .concat(),
    );
    for forward in [false, true] {
        let (mut h, live) = open(file(&att, 3), forward);
        let t = h.tracks();
        assert_eq!(t.len(), 4);
        assert_eq!(t[2].kind, Kind::Attachment);
        assert_eq!(t[2].attachment_size, 5000);
        assert_eq!(t[3].kind, Kind::Video);
        assert_eq!(t[3].codec_name, c"mjpeg");
        let mut buf = [0u8; 5];
        // In the header buffer on both kinds of source (the file is small).
        assert_eq!(h.demux.read_attachment(&mut h.ctx, 3, 0, &mut buf), Ok(5));
        assert_eq!(buf, jpeg[..]);
        let (rows, err) = drain(&mut h, &live);
        assert_eq!((rows.len(), err), (6, None));
    }
}

// ---- Regressions (review of the first version) ----

/// EBML header + Segment(Info, the given Tracks element, clusters).
fn segment(tracks: Vec<u8>, clusters: &[Vec<u8>]) -> Vec<u8> {
    let header = el(0x1A45DFA3, &str_el(0x4282, "matroska"));
    let info = el(0x1549A966, &uint_el(0x2AD7B1, 1_000_000));
    let seg = [vec![info, tracks], clusters.to_vec()].concat().concat();
    [header, el(0x18538067, &seg)].concat()
}

/// One A_PCM/INT/LIT track (number 1) with the given BitDepth and Channels.
fn pcm_track(bit_depth: u64, channels: u64) -> Vec<u8> {
    let a = [
        uint_el(0xD7, 1),
        uint_el(0x83, 2),
        str_el(0x86, "A_PCM/INT/LIT"),
        el(
            0xE1,
            &[
                el(0xB5, &48000f64.to_be_bytes()),
                uint_el(0x9F, channels),
                uint_el(0x6264, bit_depth),
            ]
            .concat(),
        ),
    ]
    .concat();
    el(0x1654AE6B, &el(0xAE, &a))
}

/// Reads to the end, collecting rows and every error (stops after 16 errors).
fn drain_errors(h: &mut Handle, live: &Rc<Cell<i64>>) -> (Vec<Row>, Vec<Error>) {
    let (mut rows, mut errors) = (Vec::new(), Vec::new());
    while errors.len() < 16 {
        match h.read_packet() {
            Ok(Some(mut p)) => {
                rows.push(row(&p));
                if let Some(m) = p.data.take() {
                    free(m);
                    live.set(live.get() - 1);
                }
            }
            Ok(None) => break,
            Err(e) => errors.push(e),
        }
    }
    (rows, errors)
}

fn seek_to(ts: i64) -> SeekRequest {
    SeekRequest {
        track: None,
        min_ts: i64::MIN,
        ts,
        max_ts: ts,
        any: false,
    }
}

/// Finding 1: an index error during seek (an IO error, or E_LIMIT partway through the one-time cluster
/// scan) leaves the handle reading on exactly where it was.
#[test]
fn failed_seek_keeps_the_read_position() {
    let data = file(&[], 60);
    let len = data.len() as u64;
    let (mut whole, lw) = open(data.clone(), false);
    let (all, _) = drain(&mut whole, &lw);
    for (io_fail, max_index_entries, want) in
        [(true, 1 << 20, Error::Io), (false, 40, Error::Limit)]
    {
        let mut src = MemSource::new(data.clone(), false);
        if io_fail {
            src.fail = Some((len - 200, len - 199));
            src.fail_once = true;
        }
        let (mut h, live) = open_with(
            src,
            Limits {
                read_chunk: 4096,
                max_index_entries,
                ..Limits::default()
            },
        );
        let mut head = Vec::new();
        for _ in 0..5 {
            let mut p = h.read_packet().unwrap().unwrap();
            head.push(row(&p));
            free(p.data.take().unwrap());
            live.set(live.get() - 1);
        }
        assert_eq!(h.seek(&seek_to(2000)), Err(want));
        let (rest, err) = drain(&mut h, &live);
        assert_eq!(err, None);
        assert_eq!([head, rest].concat(), all, "{want:?}");
        h.close();
        assert_eq!(live.get(), 0);
    }
}

/// Finding 1: a cut-off index during seek is E_DATA, never EOF (which the ABI would report as success), and
/// the read position is kept.
#[test]
fn seek_on_a_cut_off_index_is_data_not_eof() {
    let data = file(&[], 8);
    // Cut the last cluster inside its Timestamp payload: the scan's read of it ends early.
    let c = data
        .windows(4)
        .rposition(|w| w == [0x1F, 0x43, 0xB6, 0x75])
        .unwrap();
    let cut = data[..c + 12 + 9 + 3].to_vec();
    let (mut whole, lw) = open(cut.clone(), false);
    let (all, _) = drain_errors(&mut whole, &lw);
    let (mut h, live) = open(cut, false);
    let mut p = h.read_packet().unwrap().unwrap();
    let first = row(&p);
    free(p.data.take().unwrap());
    live.set(live.get() - 1);
    assert_eq!(h.seek(&seek_to(200)), Err(Error::Data));
    let (rest, _) = drain_errors(&mut h, &live);
    assert_eq!([vec![first], rest].concat(), all);
    h.close();
    assert_eq!(live.get(), 0);
}

/// Finding 2: track -1 skips a discarded video track; an explicit discarded track is E_ARG; discarding the
/// track a seek waits on ends the wait.
#[test]
fn seek_ignores_discarded_tracks() {
    let (mut h, live) = open(file(&[], 6), false);
    h.set_discard(0, true);
    h.seek(&seek_to(80)).unwrap();
    let (rows, err) = drain(&mut h, &live);
    assert_eq!(err, None);
    assert_eq!(
        rows.iter().map(|r| r.1).collect::<Vec<_>>(),
        [80, 120, 160, 200]
    );
    assert!(rows.iter().all(|r| r.0 == 1));
    let explicit = SeekRequest {
        track: Some(0),
        ..seek_to(80)
    };
    assert_eq!(h.seek(&explicit), Err(Error::Arg));

    let (mut h, live) = open(file(&[], 6), false);
    h.seek(&seek_to(80)).unwrap();
    h.set_discard(0, true);
    let (rows, _) = drain(&mut h, &live);
    assert_eq!(rows.len(), 4);
    h.close();
    assert_eq!(live.get(), 0);
}

/// Finding 3: forward-only, a bad block read straight into packet memory (no longer in the buffer) is E_DATA
/// and the walk resyncs forward at the next cluster, as on a seekable source (no E_SEEK).
#[test]
fn forward_only_resyncs_after_a_bad_large_block() {
    let enc = el(0x6D80, &el(0x6240, &el(0x5034, &uint_el(0x4254, 0))));
    let v = [
        uint_el(0xD7, 1),
        uint_el(0x83, 1),
        str_el(0x86, "V_MPEG4/ISO/AVC"),
        enc,
        el(0xE0, &[uint_el(0xB0, 64), uint_el(0xBA, 48)].concat()),
    ]
    .concat();
    let tracks = el(0x1654AE6B, &el(0xAE, &v));
    let mut seed = 1u32;
    let clusters: Vec<Vec<u8>> = (0..6u64)
        .map(|c| {
            let raw: Vec<u8> = (0..12_000)
                .map(|_| {
                    seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
                    (seed >> 16) as u8
                })
                .collect();
            let mut z = miniz_oxide::deflate::compress_to_vec_zlib(&raw, 1);
            if c == 2 {
                z[0] = 0; // not a zlib header: inflate fails after the payload was read
            }
            cluster(c * 40, &[simple_block(1, 0, true, &z)])
        })
        .collect();
    let data = segment(tracks, &clusters);
    let limits = Limits {
        read_chunk: 4096,
        ..Limits::default()
    };
    let (mut a, la) = open_with(MemSource::new(data.clone(), false), limits);
    let src = MemSource::new(data, true);
    let backward = src.backward.clone();
    let (mut b, lb) = open_with(src, limits);
    let (rows, errors) = drain_errors(&mut b, &lb);
    assert_eq!(errors, [Error::Data]);
    assert_eq!(rows.len(), 5);
    assert_eq!(backward.get(), 0);
    assert_eq!(drain_errors(&mut a, &la), (rows, errors));
}

/// Finding 4: PCM header fields that overflowed the bytes-per-sample product (0, then a division by zero).
#[test]
fn pcm_with_absurd_header_fields_does_not_panic() {
    for (depth, ch) in [
        (u64::MAX, 8),
        (0, 0),
        (1 << 63, 1 << 63),
        (u64::MAX, u64::MAX),
    ] {
        let c = cluster(0, &[simple_block(1, 0, true, &[7; 64])]);
        let (mut h, live) = open(segment(pcm_track(depth, ch), &[c]), false);
        let _ = h.starts();
        let (rows, err) = drain(&mut h, &live);
        assert_eq!((rows.len(), err), (1, None));
        h.close();
        assert_eq!(live.get(), 0);
    }
}

/// Finding 4: destroy releases queued packet memory also on a poisoned handle.
#[test]
fn destroy_after_poisoning_releases_queued_packets() {
    use super::ffi::{BaleDemuxAlloc, BaleDemuxIo, HandleBox, IO_SEEKABLE, IO_SIZE_1, OK};
    use std::ffi::c_void;
    unsafe extern "C" fn read_at(o: *mut c_void, off: u64, buf: *mut u8, size: u64) -> i64 {
        // SAFETY: o is the test's Vec; buf holds size bytes.
        let d = unsafe { &*(o as *const Vec<u8>) };
        let s = (off as usize).min(d.len());
        let n = (size as usize).min(d.len() - s);
        // SAFETY: s <= d.len() and n <= d.len() - s, so the source range is inside the Vec; the demuxer gives `buf`
        // with `size` >= n writable bytes, separate from the test's Vec.
        unsafe { std::ptr::copy_nonoverlapping(d.as_ptr().add(s), buf, n) };
        n as i64
    }
    unsafe extern "C" fn alloc(o: *mut c_void, size: u64, token: *mut *mut c_void) -> *mut u8 {
        // SAFETY: o is the live counter; token writable.
        unsafe { *(o as *mut i64) += 1 };
        let raw = Box::into_raw(Box::new(
            vec![0u8; size as usize + PADDING].into_boxed_slice(),
        ));
        // SAFETY: `token` is the demuxer's writable out-slot (the alloc callback contract), and `raw` is the Box just
        // leaked above, so its slice pointer is valid.
        unsafe {
            *token = raw as *mut c_void;
            (*raw).as_mut_ptr()
        }
    }
    unsafe extern "C" fn release(o: *mut c_void, token: *mut c_void) {
        // SAFETY: as above.
        unsafe {
            *(o as *mut i64) -= 1;
            drop(Box::from_raw(token as *mut Box<[u8]>));
        }
    }
    let data = file(&[], 4);
    let mut live = 0i64;
    let io = BaleDemuxIo {
        struct_size: IO_SIZE_1,
        flags: IO_SEEKABLE,
        size: data.len() as u64,
        opaque: &data as *const Vec<u8> as *mut c_void,
        read_at: Some(read_at),
        aborted: None,
        reserved: [0; 4],
    };
    let al = BaleDemuxAlloc {
        opaque: &mut live as *mut i64 as *mut c_void,
        alloc: Some(alloc),
        release: Some(release),
    };
    let mut h = std::ptr::null_mut();
    // SAFETY: valid structs; data and live outlive the handle.
    unsafe {
        assert_eq!(
            super::ffi::bale_demux_open(&io, &al, std::ptr::null(), 1, &mut h),
            OK
        );
        let b = &mut *(h as *mut HandleBox);
        let _ = b.h.starts(); // queues the probe's packets
        b.poisoned = true;
    }
    assert!(live > 0);
    // SAFETY: live handle, destroyed once.
    unsafe { super::ffi::bale_demux_destroy(h) };
    assert_eq!(live, 0);
}

/// Finding 5: EBML lacing with a frame count of 1 is one frame (ffprobe: its size is what follows the coded
/// size minus that size; nothing left is E_DATA).
#[test]
fn ebml_lacing_with_one_frame() {
    let block = |first: u8| {
        let mut b = vec![0x81, 0, 0, 0x80 | 0x06, 0x00, 0x80 | first];
        b.extend(0..16u8);
        el(0xA3, &b)
    };
    for (first, want) in [(0u8, Some(16usize)), (4, Some(12)), (16, None), (20, None)] {
        let c = cluster(0, &[block(first)]);
        let (mut h, live) = open(segment(pcm_track(16, 2), &[c]), false);
        let (rows, errors) = drain_errors(&mut h, &live);
        match want {
            Some(n) => {
                assert_eq!(errors, []);
                assert_eq!(
                    rows.iter().map(|r| r.3).collect::<Vec<_>>(),
                    [n],
                    "first {first}"
                );
            }
            None => assert_eq!(
                (rows.len(), errors),
                (0, vec![Error::Data]),
                "first {first}"
            ),
        }
    }
}

/// MPEG-TS / M2TS through the C ABI (`demux::ts` over `demux_ts`), on the clips in tests/data/demux_ts.
/// MPEG-TS through the shared layer, FFmpeg's stream timings (checked with ffprobe 9.0.2 on the same bytes): a
/// DVB subtitle stream whose first packet comes after the TS module's own probe and 0.0056 s before the audio (a
/// subtitle/data start less than 1 s before the audio/video start is the format start); a teletext stream
/// (descriptor 0x56: language "eng", the page bytes of both entries as extradata) with no packet gets the format
/// start and the format duration (fill_all_stream_timings); durations from the tail, each value rescaled on its
/// own. No PCR, so FFmpeg keeps the DVB subtitle pts as the PES states them.
#[test]
fn ts_text_start_and_filled_timings() {
    use crate::demux_ts::tests::{Mux, pat, pes, pmt_desc};
    let dvbsub: &[u8] = &[0x59, 8, b'e', b'n', b'g', 0x10, 0x00, 0x01, 0x00, 0x02];
    let teletext: &[u8] = &[
        0x56, 10, b'e', b'n', b'g', 0x09, 0x00, b'd', b'e', b'u', 0x11, 0x88,
    ];
    let mut m = Mux::new();
    m.section(0, &pat(&[(1, 0x1000)]));
    m.section(
        0x1000,
        &pmt_desc(
            1,
            &[
                (0x03, 0x100, &[]),
                (0x06, 0x101, dvbsub),
                (0x06, 0x102, teletext),
            ],
        ),
    );
    // MP2 (48 kHz, 128 kbit/s, silent): one 384-byte frame of 1152 samples (2160 ticks) per PES.
    let mut frame = vec![0xFF, 0xFD, 0x84, 0x00];
    frame.resize(384, 0);
    for k in 0..300i64 {
        m.stream(0x100, &pes(0xC0, 90000 + k * 2160, &frame, true), false);
        if k >= 10 && k % 20 == 10 {
            let pts = if k == 10 { 89500 } else { 90000 + k * 2160 };
            m.stream(0x101, &pes(0xBD, pts, &[0x20, 0x00, 0xFF], true), false);
        }
    }
    let (mut h, live) = open_ts(m.out);
    let (starts, fmt_start) = h.starts().clone();
    assert_eq!(
        fmt_start, 994_444,
        "format start: the subtitle start, < 1 s before the audio"
    );
    assert_eq!(starts, vec![90000, 89500, 89500]);
    // Audio: last pts + one frame - start; subtitle: its last pts - its start; teletext: the format duration (audio
    // end 8.200000 s - start 0.994444 s) in 90 kHz.
    assert_eq!(h.durations(), &[648_000, 626_900, 648_500]);
    assert_eq!(h.format_duration(), Some(7_205_556));
    assert_eq!(&h.tracks()[2].language, b"eng\0");
    assert_eq!(h.extradata(2), &[0x09, 0x00, 0x11, 0x88]);
    assert_eq!(h.extradata(1), &[0x00, 0x01, 0x00, 0x02, 0x10][..]);
    drain(&mut h, &live);
}

fn open_ts(data: Vec<u8>) -> (Handle, Rc<Cell<i64>>) {
    let live = Rc::new(Cell::new(0));
    let h = Handle::open(
        Box::new(MemSource::new(data, false)),
        Box::new(CountingAlloc { live: live.clone() }),
        Limits::default(),
        super::demuxer::FORMAT_MPEGTS,
    )
    .expect("open");
    (h, live)
}

mod ts_abi {
    use super::super::ffi::*;
    use crate::codecpar::{BaleVideoParams, CODEC_H264, PARAMS_SIZE_1};
    use std::ffi::{CStr, c_void};
    use std::ptr;

    const TS: &[u8] = include_bytes!("../../tests/data/demux_ts/ts_h264_aac.ts");
    const M2TS: &[u8] = include_bytes!("../../tests/data/demux_ts/m2ts_truehd_core.m2ts");
    const MKV: &[u8] = include_bytes!("../../tests/data/demux/h264_mp3.mkv");

    struct Src {
        data: &'static [u8],
        forward: bool,
        at: u64,
        backward: u32,
        /// Every read fails while set.
        fail: bool,
        reads: u32,
    }

    unsafe extern "C" fn read_at(o: *mut c_void, off: u64, buf: *mut u8, size: u64) -> i64 {
        // SAFETY: o is the test's Src; buf holds size bytes.
        let s = unsafe { &mut *(o as *mut Src) };
        s.reads += 1;
        if s.forward && off < s.at {
            s.backward += 1;
            return -1;
        }
        if s.fail {
            return -1;
        }
        let st = (off as usize).min(s.data.len());
        let n = (size as usize).min(s.data.len() - st);
        // SAFETY: as above.
        unsafe { ptr::copy_nonoverlapping(s.data.as_ptr().add(st), buf, n) };
        s.at = off + n as u64;
        n as i64
    }

    struct Counts {
        live: i64,
        allocs: u64,
    }

    unsafe extern "C" fn alloc(o: *mut c_void, size: u64, token: *mut *mut c_void) -> *mut u8 {
        // SAFETY: o is the test's Counts; token writable.
        let c = unsafe { &mut *(o as *mut Counts) };
        c.live += 1;
        c.allocs += 1;
        let raw = Box::into_raw(Box::new(
            vec![0xA5u8; size as usize + PADDING_BYTES].into_boxed_slice(),
        ));
        // SAFETY: token writable; raw is live.
        unsafe {
            *token = raw as *mut c_void;
            (*raw).as_mut_ptr()
        }
    }

    unsafe extern "C" fn release(o: *mut c_void, token: *mut c_void) {
        // SAFETY: as above; the token is a Box made by alloc.
        unsafe {
            (*(o as *mut Counts)).live -= 1;
            drop(Box::from_raw(token as *mut Box<[u8]>));
        }
    }

    const PADDING_BYTES: usize = super::PADDING;

    struct T {
        h: *mut c_void,
        src: Box<Src>,
        counts: Box<Counts>,
    }

    /// (track, pts, dts, size, flags, byte sum) per packet.
    type P = (u32, i64, i64, u64, u32, u64);

    fn open(data: &'static [u8], forward: bool, size_known: bool, formats: u32) -> Result<T, i32> {
        let mut src = Box::new(Src {
            data,
            forward,
            at: 0,
            backward: 0,
            fail: false,
            reads: 0,
        });
        let mut counts = Box::new(Counts { live: 0, allocs: 0 });
        let io = BaleDemuxIo {
            struct_size: IO_SIZE_1,
            flags: if forward { 0 } else { IO_SEEKABLE },
            size: if size_known {
                data.len() as u64
            } else {
                UNKNOWN_SIZE
            },
            opaque: &mut *src as *mut Src as *mut c_void,
            read_at: Some(read_at),
            aborted: None,
            reserved: [0; 4],
        };
        let al = BaleDemuxAlloc {
            opaque: &mut *counts as *mut Counts as *mut c_void,
            alloc: Some(alloc),
            release: Some(release),
        };
        let mut h = ptr::null_mut();
        // SAFETY: valid structs; src and counts are boxed and outlive the handle.
        let r = unsafe { bale_demux_open(&io, &al, ptr::null(), formats, &mut h) };
        if r != OK {
            assert_eq!(counts.live, 0);
            return Err(r);
        }
        Ok(T { h, src, counts })
    }

    impl T {
        fn next(&mut self) -> Result<Option<P>, i32> {
            // SAFETY: plain C struct; zero is valid.
            let mut p: BaleDemuxPacket = unsafe { std::mem::zeroed() };
            p.struct_size = PACKET_SIZE_1;
            // SAFETY: live handle.
            let r = unsafe { bale_demux_read_packet(self.h, &mut p) };
            match r {
                OK => {}
                EOF => return Ok(None),
                e => return Err(e),
            }
            let sum = if p.size == 0 {
                0
            } else {
                // SAFETY: packet memory handed to us, size + padding bytes.
                let d =
                    unsafe { std::slice::from_raw_parts(p.data, p.size as usize + PADDING_BYTES) };
                assert!(d[p.size as usize..].iter().all(|&b| b == 0), "padding");
                d[..p.size as usize]
                    .iter()
                    .fold(0u64, |a, &b| a.wrapping_mul(31).wrapping_add(b as u64))
            };
            if !p.buffer.is_null() {
                // SAFETY: token from our allocator, ours now.
                unsafe { release(&mut *self.counts as *mut Counts as *mut c_void, p.buffer) };
            }
            Ok(Some((p.track, p.pts, p.dts, p.size, p.flags, sum)))
        }

        fn all(&mut self) -> Vec<P> {
            let mut v = Vec::new();
            while let Some(p) = self.next().expect("read") {
                v.push(p);
            }
            v
        }

        fn format(&self) -> BaleDemuxFormat {
            // SAFETY: plain C struct; zero is valid.
            let mut f: BaleDemuxFormat = unsafe { std::mem::zeroed() };
            f.struct_size = FORMAT_SIZE_1;
            // SAFETY: live handle.
            assert_eq!(unsafe { bale_demux_format(self.h, &mut f) }, OK);
            f
        }

        fn track(&self, i: u32) -> BaleDemuxTrack {
            // SAFETY: plain C struct; zero is valid.
            let mut t: BaleDemuxTrack = unsafe { std::mem::zeroed() };
            t.struct_size = TRACK_SIZE_1;
            // SAFETY: live handle.
            assert_eq!(unsafe { bale_demux_track(self.h, i, &mut t) }, OK);
            t
        }

        fn seek(&mut self, ts: i64) -> i32 {
            // SAFETY: live handle.
            unsafe { bale_demux_seek(self.h, -1, i64::MIN, ts, ts, 0) }
        }

        fn stats(&self) -> BaleDemuxStats {
            // SAFETY: plain C struct; zero is valid.
            let mut s: BaleDemuxStats = unsafe { std::mem::zeroed() };
            s.struct_size = STATS_SIZE_1;
            // SAFETY: live handle.
            assert_eq!(unsafe { bale_demux_stats(self.h, &mut s) }, OK);
            s
        }
    }

    impl Drop for T {
        fn drop(&mut self) {
            // SAFETY: live handle, destroyed once.
            unsafe { bale_demux_destroy(self.h) };
            assert_eq!(self.counts.live, 0, "packet memory leaked");
            assert_eq!(self.src.backward, 0, "forward-only source read backwards");
        }
    }

    #[test]
    fn opens_ts_through_the_abi() {
        let mut t = open(TS, false, true, FORMAT_MPEGTS).unwrap();
        let f = t.format();
        // SAFETY: static NUL-terminated name.
        let name = unsafe { CStr::from_ptr(f.name) };
        assert_eq!(
            (f.format, name.to_str().unwrap()),
            (FORMAT_MPEGTS, "mpegts")
        );
        assert_eq!(f.nb_tracks, 2);
        assert_eq!(f.flags, 0);
        assert!(
            f.duration > 1_900_000 && f.duration < 2_100_000,
            "{}",
            f.duration
        );
        let v = t.track(0);
        assert_eq!((v.kind, v.codec), (0, CODEC_H264));
        assert_eq!((v.time_base_num, v.time_base_den), (1, 90000));
        assert_eq!((v.width, v.height), (64, 64));
        let a = t.track(1);
        // SAFETY: static NUL-terminated name.
        assert_eq!(
            // SAFETY: codec_name points to a static NUL-terminated name owned by the demuxer, alive for the program.
            unsafe { CStr::from_ptr(a.codec_name) }.to_str().unwrap(),
            "aac"
        );
        assert_eq!(
            (a.kind, a.codec, a.sample_rate, a.channels),
            (1, 0x101, 48000, 1)
        );
        let mut p = BaleVideoParams {
            struct_size: PARAMS_SIZE_1,
            ..Default::default()
        };
        // SAFETY: live handle, valid out.
        unsafe {
            assert_eq!(bale_demux_video_params(t.h, 0, &mut p), OK);
            assert_eq!(bale_demux_video_params(t.h, 1, &mut p), E_ARG);
        }
        assert_eq!((p.width, p.height), (64, 64));
        let pk = t.all();
        assert!(pk.len() > 100);
        assert!(pk.iter().any(|p| p.0 == 0 && p.4 & 1 != 0));
        // Video dts comes from the stream (Matroska has none).
        assert!(pk.iter().filter(|p| p.0 == 0).all(|p| p.2 != NOPTS_VALUE));
        // Only the Matroska bit: not opened.
        assert!(matches!(open(TS, false, true, FORMAT_MATROSKA), Err(-4)));
        // Both bits: each file goes to its own demuxer.
        let m = open(MKV, false, true, FORMAT_MATROSKA | FORMAT_MPEGTS).unwrap();
        assert_eq!(m.format().format, FORMAT_MATROSKA);
    }

    const NOPTS_VALUE: i64 = i64::MIN;

    #[test]
    fn probes_m2ts_and_reads_it_forward_only() {
        for (data, want) in [
            (M2TS, FORMAT_MPEGTS),
            (TS, FORMAT_MPEGTS),
            (MKV, FORMAT_MATROSKA),
        ] {
            // SAFETY: data readable for its length.
            let got = unsafe { bale_demux_probe(data.as_ptr(), 4096, data.len() as u64) };
            assert_eq!(got, want);
        }
        // Not TS: one byte shifted out of the sync pattern.
        let mut bad = M2TS[..4096].to_vec();
        for b in bad.iter_mut().filter(|b| **b == 0x47) {
            *b = 0x46;
        }
        // SAFETY: as above.
        assert_eq!(
            // SAFETY: `bad` is a 4096-byte local buffer, matching the length passed, and outlives the call.
            unsafe { bale_demux_probe(bad.as_ptr(), 4096, UNKNOWN_SIZE) },
            0
        );
        let mut s = open(M2TS, false, true, FORMAT_MPEGTS).unwrap();
        // TrueHD and its AC-3 core share a PID but are two streams, as FFmpeg numbers them.
        assert_eq!(s.format().nb_tracks, 3);
        let all = s.all();
        let mut f = open(M2TS, true, false, FORMAT_MPEGTS).unwrap();
        let ff = f.format();
        assert_eq!(ff.flags & 2, 2, "forward-only is live");
        assert_eq!(ff.duration, NOPTS_VALUE);
        assert_eq!(f.seek(90000), -7);
        assert_eq!(f.all(), all);
    }

    #[test]
    fn discarded_tracks_are_not_copied() {
        let mut full = open(TS, false, true, FORMAT_MPEGTS).unwrap();
        let all = full.all();
        let mut t = open(TS, false, true, FORMAT_MPEGTS).unwrap();
        // SAFETY: live handle.
        unsafe {
            assert_eq!(bale_demux_set_discard(t.h, 1, 1), OK);
            assert_eq!(bale_demux_set_discard(t.h, 2, 1), E_ARG);
            assert_eq!(bale_demux_set_discard(t.h, 0, 2), E_ARG);
        }
        let got = t.all();
        let want: Vec<P> = all.iter().copied().filter(|p| p.0 == 0).collect();
        assert_eq!(got, want);
        assert_eq!(
            t.counts.allocs,
            want.iter().filter(|p| p.3 > 0).count() as u64
        );
        assert_eq!(t.stats().dropped as usize, all.len() - want.len());
        // A discarded track cannot be the seek track.
        // SAFETY: live handle.
        assert_eq!(unsafe { bale_demux_seek(t.h, 1, i64::MIN, 0, 0, 0) }, E_ARG);
    }

    #[test]
    fn failed_seek_keeps_position_and_queue() {
        let mut full = open(M2TS, false, true, FORMAT_MPEGTS).unwrap();
        let all = full.all();
        // A seekable source of unknown size cannot bisect (E_SEEK); an IO error while bisecting is E_IO. Either
        // way the next packets are the ones that came next before the seek, queued ones included.
        for unknown_size in [true, false] {
            let mut t = open(M2TS, false, !unknown_size, FORMAT_MPEGTS).unwrap();
            let mut p = BaleVideoParams {
                struct_size: PARAMS_SIZE_1,
                ..Default::default()
            };
            // SAFETY: live handle: queues packets up to the first video keyframe.
            assert_eq!(unsafe { bale_demux_video_params(t.h, 0, &mut p) }, OK);
            let head: Vec<P> = (0..5).map(|_| t.next().unwrap().unwrap()).collect();
            let r = if unknown_size {
                t.seek(150_000)
            } else {
                t.src.fail = true;
                let reads = t.src.reads;
                let r = t.seek(150_000);
                assert!(t.src.reads > reads, "the seek read the source");
                t.src.fail = false;
                r
            };
            assert_eq!(r, if unknown_size { -7 } else { -3 });
            let rest = t.all();
            assert_eq!([head, rest].concat(), all, "unknown size {unknown_size}");
        }
        // And a working seek (backward) lands on the last video packet with a dts at or before the target, FFmpeg's
        // timestamp search, and the video goes on as in a straight read.
        let mut t = open(M2TS, false, true, FORMAT_MPEGTS).unwrap();
        assert_eq!(t.seek(150_000), OK);
        let v: Vec<P> = t.all().into_iter().filter(|p| p.0 == 0).collect();
        let straight: Vec<&P> = all.iter().filter(|p| p.0 == 0).collect();
        let at = straight
            .iter()
            .position(|p| *p == &v[0])
            .expect("landing packet in the straight read");
        assert!(v[0].2 <= 150_000 && straight[at + 1].2 > 150_000);
        assert!(v.iter().zip(&straight[at..]).all(|(a, b)| a == *b));
    }

    #[test]
    fn read_error_then_retry_and_destroy_with_queued_packets() {
        let mut full = open(M2TS, false, true, FORMAT_MPEGTS).unwrap();
        let all = full.all();
        let mut t = open(M2TS, false, true, FORMAT_MPEGTS).unwrap();
        let mut got = Vec::new();
        let mut errors = 0;
        // Fail every read for a while mid-file: E_IO, never EOF; after reset reading goes on with nothing lost.
        loop {
            if got.len() == 40 && errors == 0 {
                t.src.fail = true;
            }
            match t.next() {
                Ok(Some(p)) => got.push(p),
                Ok(None) => break,
                Err(e) => {
                    assert_eq!(e, -3);
                    errors += 1;
                    t.src.fail = false;
                    // SAFETY: live handle.
                    unsafe { bale_demux_reset(t.h) };
                }
            }
        }
        assert!(errors > 0, "the clip is read past its first 64 KiB");
        assert_eq!(got, all);
        // Destroy with packets queued by the keyframe lookup: every one goes back to the allocator (checked on drop).
        let q = open(M2TS, false, true, FORMAT_MPEGTS).unwrap();
        let mut p = BaleVideoParams {
            struct_size: PARAMS_SIZE_1,
            ..Default::default()
        };
        // SAFETY: live handle.
        assert_eq!(unsafe { bale_demux_video_params(q.h, 0, &mut p) }, OK);
        assert!(q.counts.live > 0);
    }
}

/// No Cues, two keyframes per cluster: clusters at 0, 160, 320, ...; video every 40 ms with keyframes at
/// cluster ts + 0 and + 80; one audio block after each video block.
fn two_key_clusters(n: u64) -> Vec<u8> {
    let header = el(0x1A45DFA3, &str_el(0x4282, "matroska"));
    let info = el(0x1549A966, &uint_el(0x2AD7B1, 1_000_000));
    let mut seg = [info, tracks()].concat();
    for c in 0..n {
        let mut blocks = Vec::new();
        for i in 0..4i16 {
            let v: Vec<u8> = (0..100u8).map(|b| b.wrapping_add(i as u8)).collect();
            blocks.push(simple_block(1, i * 40, i % 2 == 0, &v));
            blocks.push(simple_block(2, i * 40, true, &[i as u8; 192]));
        }
        seg.extend(cluster(c * 160, &blocks));
    }
    [header, el(0x18538067, &seg)].concat()
}

/// No Cues: a seek lands on the last keyframe at or before the target even when it is not the cluster's first
/// (FFmpeg's index holds every keyframe it reads); audio and video before it are dropped.
#[test]
fn seek_without_cues_lands_on_a_mid_cluster_keyframe() {
    for (ts, want) in [
        (0, 0),
        (79, 0),
        (80, 80),
        (130, 80),
        (170, 160),
        (250, 240),
        (9999, 400),
    ] {
        let (mut h, live) = open(two_key_clusters(3), false);
        h.seek(&seek_to(ts)).unwrap();
        let (rows, err) = drain(&mut h, &live);
        assert_eq!(err, None);
        assert_eq!(
            (rows[0].0, rows[0].1, rows[0].4),
            (0, want, true),
            "seek {ts}"
        );
        // The audio block stored right after the landing keyframe comes next.
        assert_eq!((rows[1].0, rows[1].1), (1, want), "seek {ts}");
        h.close();
        assert_eq!(live.get(), 0);
    }
}

/// No Cues: the walk past the scanned cluster stops at Limits::max_key_walk_bytes; the seek then lands on the
/// last keyframe found within the cap (here the cluster's first one).
#[test]
fn seek_without_cues_walk_is_capped() {
    for (cap, want) in [(64 << 20, 80), (300, 0)] {
        let (mut h, live) = open_with(
            MemSource::new(two_key_clusters(3), false),
            Limits {
                max_key_walk_bytes: cap,
                ..Limits::default()
            },
        );
        h.seek(&seek_to(130)).unwrap();
        let (rows, _) = drain(&mut h, &live);
        assert_eq!(
            (rows[0].0, rows[0].1, rows[0].4),
            (0, want, true),
            "cap {cap}"
        );
        h.close();
        assert_eq!(live.get(), 0);
    }
}

/// No Cues: an IO error in the keyframe walk (cluster scan already done) fails the seek and leaves the handle
/// reading on exactly where it was, queued packets included.
#[test]
fn failed_keyframe_walk_keeps_the_read_position() {
    let data = two_key_clusters(40);
    let (mut whole, lw) = open(data.clone(), false);
    whole.seek(&seek_to(170)).unwrap();
    let (all, _) = drain(&mut whole, &lw);
    let src = MemSource::new(data.clone(), false);
    let fail = src.fail_later.clone();
    let (mut h, live) = open_with(
        src,
        Limits {
            read_chunk: 4096,
            ..Limits::default()
        },
    );
    h.seek(&seek_to(170)).unwrap();
    let mut head = Vec::new();
    for _ in 0..3 {
        let mut p = h.read_packet().unwrap().unwrap();
        head.push(row(&p));
        free(p.data.take().unwrap());
        live.set(live.get() - 1);
    }
    // The last cluster (ts 6240): the scan read it already, the walk for 6330 reads it again and fails.
    let c = data
        .windows(4)
        .rposition(|w| w == [0x1F, 0x43, 0xB6, 0x75])
        .unwrap() as u64;
    fail.set(Some((c + 40, c + 41)));
    assert_eq!(h.seek(&seek_to(6330)), Err(Error::Io));
    fail.set(None);
    let (rest, err) = drain(&mut h, &live);
    assert_eq!(err, None);
    assert_eq!([head, rest].concat(), all);
    h.close();
    assert_eq!(live.get(), 0);
}

/// avformat_seek_file's fallback direction (Matroska and MPEG-TS have no read_seek2): backward when ts is further
/// from min_ts than from max_ts, in unsigned distances.
#[test]
fn seek_direction_follows_avformat_seek_file() {
    use super::demuxer::backward;
    let req = |min_ts, ts, max_ts| SeekRequest {
        track: None,
        min_ts,
        ts,
        max_ts,
        any: false,
    };
    // av_seek_frame(BACKWARD) and the wrapper's backward seek.
    assert!(backward(&req(i64::MIN, 500, 500)));
    assert!(backward(&req(i64::MIN, -500, -500)));
    // The wrapper's forward seek: min between the position and ts, max INT64_MAX.
    assert!(!backward(&req(100, 500, i64::MAX)));
    assert!(!backward(&req(-100, -50, i64::MAX)));
    // ffprobe's -read_intervals (-INT64_MAX, ts, INT64_MAX): backward for ts > 0, forward for ts < 0.
    assert!(backward(&req(-i64::MAX, 500, i64::MAX)));
    assert!(!backward(&req(-i64::MAX, -500, i64::MAX)));
    // Equal distances: forward.
    assert!(!backward(&req(400, 500, 600)));
}

fn forward_to(ts: i64) -> SeekRequest {
    SeekRequest {
        track: None,
        min_ts: ts - 10,
        ts,
        max_ts: i64::MAX,
        any: false,
    }
}

/// No Cues, forward (the wrapper's forward seek): lands on the first keyframe at or after ts, mid-cluster ones
/// included.
#[test]
fn forward_seek_without_cues_lands_on_the_next_keyframe() {
    for (ts, want) in [
        (0, 0),
        (1, 80),
        (80, 80),
        (81, 160),
        (130, 160),
        (170, 240),
        (400, 400),
        // None at or after ts, the last one within min_ts..=ts (avformat_seek_file's retry).
        (405, 400),
        (410, 400),
    ] {
        let (mut h, live) = open(two_key_clusters(3), false);
        h.seek(&forward_to(ts)).unwrap();
        let (rows, err) = drain(&mut h, &live);
        assert_eq!(err, None);
        assert_eq!(
            (rows[0].0, rows[0].1, rows[0].4),
            (0, want, true),
            "seek {ts}"
        );
        h.close();
        assert_eq!(live.get(), 0);
    }
    // A walk cut short by the cap takes the next scanned cluster at or after ts.
    let (mut h, live) = open_with(
        MemSource::new(two_key_clusters(3), false),
        Limits {
            max_key_walk_bytes: 300,
            ..Limits::default()
        },
    );
    h.seek(&forward_to(81)).unwrap();
    let (rows, _) = drain(&mut h, &live);
    assert_eq!((rows[0].0, rows[0].1), (0, 160));
    h.close();
}

/// [`two_key_clusters`] with a Cues element that lists each cluster's first video keyframe only.
fn two_key_clusters_cued(n: u64) -> Vec<u8> {
    let data = two_key_clusters(n);
    // Segment data follows the EBML header and the Segment's 12-byte header.
    let seg = el(0x1A45DFA3, &str_el(0x4282, "matroska")).len() + 12;
    let starts: Vec<usize> = data
        .windows(4)
        .enumerate()
        .filter(|(_, w)| *w == [0x1F, 0x43, 0xB6, 0x75])
        .map(|(i, _)| i)
        .collect();
    assert_eq!(starts.len() as u64, n);
    // Every size field is 8 bytes, so the Cues' length doesn't depend on the positions in it.
    let cues = |shift: usize| {
        let points: Vec<u8> = starts
            .iter()
            .enumerate()
            .flat_map(|(c, &at)| {
                let place = [uint_el(0xF7, 1), uint_el(0xF1, (at - seg + shift) as u64)].concat();
                el(
                    0xBB,
                    &[uint_el(0xB3, c as u64 * 160), el(0xB7, &place)].concat(),
                )
            })
            .collect();
        el(0x1C53BB6B, &points)
    };
    let cues = cues(cues(0).len());
    let body = [&data[seg..starts[0]], &cues, &data[starts[0]..]].concat();
    [data[..seg - 12].to_vec(), el(0x18538067, &body)].concat()
}

/// Forward, no keyframe at or after min_ts: the seek fails as FFmpeg's does and the next packets are the ones that
/// were next before it, queued ones included.
#[test]
fn forward_seek_past_the_last_keyframe_fails_in_place() {
    for data in [two_key_clusters(3), two_key_clusters_cued(3)] {
        let (mut whole, lw) = open(data.clone(), false);
        let (all, _) = drain(&mut whole, &lw);
        for queued in [false, true] {
            let (mut h, live) = open(data.clone(), false);
            let mut head = Vec::new();
            for _ in 0..3 {
                let mut p = h.read_packet().unwrap().unwrap();
                head.push(row(&p));
                free(p.data.take().unwrap());
                live.set(live.get() - 1);
            }
            if queued {
                // Reads ahead into the handle's queue.
                h.starts();
                assert!(live.get() > 0);
            }
            // The last keyframe is 400: one past it, and far past it with max_ts anywhere.
            for (min_ts, ts, max_ts) in [
                (401, 401, i64::MAX),
                (401, 500, i64::MAX),
                (9989, 9999, i64::MAX),
                (9989, 9999, 10009),
            ] {
                let req = SeekRequest {
                    track: None,
                    min_ts,
                    ts,
                    max_ts,
                    any: false,
                };
                assert_eq!(h.seek(&req), Err(Error::Seek), "{req:?}");
                let any = SeekRequest { any: true, ..req };
                assert_eq!(h.seek(&any), Err(Error::Seek), "{any:?}");
            }
            let mut p = h.read_packet().unwrap().unwrap();
            assert_eq!(row(&p), all[3]);
            free(p.data.take().unwrap());
            live.set(live.get() - 1);
            let (rest, err) = drain(&mut h, &live);
            assert_eq!(err, None);
            assert_eq!([head, vec![all[3]], rest].concat(), all);
            h.close();
            assert_eq!(live.get(), 0);
        }
    }
}

/// Cues without the last keyframe (400): a forward seek past the last cue (320) reads on and finds it, as FFmpeg
/// does, instead of failing; so does a backward one. Seeks between cues stay on the Cues.
#[test]
fn forward_seek_past_the_last_cue_finds_later_keyframes() {
    for (req, want) in [
        (forward_to(330), 400),
        (forward_to(400), 400),
        (forward_to(410), 400),
        (forward_to(81), 160),
        (forward_to(320), 320),
        (seek_to(240), 160),
        (seek_to(320), 320),
        (seek_to(399), 320),
        (seek_to(9999), 400),
    ] {
        let (mut h, live) = open(two_key_clusters_cued(3), false);
        h.seek(&req).unwrap();
        let (rows, err) = drain(&mut h, &live);
        assert_eq!(err, None);
        assert_eq!(
            (rows[0].0, rows[0].1, rows[0].4),
            (0, want, true),
            "{req:?}"
        );
        h.close();
        assert_eq!(live.get(), 0);
    }
}

/// One keyframe per cluster: forward lands on the first at or after ts, backward on the last at or before it.
#[test]
fn seek_follows_the_direction() {
    // No Cues element: the cluster scan's index has one keyframe per cluster (0, 40, ...), like Cues would.
    let (mut h, live) = open(file(&[], 8), false);
    for (req, want) in [
        (forward_to(41), 80),
        (forward_to(40), 40),
        (seek_to(79), 40),
        (seek_to(80), 80),
        (forward_to(290), 280),
    ] {
        h.seek(&req).unwrap();
        let p = h.read_packet().unwrap().unwrap();
        assert_eq!((p.track, p.pts, p.key()), (0, want, true), "{req:?}");
        if let Some(m) = p.data {
            free(m);
            live.set(live.get() - 1);
        }
    }
    h.close();
    assert_eq!(live.get(), 0);
}

/// One track (number 1) of `codec_id` with the given extra TrackEntry children.
fn one_track(kind: u64, codec_id: &str, extra: &[Vec<u8>]) -> Vec<u8> {
    let mut t = [
        uint_el(0xD7, 1),
        uint_el(0x83, kind),
        str_el(0x86, codec_id),
    ]
    .concat();
    for e in extra {
        t.extend_from_slice(e);
    }
    el(0x1654AE6B, &el(0xAE, &t))
}

/// FFmpeg 9.1's avg_frame_rate for DefaultDuration values of real files.
#[test]
fn frame_rate_is_the_nearest_small_fraction() {
    for (ns, want) in [
        (41_708_333, (24000, 1001)),
        (33_333_333, (30, 1)),
        (16_683_333 * 2, (30000, 1001)),
        (20_833_333 * 2, (24, 1)),
        (41_702_396, (22157, 924)),
        (40_000_000, (25, 1)),
        (1, (30000, 1)),
        (1 << 49, (0, 1)),
    ] {
        assert_eq!(nearest_ratio(1_000_000_000, ns, 30000), want, "{ns}");
    }
}

/// FFmpeg 9.1 rescales DefaultDuration x frames to the track time base rounding to the nearest tick
/// (24000/1001 fps at 1 ms: 42, 9.0 truncated to 41).
#[test]
fn default_duration_rounds_to_the_nearest_tick() {
    for (dd, want) in [
        (41_708_333u64, 42i64),
        (40_000_000, 40),
        (10_666_666, 11),
        (21_333_333, 21),
    ] {
        let t = one_track(
            1,
            "V_MPEG4/ISO/AVC",
            &[
                uint_el(0x23E383, dd),
                el(0xE0, &[uint_el(0xB0, 64), uint_el(0xBA, 48)].concat()),
            ],
        );
        let c = cluster(0, &[simple_block(1, 0, true, &[1; 32])]);
        let (mut h, live) = open(segment(t, &[c]), false);
        let (rows, _) = drain(&mut h, &live);
        assert_eq!(rows[0].2, want, "{dd}");
    }
}

/// MP3 in Matroska: FFmpeg parses it fully, so the duration is the frame's samples rounded down to ticks
/// (1152 at 44.1 kHz: 26 ms), whatever DefaultDuration says.
#[test]
fn mp3_duration_is_the_frame_length() {
    let t = one_track(
        2,
        "A_MPEG/L3",
        &[
            uint_el(0x23E383, 30_000_000),
            el(
                0xE1,
                &[el(0xB5, &44100f64.to_be_bytes()), uint_el(0x9F, 2)].concat(),
            ),
        ],
    );
    // MPEG-1 Layer III, 128 kbit/s, 44.1 kHz: a 417-byte frame.
    let mut frame = vec![0xFF, 0xFB, 0x90, 0x64];
    frame.resize(417, 0);
    let c = cluster(
        0,
        &[
            simple_block(1, 0, true, &frame),
            simple_block(1, 26, true, &frame),
        ],
    );
    let (mut h, live) = open(segment(t, &[c]), false);
    let (rows, _) = drain(&mut h, &live);
    assert_eq!(rows.iter().map(|r| r.2).collect::<Vec<_>>(), [26, 26]);
}

/// CodecDelay and SeekPreRoll in samples of the decoded rate, as FFmpeg 9.1: HE-AAC's output rate, Opus' 48 kHz.
#[test]
fn delays_count_output_samples() {
    for (codec_id, rates, want) in [
        ("A_AAC", (24000f64, Some(48000f64)), 2048),
        ("A_AAC", (48000.0, None), 2048),
        ("A_OPUS", (24000.0, None), 2048),
    ] {
        let mut audio = [el(0xB5, &rates.0.to_be_bytes()), uint_el(0x9F, 2)].concat();
        if let Some(out) = rates.1 {
            audio.extend(el(0x78B5, &out.to_be_bytes()));
        }
        let t = one_track(
            2,
            codec_id,
            &[uint_el(0x56AA, 42_666_667), el(0xE1, &audio)],
        );
        let c = cluster(0, &[simple_block(1, 43, true, &[0x21; 64])]);
        let (mut h, _live) = open(segment(t, &[c]), false);
        assert_eq!(h.tracks()[0].initial_padding, want, "{codec_id}");
        let p = h.read_packet().unwrap().unwrap();
        assert_eq!(p.skip_samples, want, "{codec_id}");
    }
}

/// Matroska VFW: the block timestamp is the dts; pts is unset except on MPEG-4 B-VOPs, which FFmpeg's generic
/// layer gives pts = dts.
#[test]
fn vfw_timestamps_are_dts() {
    let mut bih = vec![0u8; 40];
    bih[16..20].copy_from_slice(b"XVID");
    let t = one_track(
        1,
        "V_MS/VFW/FOURCC",
        &[
            el(0x63A2, &bih),
            el(0xE0, &[uint_el(0xB0, 64), uint_el(0xBA, 48)].concat()),
        ],
    );
    let vop = |kind: u8| vec![0, 0, 1, 0xB6, kind << 6, 0x11, 0x22];
    let c = cluster(
        0,
        &[
            simple_block(1, 0, true, &vop(0)),
            simple_block(1, 40, false, &vop(1)),
            simple_block(1, 80, false, &vop(2)),
        ],
    );
    let (mut h, live) = open(segment(t, &[c]), false);
    let mut got = Vec::new();
    while let Some(mut p) = h.read_packet().unwrap() {
        got.push((p.pts, p.dts));
        if let Some(m) = p.data.take() {
            free(m);
            live.set(live.get() - 1);
        }
    }
    assert_eq!(got, [(NOPTS, 0), (NOPTS, 40), (80, 80)]);
}

/// TrueHD after a seek: frames before the first major sync are dropped; the major-sync frame takes the first
/// frame's pts (FFmpeg's parser starts out of sync). A straight read is unchanged.
#[test]
fn truehd_after_a_seek_starts_at_a_major_sync() {
    let video = [
        uint_el(0xD7, 1),
        uint_el(0x83, 1),
        str_el(0x86, "V_MPEG4/ISO/AVC"),
        el(0xE0, &[uint_el(0xB0, 64), uint_el(0xBA, 48)].concat()),
    ]
    .concat();
    let audio = [
        uint_el(0xD7, 2),
        uint_el(0x83, 2),
        str_el(0x86, "A_TRUEHD"),
        el(
            0xE1,
            &[el(0xB5, &48000f64.to_be_bytes()), uint_el(0x9F, 2)].concat(),
        ),
    ]
    .concat();
    let t = el(0x1654AE6B, &[el(0xAE, &video), el(0xAE, &audio)].concat());
    let au = |n: u8, sync: bool| {
        let mut a = vec![0x10, 0x10, 0, n];
        a.extend_from_slice(if sync {
            &[0xF8, 0x72, 0x6F, 0xBA]
        } else {
            &[1, 2, 3, 4]
        });
        a.extend([n; 12]);
        a
    };
    let clusters: Vec<Vec<u8>> = (0..3u64)
        .map(|c| {
            let mut b = vec![simple_block(1, 0, true, &[c as u8; 50])];
            for i in 0..4u8 {
                b.push(simple_block(
                    2,
                    i as i16,
                    true,
                    &au(c as u8 * 4 + i, c == 0 && i == 0 || i == 2),
                ));
            }
            cluster(c * 40, &b)
        })
        .collect();
    let data = segment(t, &clusters);
    let (mut h, live) = open(data.clone(), false);
    let (all, _) = drain(&mut h, &live);
    assert_eq!(all.iter().filter(|r| r.0 == 1).count(), 12);
    h.seek(&seek_to(40)).unwrap();
    let (rows, _) = drain(&mut h, &live);
    let audio: Vec<&Row> = rows.iter().filter(|r| r.0 == 1).collect();
    // Cluster 1: frames 4 and 5 dropped, frame 6 (major sync) at frame 4's pts 40, then 7 and cluster 2's (its
    // frames 8, 9 come after a sync already found).
    assert_eq!(audio.len(), 6);
    assert_eq!(audio[0].1, 40);
    let six = all.iter().find(|r| r.0 == 1 && r.1 == 42).unwrap();
    assert_eq!(audio[0].5, six.5);
    assert_eq!(audio[1].1, 43);
    h.close();
    assert_eq!(live.get(), 0);
}
