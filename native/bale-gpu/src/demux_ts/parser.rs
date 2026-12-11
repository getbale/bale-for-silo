//! Sans-IO parser: 188-byte transport packets in, demuxed packets out. Knows PSI (PAT/PMT and their
//! descriptors), PES assembly, timestamp wrap, audio framing, video access units and FFmpeg's
//! output order (measured, see `mod.rs`). The driver (`mod.rs`) feeds it from the source and owns
//! probing, the duration estimate and seeking.

use super::au::{AuMeta, AuSplitter, Step};
use super::es::{self, Codec, Kind, Probe};
use super::{NOPTS, Track};
use std::collections::VecDeque;

pub const WRAP: i64 = 1 << 33;
const PSI_MARK: u16 = u16::MAX;
/// Payload buffers are allocated in power-of-two classes from 1 KiB and kept for reuse, up to a class
/// budget and this many bytes in all (the largest are freed first; above a quarter of the
/// budget they are not kept). Steady-state reads allocate nothing.
/// Bytes per class (so up to 2,048 small buffers: a TrueHD PES can hold over 100 frames).
const POOL_PER_CLASS_BYTES: usize = 2 << 20;
const POOL_PER_CLASS_MIN: usize = 8;
const POOL_BYTES: usize = 16 << 20;
const POOL_MIN_CLASS: u32 = 10;
const POOL_CLASSES: usize = 22;
/// A PES, access-unit or audio carry buffer that grew past this is shrunk back to it once it holds
/// no more (memory of one large PES is not kept for the life of the stream).
pub const KEEP_CAP: usize = 1 << 20;
/// Programs kept from the PAT; later entries are ignored.
const MAX_PROGRAMS: usize = 64;

/// Bytes reserved by the parser's growing buffers (PES assembly, access-unit splitters, audio
/// carry), counted by capacity, against one total across all PIDs ([`super::Options`]).
pub struct Budget {
    pub live: usize,
    pub max: usize,
}

impl Budget {
    /// Appends `extra` to `v` if the growth fits the budget; false (nothing appended) otherwise.
    pub fn grow(&mut self, v: &mut Vec<u8>, extra: &[u8]) -> bool {
        let need = v.len() + extra.len();
        let cap = v.capacity();
        if need > cap {
            let base = self.live.saturating_sub(cap);
            let mut new = (cap * 2).max(need).max(4096);
            if base + new > self.max {
                new = need;
                if base + new > self.max {
                    return false;
                }
            }
            v.reserve_exact(new - v.len());
            self.live = base + v.capacity();
        }
        v.extend_from_slice(extra);
        true
    }

    /// Gives back the capacity of a buffer above [`KEEP_CAP`] that holds at most that much.
    pub fn shrink(&mut self, v: &mut Vec<u8>) {
        let cap = v.capacity();
        if cap > KEEP_CAP && v.len() <= KEEP_CAP {
            v.shrink_to(KEEP_CAP);
            self.live = self.live.saturating_sub(cap) + v.capacity();
        }
    }
}

/// Reusable payload buffers by capacity class.
#[derive(Default)]
pub struct Pool {
    classes: [Vec<Vec<u8>>; POOL_CLASSES],
    bytes: usize,
}

impl Pool {
    fn class(len: usize) -> usize {
        let bits = usize::BITS - len.max(1).saturating_sub(1).leading_zeros();
        bits.saturating_sub(POOL_MIN_CLASS) as usize
    }

    /// A buffer holding a copy of `data`.
    pub fn take(&mut self, data: &[u8]) -> Vec<u8> {
        let c = Self::class(data.len());
        let mut v = match self.classes.get_mut(c).and_then(|l| l.pop()) {
            Some(v) => {
                self.bytes -= v.capacity();
                v
            }
            None => Vec::with_capacity(data.len().max(1 << POOL_MIN_CLASS).next_power_of_two()),
        };
        v.clear();
        v.extend_from_slice(data);
        v
    }

    pub fn give(&mut self, mut data: Vec<u8>) {
        let cap = data.capacity();
        if cap == 0 || !cap.is_power_of_two() || cap > POOL_BYTES / 4 {
            return;
        }
        let c = Self::class(cap);
        let keep = (POOL_PER_CLASS_BYTES / cap).max(POOL_PER_CLASS_MIN);
        if self.classes.get(c).is_none_or(|l| l.len() >= keep) {
            return;
        }
        // Over budget: free the largest kept buffers first (sizes no longer in use go first).
        while self.bytes + cap > POOL_BYTES {
            let Some(big) = self.classes.iter_mut().rev().find_map(|l| l.pop()) else {
                break;
            };
            self.bytes -= big.capacity();
        }
        data.clear();
        self.bytes += cap;
        self.classes[c].push(data);
    }
}

/// FFmpeg's end-of-file estimate gives a raw video PES the duration of one frame at the stream's
/// r_frame_rate, rounded down; r_frame_rate is the standard rate (multiples of 1/12 fps up to 30, whole
/// rates to 60, 80/120/240 and the NTSC 24/30/60/12/15/48 x 1000/1001) its dts steps fit best. Here: the
/// standard rate closest to the mean PES step (`sum` / `n`), if within 0.1% (2999/3000-tick jitter and
/// 2970/3060 steps from millisecond timestamps are 30 fps); otherwise the smallest step `min` (PES that carry
/// several frames: FFmpeg's rate then follows the PES, measured).
pub fn std_frame_dur(min: i64, sum: i64, n: i64) -> i64 {
    if min <= 0 || sum <= 0 || n <= 0 {
        return min;
    }
    // Rates as value / (12 * 1001) fps, FFmpeg's get_std_framerate.
    let rates = (0..30 * 12)
        .map(|i| (i + 1) * 1001)
        .chain((0..30).map(|i| (i + 31) * 1001 * 12))
        .chain([80, 120, 240].map(|r| r * 1001 * 12))
        .chain([24, 30, 60, 12, 15, 48].map(|r| r * 1000 * 12));
    // One frame at rate r is NUM / r ticks; |mean - NUM/r| = |sum * r - NUM * n| / (n * r).
    const NUM: i128 = 90000 * 12 * 1001;
    let (sum, n) = (sum as i128, n as i128);
    let snap = |sum: i128, n: i128| {
        let mut best: Option<(i64, i128)> = None;
        for r in rates.clone() {
            let err = (sum * r as i128 - NUM * n).abs();
            if best.is_none_or(|(br, be)| err * (br as i128) < be * r as i128) {
                best = Some((r, err));
            }
        }
        // |mean - NUM/r| <= mean / 1000
        best.and_then(|(r, err)| (err * 1000 <= sum * r as i128).then(|| (NUM / r as i128) as i64))
    };
    // The smallest step first (FFmpeg's rate fits every step), then the mean (millisecond jitter).
    snap(min as i128, 1).or_else(|| snap(sum, n)).unwrap_or(min)
}

/// FFmpeg's av_add_stable(1/90000, ts, samples/rate, 1): adds one frame of `samples` at `rate` to a 90 kHz
/// timestamp without drift: the timestamp's position on the frame grid moves on by one frame, its offset from
/// that grid is kept (44.1 kHz AAC from 129960: 132050, 134140, 136230, 138320, 140409, as FFmpeg).
pub fn add_stable(ts: i64, samples: i64, rate: i64) -> i64 {
    // Increment as m / d ticks.
    let (m, d) = (samples as i128 * 90000, rate as i128);
    if d <= 0 || samples <= 0 {
        return ts;
    }
    if m % d == 0 {
        return ts.saturating_add((m / d) as i64);
    }
    if m < d {
        return ts;
    }
    // av_rescale_q with halves away from zero.
    let round = |n: i128, q: i128| {
        if n >= 0 {
            (n + q / 2) / q
        } else {
            (n - q / 2) / q
        }
    };
    let old = round(ts as i128 * d, m); // ts in frames
    let old_ts = round(old * m, d);
    let new = round((old + 1) * m, d) + (ts as i128 - old_ts);
    new.clamp(i64::MIN as i128 + 1, i64::MAX as i128) as i64
}

/// A demuxed packet inside the parser, its data in a pooled buffer.
#[derive(Debug)]
pub struct OutPacket {
    pub stream: usize,
    pub pts: i64,
    pub dts: i64,
    pub duration: i64,
    pub pos: i64,
    pub key: bool,
    pub corrupt: bool,
    pub data: Vec<u8>,
}

/// After a seek, TrueHD frames are dropped while waiting for a major sync, at most this many (major syncs are
/// at most 128 access units apart).
const MLP_WAIT_MAX: u32 = 1024;

/// Per-stream parsing state (the public part is [`Track`]).
#[derive(Default)]
pub struct StreamState {
    /// For the HDMV TrueHD PID: Some(0x76) selects the AC-3 core PES, Some(0) everything else.
    ext_filter: Option<u8>,
    /// Video frame duration in 1/90000 (sequence header, else the smallest dts step seen).
    pub frame_dur: i64,
    /// H.264/HEVC in the tail parse: the smallest PES-to-PES dts step.
    pes_dur: i64,
    /// H.264/HEVC in the tail parse: sum and count of the PES-to-PES dts steps (their mean picks the rate).
    pes_sum: i64,
    pes_n: i64,
    pub end_ts: i64,
    carry: Vec<u8>,
    next_pts: i64,
    last_dts: i64,
    latm_done: bool,
    /// Video (non-AU-split codecs) and AC-3/E-AC-3/DTS: the packet FFmpeg has not output yet.
    held: Option<OutPacket>,
    au: AuSplitter,
    sniffed: bool,
    /// TrueHD after a seek: waiting for a major sync, with the first frame's (pts, pos) and the frames dropped.
    mlp_wait: Option<(Option<(i64, i64)>, u32)>,
}

/// State the duration estimate's tail parse sets aside ([`Parser::save_transient`]).
pub struct Transient {
    pes: Vec<PesBuf>,
    cc: Vec<u8>,
    out: VecDeque<OutPacket>,
    st: Vec<StreamTransient>,
    live: usize,
    error: Option<ParseError>,
}

struct StreamTransient {
    frame_dur: i64,
    mlp_wait: Option<(Option<(i64, i64)>, u32)>,
    carry: Vec<u8>,
    next_pts: i64,
    held: Option<OutPacket>,
    last_dts: i64,
    au: AuSplitter,
}

#[derive(Default)]
struct PesBuf {
    active: bool,
    pos: u64,
    data: Vec<u8>,
    corrupt: bool,
}

struct PidSlot {
    streams: [usize; 2],
    count: usize,
    pes: PesBuf,
}

#[derive(Default)]
struct Program {
    number: u16,
    pmt_pid: u16,
    version: Option<u8>,
    psi: Vec<u8>,
}

#[derive(Clone, Copy)]
enum Wrap {
    None,
    /// Values >= limit become value - 2^33.
    Sub(i64),
    /// Values < limit become value + 2^33.
    Add(i64),
}

/// Something the parser could not deliver, reported once by the next read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParseError {
    /// A PES or access unit grew past the limit; it was dropped.
    Limit,
}

pub struct Parser {
    pub tracks: Vec<Track>,
    pub st: Vec<StreamState>,
    programs: Vec<Program>,
    /// PMT PID -> index + 1 of the first program using it (0 = none).
    psi_prog: Vec<u8>,
    pat_psi: Vec<u8>,
    /// PID -> slot + 1, or PSI_MARK for a PMT PID (0 = not ours).
    pid_map: Vec<u16>,
    slots: Vec<PidSlot>,
    /// Last continuity counter per PID, 0xFF = none.
    cc: Vec<u8>,
    pub out: VecDeque<OutPacket>,
    pool: Pool,
    wrap: Option<Wrap>,
    /// The duration estimate parses the tail (one packet per PES, see `split_audio`).
    pub estimating: bool,
    /// No streams are added any more (end of open).
    pub frozen: bool,
    pub max_pes: usize,
    pub budget: Budget,
    pub error: Option<ParseError>,
}

pub fn crc32_mpeg(d: &[u8]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for &b in d {
        c ^= (b as u32) << 24;
        for _ in 0..8 {
            c = if c & 0x8000_0000 != 0 {
                (c << 1) ^ 0x04C1_1DB7
            } else {
                c << 1
            };
        }
    }
    c
}

fn ts33(b: &[u8]) -> i64 {
    ((((b[0] >> 1) & 7) as i64) << 30)
        | ((b[1] as i64) << 22)
        | (((b[2] >> 1) as i64) << 15)
        | ((b[3] as i64) << 7)
        | (b[4] >> 1) as i64
}

/// Parsed PES header.
#[derive(Clone, Copy, Debug)]
pub struct PesHeader {
    pub stream_id: u8,
    pub pts: i64,
    pub dts: i64,
    pub ext: Option<u8>,
    /// Offset of the payload.
    pub payload: usize,
}

pub fn pes_header(d: &[u8]) -> Option<PesHeader> {
    if d.len() < 6 || d[0] != 0 || d[1] != 0 || d[2] != 1 {
        return None;
    }
    let sid = d[3];
    let bare = PesHeader {
        stream_id: sid,
        pts: NOPTS,
        dts: NOPTS,
        ext: None,
        payload: 6,
    };
    if matches!(sid, 0xBC | 0xBE | 0xBF | 0xF0 | 0xF1 | 0xF2 | 0xF8 | 0xFF) {
        return Some(bare);
    }
    if d.len() < 9 {
        return None;
    }
    if d[6] & 0xC0 != 0x80 {
        // MPEG-1 style header is not used in TS; treat as no header extension.
        return Some(bare);
    }
    let flags = d[7];
    let end = 9 + d[8] as usize;
    if d.len() < end {
        return None;
    }
    let mut p = 9;
    let (mut pts, mut dts) = (NOPTS, NOPTS);
    if flags & 0x80 != 0 && p + 5 <= end {
        pts = ts33(&d[p..]);
        p += 5;
        if flags & 0x40 != 0 && p + 5 <= end {
            dts = ts33(&d[p..]);
            p += 5;
        }
    }
    let mut ext = None;
    if flags & 0x01 != 0 {
        // ESCR(6) ES_rate(3) trick mode(1) additional copy info(1) previous PES CRC(2)
        for (bit, len) in [(0x20, 6), (0x10, 3), (0x08, 1), (0x04, 1), (0x02, 2)] {
            if flags & bit != 0 {
                p += len;
            }
        }
        if p < end {
            let ef = d[p];
            p += 1;
            if ef & 0x80 != 0 {
                p += 16;
            }
            if ef & 0x40 != 0 && p < end {
                p += 1 + d[p] as usize;
            }
            if ef & 0x20 != 0 {
                p += 2;
            }
            if ef & 0x10 != 0 {
                p += 2;
            }
            if ef & 0x01 != 0 && p + 1 < end {
                ext = Some(d[p + 1] & 0x7F);
            }
        }
    }
    Some(PesHeader {
        stream_id: sid,
        pts,
        dts,
        ext,
        payload: end,
    })
}

/// Descriptor loop: (tag, body) pairs, stopping at a truncated one.
fn descriptors(b: &[u8]) -> impl Iterator<Item = (u8, &[u8])> {
    let mut i = 0;
    std::iter::from_fn(move || {
        if i + 2 > b.len() {
            return None;
        }
        let l = b[i + 1] as usize;
        if i + 2 + l > b.len() {
            return None;
        }
        let r = (b[i], &b[i + 2..i + 2 + l]);
        i += 2 + l;
        Some(r)
    })
}

/// Packet size, prefix (4 for 192-byte BDAV) and offset of the first packet: 5 syncs in a row.
pub fn sniff(head: &[u8]) -> Option<(u64, u64, u64)> {
    for &(size, pre) in &[(188usize, 0usize), (192, 4), (204, 0)] {
        for start in 0..size.min(head.len()) {
            if (0..5).all(|k| head.get(start + pre + k * size) == Some(&0x47)) {
                return Some((size as u64, pre as u64, start as u64));
            }
        }
    }
    None
}

impl Parser {
    pub fn new(max_pes: usize, max_buffered: usize) -> Self {
        Self {
            tracks: Vec::new(),
            st: Vec::new(),
            programs: Vec::new(),
            psi_prog: vec![0; 8192],
            pat_psi: Vec::new(),
            pid_map: vec![0; 8192],
            slots: Vec::new(),
            cc: vec![0xFF; 8192],
            out: VecDeque::new(),
            pool: Pool::default(),
            wrap: None,
            estimating: false,
            frozen: false,
            max_pes,
            budget: Budget {
                live: 0,
                max: max_buffered,
            },
            error: None,
        }
    }

    /// Returns a packet's buffer for reuse.
    pub fn recycle(&mut self, data: Vec<u8>) {
        self.pool.give(data);
    }

    pub fn pid_of(&self, stream: usize) -> u16 {
        self.tracks[stream].pid
    }

    pub fn unwrap_ts(&mut self, v: i64) -> i64 {
        if v == NOPTS {
            return v;
        }
        let w = *self.wrap.get_or_insert_with(|| {
            // The rule FFmpeg follows (measured by bisection): when the first timestamp is within
            // 60 s of the 33-bit wrap, values before the wrap become negative; else values after a
            // wrap get + 2^33.
            let r = v + 60 * 90000;
            if r >= WRAP {
                Wrap::Sub(r - WRAP + (1 << 32))
            } else if r >= (1 << 32) {
                Wrap::Add(r - (1 << 32))
            } else {
                Wrap::None
            }
        });
        match w {
            Wrap::Sub(l) if v >= l => v - WRAP,
            Wrap::Add(l) if v < l => v + WRAP,
            _ => v,
        }
    }

    /// Drops everything in flight (seek), keeping streams, PSI and the wrap rule.
    pub fn reset(&mut self) {
        for slot in &mut self.slots {
            slot.pes.active = false;
            slot.pes.data.clear();
            slot.pes.corrupt = false;
            self.budget.shrink(&mut slot.pes.data);
        }
        self.cc.fill(0xFF);
        while let Some(p) = self.out.pop_front() {
            self.recycle(p.data);
        }
        for i in 0..self.st.len() {
            let truehd = self.tracks.get(i).is_some_and(|t| t.codec == Codec::TrueHd);
            let s = &mut self.st[i];
            s.mlp_wait = truehd.then_some((None, 0));
            s.carry.clear();
            self.budget.shrink(&mut s.carry);
            s.next_pts = NOPTS;
            s.last_dts = NOPTS;
            s.au.clear();
            s.au.shrink(&mut self.budget);
            if let Some(h) = s.held.take() {
                self.recycle(h.data);
            }
        }
        self.error = None;
    }

    /// Waiting for its first payload to say whether it is audio (see `finish_pes`).
    pub fn to_sniff(&self, i: usize) -> bool {
        let t = &self.tracks[i];
        t.codec == Codec::Data
            && matches!(t.stream_type, 0x82 | 0x83 | 0x85 | 0x8A)
            && !self.st[i].sniffed
    }

    pub fn program_count(&self) -> usize {
        self.programs.len()
    }

    /// Program versions, so the tail parse can see a later PMT and forget it again.
    pub fn program_versions(&self) -> Vec<Option<u8>> {
        self.programs.iter().map(|p| p.version).collect()
    }

    /// Drops tracks from `count` on (added by the tail parse) and restores program versions.
    pub fn forget_late(&mut self, count: usize, versions: &[Option<u8>]) {
        if self.tracks.len() > count {
            let keep_slots = self
                .slots
                .iter()
                .position(|s| s.streams[0] >= count)
                .unwrap_or(self.slots.len());
            for slot in self.slots.drain(keep_slots..) {
                let pid = self.tracks[slot.streams[0]].pid;
                self.pid_map[pid as usize] = 0;
            }
            self.tracks.truncate(count);
            self.st.truncate(count);
        }
        for (p, &v) in self.programs.iter_mut().zip(versions) {
            p.version = v;
        }
        // Programs first seen in the tail are forgotten too (their PMT PIDs stay unmapped).
        for p in self.programs.drain(versions.len()..) {
            if self.pid_map[p.pmt_pid as usize] == PSI_MARK {
                self.pid_map[p.pmt_pid as usize] = 0;
            }
            self.psi_prog[p.pmt_pid as usize] = 0;
        }
    }

    /// State the tail parse of the duration estimate must not disturb.
    pub fn save_transient(&mut self) -> Transient {
        let pes = self
            .slots
            .iter_mut()
            .map(|s| std::mem::take(&mut s.pes))
            .collect();
        let cc = std::mem::replace(&mut self.cc, vec![0xFF; 8192]);
        let out = std::mem::take(&mut self.out);
        let st = self
            .st
            .iter_mut()
            .map(|s| StreamTransient {
                frame_dur: s.frame_dur,
                mlp_wait: s.mlp_wait.take(),
                carry: std::mem::take(&mut s.carry),
                next_pts: std::mem::replace(&mut s.next_pts, NOPTS),
                held: s.held.take(),
                last_dts: std::mem::replace(&mut s.last_dts, NOPTS),
                au: std::mem::take(&mut s.au),
            })
            .collect();
        // Everything counted by the budget was taken out; the tail parse starts from zero.
        let live = std::mem::replace(&mut self.budget.live, 0);
        let error = self.error.take();
        Transient {
            pes,
            cc,
            out,
            st,
            live,
            error,
        }
    }

    pub fn restore_transient(&mut self, saved: Transient) {
        let Transient {
            pes,
            cc,
            out,
            st,
            live,
            error,
        } = saved;
        for (slot, p) in self.slots.iter_mut().zip(pes) {
            slot.pes = p;
        }
        self.cc = cc;
        self.out = out;
        for (s, t) in self.st.iter_mut().zip(st) {
            s.frame_dur = t.frame_dur;
            s.mlp_wait = t.mlp_wait;
            s.carry = t.carry;
            s.next_pts = t.next_pts;
            s.held = t.held;
            s.last_dts = t.last_dts;
            s.au = t.au;
        }
        // The tail parse's buffers are gone; a Limit pending from the probe is still reported.
        self.budget.live = live;
        self.error = error;
    }

    /// One 188-byte transport packet at file offset `off` (of its 188/192/204-byte unit).
    pub fn push(&mut self, p: &[u8; 188], off: u64) {
        let tei = p[1] & 0x80 != 0;
        let pusi = p[1] & 0x40 != 0;
        let pid = (((p[1] & 0x1F) as u16) << 8) | p[2] as u16;
        let afc = (p[3] >> 4) & 3;
        let cc = p[3] & 0x0F;
        if pid == 0x1FFF || tei {
            return;
        }
        let mut o = 4usize;
        if afc & 2 != 0 {
            o += 1 + p[4] as usize;
        }
        if afc & 1 == 0 || o >= 188 {
            return;
        }
        let map = self.pid_map[pid as usize];
        // Continuity: a repeated counter is a duplicate packet; a gap marks the PES being built
        // corrupt (FFmpeg flags one packet, measured).
        let last = self.cc[pid as usize];
        if last != 0xFF {
            if last == cc {
                return;
            }
            if (last + 1) & 0x0F != cc && map != 0 && map != PSI_MARK {
                let pes = &mut self.slots[map as usize - 1].pes;
                if pes.active {
                    pes.corrupt = true;
                }
            }
        }
        self.cc[pid as usize] = cc;
        let payload = &p[o..];
        if pid == 0 || map == PSI_MARK {
            self.psi_data(pid, pusi, payload);
            return;
        }
        if map == 0 {
            return;
        }
        let si = map as usize - 1;
        if pusi {
            if self.slots[si].pes.active {
                self.finish_slot(si);
            }
            let pes = &mut self.slots[si].pes;
            pes.pos = off;
            pes.corrupt = false;
            pes.data.clear();
            pes.active = self.budget.grow(&mut pes.data, payload);
            if !pes.active {
                self.error = Some(ParseError::Limit);
                return;
            }
        } else {
            let max = self.max_pes;
            let pes = &mut self.slots[si].pes;
            if !pes.active {
                return;
            }
            // An unbounded (length 0) PES that never ends, or one the total budget has no room
            // for: drop it.
            if pes.data.len() + payload.len() > max || !self.budget.grow(&mut pes.data, payload) {
                pes.active = false;
                pes.data.clear();
                self.budget.shrink(&mut pes.data);
                self.error = Some(ParseError::Limit);
                return;
            }
        }
        // A PES with a stated length is complete as soon as its bytes are in.
        let d = &self.slots[si].pes.data;
        if d.len() >= 6 {
            let len = ((d[4] as usize) << 8) | d[5] as usize;
            if len != 0 && d.len() >= 6 + len {
                self.slots[si].pes.data.truncate(6 + len);
                self.finish_slot(si);
            }
        }
    }

    fn finish_slot(&mut self, si: usize) {
        let slot = &mut self.slots[si];
        slot.pes.active = false;
        let data = std::mem::take(&mut slot.pes.data);
        let (pos, corrupt) = (slot.pes.pos, slot.pes.corrupt);
        self.finish_pes(si, &data, pos, corrupt);
        let pes = &mut self.slots[si].pes;
        pes.data = data;
        pes.data.clear();
        self.budget.shrink(&mut pes.data);
    }

    /// End of data: completes PES in progress (in file order) and outputs what is held.
    pub fn flush(&mut self) {
        loop {
            let next = self
                .slots
                .iter()
                .enumerate()
                .filter(|(_, s)| s.pes.active)
                .min_by_key(|(_, s)| s.pes.pos)
                .map(|(i, _)| i);
            let Some(i) = next else { break };
            self.finish_slot(i);
        }
        for i in 0..self.st.len() {
            if self.tracks[i].codec.au_split() {
                self.drain_au(i, true, false);
                self.st[i].au.shrink(&mut self.budget);
            } else if let Some(mut p) = self.st[i].held.take() {
                if p.duration == 0 {
                    p.duration = self.st[i].frame_dur;
                }
                self.out.push_back(p);
            }
        }
    }

    // ------------------------------------------------------------------ PSI

    fn psi_data(&mut self, pid: u16, pusi: bool, payload: &[u8]) {
        let prog = self.prog_of(pid);
        let mut buf = match prog {
            Some(i) => std::mem::take(&mut self.programs[i].psi),
            None => std::mem::take(&mut self.pat_psi),
        };
        if pusi {
            let ptr = payload[0] as usize;
            if ptr < payload.len() {
                buf.extend_from_slice(&payload[1..1 + ptr]);
                self.sections(pid, &mut buf);
                buf.clear();
                buf.extend_from_slice(&payload[1 + ptr..]);
            }
        } else if !buf.is_empty() {
            buf.extend_from_slice(payload);
        }
        self.sections(pid, &mut buf);
        // A PAT may have added programs; find the PMT's buffer again.
        let prog = self.prog_of(pid);
        match prog {
            Some(i) => self.programs[i].psi = buf,
            None if pid == 0 => self.pat_psi = buf,
            None => {}
        }
    }

    fn prog_of(&self, pid: u16) -> Option<usize> {
        match self.psi_prog[pid as usize] {
            0 => None,
            _ if pid == 0 => None,
            i => Some(i as usize - 1),
        }
    }

    /// Handles and removes the complete sections at the start of `buf`.
    fn sections(&mut self, pid: u16, buf: &mut Vec<u8>) {
        let mut at = 0;
        loop {
            let b = &buf[at..];
            if b.len() < 3 || b[0] == 0xFF {
                if b.first() == Some(&0xFF) {
                    at = buf.len();
                }
                break;
            }
            let len = 3 + ((((b[1] & 0x0F) as usize) << 8) | b[2] as usize);
            if b.len() < len {
                break;
            }
            let s = &buf[at..at + len];
            if crc32_mpeg(s) == 0 && s.len() >= 12 {
                match s[0] {
                    0 if pid == 0 => self.pat(s),
                    2 if self.pmt_changed(pid, s) => {
                        let s = s.to_vec();
                        self.pmt(pid, &s);
                    }
                    _ => {}
                }
            }
            at += len;
        }
        buf.drain(..at);
    }

    fn pat(&mut self, s: &[u8]) {
        let end = s.len() - 4;
        let mut i = 8;
        while i + 4 <= end {
            let num = ((s[i] as u16) << 8) | s[i + 1] as u16;
            let pid = (((s[i + 2] & 0x1F) as u16) << 8) | s[i + 3] as u16;
            // At most MAX_PROGRAMS programs, so these lookups stay short.
            if num != 0
                && self.programs.len() < MAX_PROGRAMS
                && !self.programs.iter().any(|p| p.number == num)
            {
                if self.psi_prog[pid as usize] == 0 {
                    self.psi_prog[pid as usize] = self.programs.len() as u8 + 1;
                }
                self.programs.push(Program {
                    number: num,
                    pmt_pid: pid,
                    ..Default::default()
                });
                if pid != 0 && self.pid_map[pid as usize] == 0 {
                    self.pid_map[pid as usize] = PSI_MARK;
                }
            }
            i += 4;
        }
    }

    /// A PMT section for a known program with a version not seen yet (repeats cost nothing).
    fn pmt_changed(&self, pid: u16, s: &[u8]) -> bool {
        let num = ((s[3] as u16) << 8) | s[4] as u16;
        let version = (s[5] >> 1) & 0x1F;
        self.programs
            .iter()
            .any(|p| p.pmt_pid == pid && p.number == num && p.version != Some(version))
    }

    fn pmt(&mut self, pid: u16, s: &[u8]) {
        let num = ((s[3] as u16) << 8) | s[4] as u16;
        let version = (s[5] >> 1) & 0x1F;
        let Some(pi) = self
            .programs
            .iter()
            .position(|p| p.pmt_pid == pid && p.number == num)
        else {
            return;
        };
        if self.programs[pi].version == Some(version) {
            return;
        }
        self.programs[pi].version = Some(version);
        if self.frozen {
            // The stream list is fixed at open, as the wrapper uses it (later streams dropped).
            return;
        }
        let pil = (((s[10] & 0x0F) as usize) << 8) | s[11] as usize;
        let end = s.len() - 4;
        // A section too short for its fixed fields (a valid CRC does not make it long enough).
        if end < 12 {
            return;
        }
        let hdmv = descriptors(&s[12..(12 + pil).min(end)])
            .any(|(tag, body)| tag == 0x05 && body.len() >= 4 && &body[..4] == b"HDMV");
        let mut i = 12 + pil;
        while i + 5 <= end {
            let st = s[i];
            let epid = (((s[i + 1] & 0x1F) as u16) << 8) | s[i + 2] as u16;
            let el = (((s[i + 3] & 0x0F) as usize) << 8) | s[i + 4] as usize;
            let desc = &s[(i + 5).min(end)..(i + 5 + el).min(end)];
            i += 5 + el;
            if self.pid_map[epid as usize] != 0 || epid == 0 || epid == 0x1FFF {
                continue;
            }
            self.add_stream(epid, st, desc, hdmv);
        }
    }

    fn add_stream(&mut self, pid: u16, st: u8, desc: &[u8], hdmv: bool) {
        let reg = descriptors(desc)
            .find(|(t, b)| *t == 0x05 && b.len() >= 4)
            .map(|(_, b)| [b[0], b[1], b[2], b[3]]);
        let has = |tag: u8| descriptors(desc).any(|(t, _)| t == tag);
        // The extension descriptor (0x7F) with tag 0x80: Opus's channel_config_code.
        let opus = descriptors(desc)
            .find(|(t, b)| *t == 0x7F && b.len() >= 2 && b[0] == 0x80)
            .and_then(|(_, b)| es::opus_head(b[1]));
        let codec = match st {
            0x01 => Codec::Mpeg1Video,
            0x02 => Codec::Mpeg2Video,
            0x03 | 0x04 => Codec::Mp3,
            0x0F => Codec::Aac,
            0x10 => Codec::Mpeg4,
            0x11 => Codec::AacLatm,
            0x1B => Codec::H264,
            0x24 => Codec::Hevc,
            0xEA => Codec::Vc1,
            0x81 => Codec::Ac3,
            0x87 => Codec::Eac3,
            0x80 if hdmv => Codec::PcmBluray,
            0x82 | 0x85 | 0x86 | 0xA2 if hdmv => Codec::Dts,
            0x83 if hdmv => Codec::TrueHd,
            0x84 | 0xA1 if hdmv => Codec::Eac3,
            0x90 if hdmv => Codec::Pgs,
            0x92 if hdmv => Codec::PgsText,
            0x06 if has(0x6A) => Codec::Ac3,
            0x06 if has(0x7A) => Codec::Eac3,
            0x06 if has(0x7B) => Codec::Dts,
            // Otherwise the registration says it, for any stream type without a meaning here.
            _ => match reg.as_ref() {
                Some(b"AC-3") => Codec::Ac3,
                Some(b"EAC3") => Codec::Eac3,
                Some(b"DTS1" | b"DTS2" | b"DTS3") => Codec::Dts,
                Some(b"Opus") if st == 0x06 && opus.is_some() => Codec::Opus,
                _ if st == 0x06 && has(0x59) => Codec::DvbSub,
                _ if st == 0x06 && has(0x56) => Codec::DvbTeletext,
                _ => Codec::Data,
            },
        };
        let idx = self.tracks.len();
        let mut t = Track::new(idx, pid, st, codec);
        if codec == Codec::Opus
            && let Some((head, channels)) = opus
        {
            t.extradata = Some(head);
            t.sample_rate = 48000;
            t.channels = channels;
        }
        for (tag, b) in descriptors(desc) {
            match tag {
                0x0A if b.len() >= 4 => {
                    t.language = Some(String::from_utf8_lossy(&b[..3]).into_owned());
                    t.disposition |= match b[3] {
                        1 => super::DISPOSITION_CLEAN_EFFECTS,
                        2 => super::DISPOSITION_HEARING_IMPAIRED,
                        3 => super::DISPOSITION_VISUAL_IMPAIRED,
                        _ => 0,
                    };
                }
                0x59 if b.len() >= 8 => {
                    t.language = Some(String::from_utf8_lossy(&b[..3]).into_owned());
                    // FFmpeg's DVB subtitle extradata: composition and ancillary page ids, then
                    // the subtitling type.
                    let mut x = b[4..8].to_vec();
                    x.push(b[3]);
                    t.extradata = Some(x);
                    if (0x20..=0x25).contains(&b[3]) {
                        t.disposition |= super::DISPOSITION_HEARING_IMPAIRED;
                    }
                }
                // Teletext: 5 bytes per page (language, then type/magazine and page number). FFmpeg
                // keeps the two page bytes of every entry as extradata and lists the languages
                // ("eng,eng"); the ABI has room for the first.
                0x56 if !b.is_empty() && b.len() % 5 == 0 => {
                    t.language = Some(String::from_utf8_lossy(&b[..3]).into_owned());
                    t.extradata = Some(
                        b.as_chunks::<5>()
                            .0
                            .iter()
                            .flat_map(|e| [e[3], e[4]])
                            .collect(),
                    );
                }
                _ => {}
            }
        }
        let mut state = StreamState {
            next_pts: NOPTS,
            last_dts: NOPTS,
            end_ts: NOPTS,
            ..Default::default()
        };
        if codec == Codec::TrueHd {
            state.ext_filter = Some(0);
        }
        self.tracks.push(t);
        self.st.push(state);
        let mut slot = PidSlot {
            streams: [idx, idx],
            count: 1,
            pes: PesBuf::default(),
        };
        if codec == Codec::TrueHd {
            // Blu-ray TrueHD PIDs also carry the AC-3 core (stream_id_extension 0x76): FFmpeg
            // exposes it as the next stream, without the language, even when no core is present
            // (measured).
            let j = self.tracks.len();
            let mut c = Track::new(j, pid, st, Codec::Ac3);
            c.truehd_core = true;
            self.tracks.push(c);
            self.st.push(StreamState {
                ext_filter: Some(0x76),
                next_pts: NOPTS,
                last_dts: NOPTS,
                end_ts: NOPTS,
                ..Default::default()
            });
            slot.streams[1] = j;
            slot.count = 2;
        }
        self.slots.push(slot);
        self.pid_map[pid as usize] = self.slots.len() as u16;
    }

    // ------------------------------------------------------------------ PES -> packets

    fn finish_pes(&mut self, slot: usize, data: &[u8], pos: u64, corrupt: bool) {
        let Some(h) = pes_header(data) else { return };
        let (streams, count) = (self.slots[slot].streams, self.slots[slot].count);
        let si = if count > 1 {
            let want = if h.stream_id == 0xFD && h.ext == Some(0x76) {
                0x76
            } else {
                0
            };
            match streams[..count]
                .iter()
                .copied()
                .find(|&i| self.st[i].ext_filter == Some(want))
            {
                Some(i) => i,
                None => return,
            }
        } else {
            // A TrueHD PID that gave one stream only (sniffed below): its AC-3 core isn't TrueHD.
            if self.tracks[streams[0]].codec == Codec::TrueHd && h.ext == Some(0x76) {
                return;
            }
            streams[0]
        };
        let pts = self.unwrap_ts(h.pts);
        let dts = self.unwrap_ts(h.dts);
        let mut payload = &data[h.payload.min(data.len())..];
        let pos = pos as i64;
        // A private stream (0x06) with no descriptor saying what it is: FFmpeg identifies it from
        // the payload (measured: a DTS stream with an empty ES_info loop is reported as dts).
        if self.tracks[si].codec == Codec::Data
            && self.tracks[si].stream_type == 0x06
            && !self.st[si].sniffed
        {
            self.st[si].sniffed = true;
            let c = if payload.starts_with(&[0x7F, 0xFE, 0x80, 0x01]) {
                Some(Codec::Dts)
            } else if payload.starts_with(&[0x0B, 0x77]) {
                Some(if payload.len() > 5 && payload[5] >> 3 > 10 {
                    Codec::Eac3
                } else {
                    Codec::Ac3
                })
            } else if payload.len() > 1 && payload[0] == 0xFF && payload[1] & 0xF6 == 0xF0 {
                Some(Codec::Aac)
            } else {
                None
            };
            if let Some(c) = c {
                self.tracks[si].codec = c;
            }
        }
        // Audio types of Blu-ray without its registration: taken at their word only when the first payload is a
        // frame of that codec (0x82 can be subtitles elsewhere). Not after open, when the streams are fixed.
        if self.to_sniff(si) && !self.frozen {
            self.st[si].sniffed = true;
            let dts = matches!(es::audio_frame(Codec::Dts, payload), Probe::Frame(_));
            match self.tracks[si].stream_type {
                0x83 if es::mlp_major_sync(payload) => self.tracks[si].codec = Codec::TrueHd,
                0x82 | 0x85 | 0x8A if dts => self.tracks[si].codec = Codec::Dts,
                _ => {}
            }
        }
        let codec = self.tracks[si].codec;
        // DVB subtitles: FFmpeg's packet drops data_identifier and subtitle_stream_id (2 bytes) and
        // the end_of_PES_data_field_marker 0xFF (measured).
        if codec == Codec::DvbSub
            && payload.len() >= 3
            && payload[0] == 0x20
            && payload[payload.len() - 1] == 0xFF
        {
            payload = &payload[2..payload.len() - 1];
        }
        if codec.is_video() {
            self.video_pes(si, codec, pts, dts, pos, payload, corrupt);
        } else if codec.framed_audio() {
            self.split_audio(si, pts, pos, payload, corrupt);
        } else if codec == Codec::PcmBluray {
            let mut dur = 0;
            if let Some((rate, ch, bits)) = es::pcm_bluray_header(payload) {
                let t = &mut self.tracks[si];
                t.sample_rate = rate;
                t.channels = ch;
                let coded = (ch + 1) & !1;
                let bps = if bits == 16 { 2 } else { 3 };
                let samples = (payload.len().saturating_sub(4)) as i64 / (coded as i64 * bps);
                dur = samples * 90000 / rate as i64;
            }
            let data = self.pool.take(payload);
            self.out.push_back(OutPacket {
                stream: si,
                pts,
                dts: pts,
                duration: dur,
                pos,
                key: true,
                corrupt,
                data,
            });
        } else {
            let t = &mut self.tracks[si];
            if codec == Codec::Pgs && t.width == 0 && payload.len() >= 7 && payload[0] == 0x16 {
                // Presentation composition segment: video width and height (FFmpeg reports them).
                t.width = ((payload[3] as u32) << 8) | payload[4] as u32;
                t.height = ((payload[5] as u32) << 8) | payload[6] as u32;
            }
            let data = self.pool.take(payload);
            self.out.push_back(OutPacket {
                stream: si,
                pts,
                dts: if dts != NOPTS { dts } else { pts },
                duration: 0,
                pos,
                key: true,
                corrupt,
                data,
            });
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn video_pes(
        &mut self,
        si: usize,
        codec: Codec,
        pts: i64,
        dts: i64,
        pos: i64,
        payload: &[u8],
        corrupt: bool,
    ) {
        let s = &mut self.st[si];
        let d = if dts != NOPTS { dts } else { pts };
        if codec.au_split() && self.estimating {
            // FFmpeg's end-of-file estimate counts a video PES as one unit, however many access
            // units it holds: its pts plus the smallest PES-to-PES dts step (measured on PES
            // carrying 2, 3 and 7 access units).
            if d != NOPTS && s.last_dts != NOPTS && d > s.last_dts {
                let step = d - s.last_dts;
                if s.pes_dur == 0 || step < s.pes_dur {
                    s.pes_dur = step;
                }
                s.pes_sum = s.pes_sum.saturating_add(step);
                s.pes_n += 1;
            }
            if d != NOPTS {
                s.last_dts = d;
            }
            let t = &mut self.tracks[si];
            if t.extradata.is_none() {
                t.extradata = es::parameter_sets(codec, payload);
            }
            if pts != NOPTS {
                self.out.push_back(OutPacket {
                    stream: si,
                    pts,
                    dts: d,
                    duration: std_frame_dur(s.pes_dur, s.pes_sum, s.pes_n),
                    pos,
                    key: false,
                    corrupt,
                    data: Vec::new(),
                });
            }
            return;
        }
        if codec.au_split() {
            // The frame duration follows the access units (`AuSplitter::begin`).
            let meta = AuMeta {
                pts,
                dts: d,
                pos,
                duration: 0,
            };
            if !s.au.push(payload, meta, &mut self.budget) {
                s.au.clear();
                s.au.shrink(&mut self.budget);
                self.error = Some(ParseError::Limit);
                return;
            }
            self.drain_au(si, false, corrupt);
            let s = &mut self.st[si];
            if s.au.held() > self.max_pes {
                s.au.clear();
                self.error = Some(ParseError::Limit);
            }
            s.au.shrink(&mut self.budget);
            return;
        }
        if d != NOPTS && s.last_dts != NOPTS && d > s.last_dts {
            let step = d - s.last_dts;
            if s.frame_dur == 0 || step < s.frame_dur {
                s.frame_dur = step;
            }
        }
        if d != NOPTS {
            s.last_dts = d;
        }
        let t = &mut self.tracks[si];
        if t.extradata.is_none()
            && matches!(codec, Codec::Mpeg1Video | Codec::Mpeg2Video)
            && let Some((w, h, n, dd, x)) = es::mpeg12_sequence(payload)
        {
            t.width = w;
            t.height = h;
            t.frame_rate = (n, dd);
            if n > 0 {
                s.frame_dur = (90000 * dd as i64 + n as i64 / 2) / n as i64;
            }
            t.extradata = Some(x);
        }
        let key = es::video_key(codec, payload);
        let data = self.pool.take(payload);
        let pkt = OutPacket {
            stream: si,
            pts,
            dts: d,
            duration: s.frame_dur,
            pos,
            key,
            corrupt: false,
            data,
        };
        if let Some(mut prev) = s.held.replace(pkt) {
            // FFmpeg flags the access unit its parser outputs while the damaged PES goes in: the
            // previous one (measured on a continuity jump).
            prev.corrupt |= corrupt;
            if prev.duration == 0 {
                prev.duration = s.frame_dur;
            }
            self.out.push_back(prev);
        }
    }

    /// Outputs the access units the splitter has completed.
    fn drain_au(&mut self, si: usize, last: bool, corrupt: bool) {
        let codec = self.tracks[si].codec;
        loop {
            let s = &mut self.st[si];
            let known = s.frame_dur != 0;
            let step = s.au.step(codec, &mut s.frame_dur, last);
            let frame_dur = s.frame_dur;
            if !known && frame_dur != 0 {
                // Access units output before the first dts step was known (several in the first
                // PES) get the frame duration too, if still queued: FFmpeg knows it from the frame
                // rate by then (measured).
                for p in self.out.iter_mut() {
                    if p.stream == si && p.duration == 0 {
                        p.duration = frame_dur;
                    }
                }
            }
            let Step::Au(len, meta) = step else {
                break;
            };
            let s = &mut self.st[si];
            let au = s.au.au(len);
            let t = &mut self.tracks[si];
            if t.extradata.is_none() {
                t.extradata = es::parameter_sets(codec, au);
            }
            let key = es::video_key(codec, au);
            let data = self.pool.take(au);
            s.au.consume(len);
            self.out.push_back(OutPacket {
                stream: si,
                pts: meta.pts,
                dts: meta.dts,
                duration: if meta.duration == 0 {
                    frame_dur
                } else {
                    meta.duration
                },
                pos: meta.pos,
                key,
                corrupt,
                data,
            });
        }
    }

    fn split_audio(&mut self, si: usize, pts: i64, pos: i64, payload: &[u8], corrupt: bool) {
        let Parser {
            tracks,
            st,
            out,
            pool,
            estimating,
            budget,
            error,
            ..
        } = self;
        let (t, s) = (&mut tracks[si], &mut st[si]);
        let mut data = std::mem::take(&mut s.carry);
        let new_start = data.len();
        if !budget.grow(&mut data, payload) {
            data.clear();
            budget.shrink(&mut data);
            s.carry = data;
            *error = Some(ParseError::Limit);
            return;
        }
        let mut pending = Some(pos);
        let mut pending_pts = pts;
        let mut i = 0;
        let mut first_dur = None;
        // AC-3, E-AC-3 and DTS: FFmpeg outputs the last frame of a PES only when the stream's next
        // PES arrives (measured interleaving); AAC, LATM, MPEG audio and TrueHD come out at once.
        let mut last: Option<OutPacket> = None;
        let mut released_held = false;
        while i < data.len() {
            let f = match es::audio_frame(t.codec, &data[i..]) {
                Probe::NeedMore => break,
                Probe::NoSync => {
                    i += 1;
                    continue;
                }
                Probe::Frame(f) => f,
            };
            if f.len == 0 || i + f.len > data.len() {
                break;
            }
            let frame = &data[i + f.head..i + f.len];
            if t.codec == Codec::Mp3 && f.layer == 2 {
                t.codec = Codec::Mp2;
            } else if t.codec == Codec::Mp3 && f.layer == 1 {
                t.codec = Codec::Mp1;
            }
            if t.codec == Codec::Ac3 && frame.len() > 5 && frame[5] >> 3 > 10 {
                t.codec = Codec::Eac3;
            }
            if f.rate > 0 && (t.sample_rate == 0 || f.key) {
                t.sample_rate = f.rate;
            }
            if f.channels > 0 && t.channels == 0 {
                t.channels = f.channels;
            }
            if t.codec == Codec::AacLatm
                && !s.latm_done
                && let Some((asc, rate, ch)) = es::latm_config(frame)
            {
                t.extradata = Some(asc);
                t.sample_rate = rate;
                t.channels = ch;
                s.latm_done = true;
            }
            let rate = if t.sample_rate > 0 {
                t.sample_rate
            } else {
                48000
            };
            // FFmpeg's packet duration is one frame rounded down (compute_frame_duration, AV_ROUND_DOWN; 44.1 kHz
            // AAC: 2089); the frames after the first in a PES get their pts from av_add_stable (see add_stable).
            let dur = f.samples as i64 * 90000 / rate as i64;
            let (fpts, fpos) = match pending {
                Some(p) if i >= new_start => {
                    pending = None;
                    let fp = if pending_pts != NOPTS {
                        pending_pts
                    } else {
                        s.next_pts
                    };
                    pending_pts = NOPTS;
                    (fp, p)
                }
                _ => (s.next_pts, -1),
            };
            if fpts != NOPTS {
                s.next_pts = add_stable(fpts, f.samples as i64, rate as i64);
            }
            first_dur.get_or_insert(dur);
            i += f.len;
            if *estimating {
                continue;
            }
            // After a seek FFmpeg's TrueHD parser outputs nothing until an access unit with a major sync, which
            // takes the first frame's pts and pos; the frames after it run on from there (measured with 9.1).
            let (mut fpts, mut fpos) = (fpts, fpos);
            if let Some((first, dropped)) = &mut s.mlp_wait {
                let (p0, q0) = *first.get_or_insert((fpts, fpos));
                if !es::mlp_major_sync(frame) && *dropped < MLP_WAIT_MAX {
                    *dropped += 1;
                    continue;
                }
                s.mlp_wait = None;
                (fpts, fpos) = (p0, q0);
                if fpts != NOPTS {
                    s.next_pts = add_stable(fpts, f.samples as i64, rate as i64);
                }
            }
            let pkt = OutPacket {
                stream: si,
                pts: fpts,
                dts: fpts,
                duration: dur,
                pos: fpos,
                key: f.key,
                corrupt,
                data: pool.take(frame),
            };
            if matches!(t.codec, Codec::Ac3 | Codec::Eac3 | Codec::Dts) {
                if !released_held {
                    released_held = true;
                    if let Some(h) = s.held.take() {
                        out.push_back(h);
                    }
                }
                if let Some(prev) = last.replace(pkt) {
                    out.push_back(prev);
                }
            } else {
                if let Some(prev) = last.take() {
                    out.push_back(prev);
                }
                out.push_back(pkt);
            }
        }
        if let Some(l) = last {
            s.held = Some(l);
        }
        data.drain(..i);
        budget.shrink(&mut data);
        s.carry = data;
        if *estimating {
            // FFmpeg's end-of-file duration estimate counts a PES as one unit: its pts plus one
            // frame (measured: AAC/MP2/AC-3 ends match only this way); E-AC-3, DTS and Opus count with
            // duration 0 there.
            if let Some(d) = first_dur
                && pts != NOPTS
            {
                let duration = if matches!(t.codec, Codec::Eac3 | Codec::Dts | Codec::Opus) {
                    0
                } else {
                    d
                };
                out.push_back(OutPacket {
                    stream: si,
                    pts,
                    dts: pts,
                    duration,
                    pos,
                    key: true,
                    corrupt,
                    data: Vec::new(),
                });
            }
        }
    }

    /// Kind of a track (for the probe's stop rule).
    pub fn kind(&self, i: usize) -> Kind {
        self.tracks[i].codec.kind()
    }
}
