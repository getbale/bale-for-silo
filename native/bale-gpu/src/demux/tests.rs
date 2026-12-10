//! Unit tests of the demux layer: in-memory sources (seekable and forward-only), a counting allocator, and
//! synthetic Matroska files built here.

use super::demuxer::{Kind, NOPTS, Packet, SeekRequest};
use super::handle::Handle;
use super::io::{Error, Limits, Mem, PADDING, PacketAlloc, Result, Source};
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
