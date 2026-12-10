//! H.264/HEVC access-unit splitting across PES boundaries (Annex B byte stream).
//!
//! Broadcast encoders may put several access units in one PES, or let an access unit straddle two
//! PES. FFmpeg's TS output was measured on fixtures re-cut that way (`gen.sh`, `regroup.py`):
//! - an access unit ends where the next one starts; the 4-byte start code (with its zero_byte,
//!   even when that byte ended the previous PES) belongs to the next access unit;
//! - an access unit takes the pts, dts and byte position of the PES that holds its NAL header byte
//!   (HEVC: the byte after its 2-byte header),
//!   unless an earlier access unit of that PES already took them: then pts, dts and pos are unset
//!   (NOPTS, -1). A PES in which no access unit begins gives its timestamps to none;
//! - when the start code itself straddles the PES boundary (header in the new PES), the access
//!   unit gets the new PES's timestamps but does not use them up: the next access unit beginning
//!   inside that PES gets the same pts, dts and pos.
//!
//! Access-unit starts (FFmpeg 9.1's parsers, measured; H.264 7.4.1.2.3, H.265 7.4.2.4.4 for the NAL
//! types): once a picture has begun (a VCL NAL with H.264 first_mb_in_slice = 0, HEVC
//! first_slice_segment_in_pic_flag = 1; H.264 slice, data partition A or IDR, HEVC VCL types 0-9 and
//! 16-21), the next such VCL NAL, or a boundary NAL, starts a new access unit: H.264 SEI, SPS, PPS or
//! access unit delimiter; HEVC VPS to end of bitstream (32-37), prefix SEI and types 41-44 and 48-55.
//! A boundary NAL before any picture has begun does not split (a PPS ending one PES followed by the
//! delimiter of the next stays one access unit). HEVC NAL units with nuh_layer_id > 0 are ignored.
//! With one access unit per PES (most files) packets equal the PES payloads.

use super::NOPTS;
use super::es::Codec;
use super::parser::{Budget, KEEP_CAP};

/// Bytes before the first start code are kept for the first access unit up to this much (a cut access unit's
/// tail after a seek); input without start codes past it is dropped.
const LEAD_MAX: usize = 4 << 20;

/// Timestamps and position an access unit carries out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AuMeta {
    pub pts: i64,
    pub dts: i64,
    pub pos: i64,
    /// Frame duration known when the access unit started (0 = take the stream's at output).
    pub duration: i64,
}

impl AuMeta {
    const NONE: AuMeta = AuMeta {
        pts: NOPTS,
        dts: NOPTS,
        pos: -1,
        duration: 0,
    };
}

/// A PES whose bytes are in the buffer, until an access unit takes its timestamps.
#[derive(Clone, Copy, Debug)]
struct PesMark {
    /// Buffer offset of its first payload byte.
    at: usize,
    meta: AuMeta,
    taken: bool,
}

pub struct AuSplitter {
    /// From `head`: the access unit in progress, then bytes not yet scanned.
    buf: Vec<u8>,
    head: usize,
    /// Scanning resumes here (absolute buffer offset).
    scan: usize,
    /// An access unit has started at `head`.
    active: bool,
    /// A picture has begun in the access unit in progress (a first-slice VCL NAL was seen).
    vcl_seen: bool,
    meta: Option<AuMeta>,
    /// The last two PES (a start code split across a PES boundary may need the earlier one).
    marks: [Option<PesMark>; 2],
    /// dts of the last access unit that had one, and access units begun since (frame duration).
    last_dts: i64,
    since: i64,
}

impl Default for AuSplitter {
    fn default() -> Self {
        Self {
            buf: Vec::new(),
            head: 0,
            scan: 0,
            active: false,
            vcl_seen: false,
            meta: None,
            marks: [None, None],
            last_dts: NOPTS,
            since: 0,
        }
    }
}

/// Outcome of one scanning step.
pub enum Step {
    /// `buf[..len]` of [`AuSplitter::au`] is a complete access unit with this meta.
    Au(usize, AuMeta),
    /// Everything scanned; wait for the next PES.
    Need,
}

impl AuSplitter {
    pub fn clear(&mut self) {
        self.buf.clear();
        self.head = 0;
        self.scan = 0;
        self.active = false;
        self.vcl_seen = false;
        self.meta = None;
        self.marks = [None, None];
        self.last_dts = NOPTS;
        self.since = 0;
    }

    /// Bytes held (access unit in progress plus unscanned input).
    pub fn held(&self) -> usize {
        self.buf.len() - self.head
    }

    /// Drops what earlier calls handed out, so the buffer starts at the access unit in progress.
    fn compact(&mut self) {
        if self.head > 0 {
            // Drop what earlier calls handed out; keeps the buffer from growing.
            self.buf.copy_within(self.head.., 0);
            self.buf.truncate(self.buf.len() - self.head);
            self.scan -= self.head;
            for m in self.marks.iter_mut().flatten() {
                m.at = m.at.saturating_sub(self.head);
            }
            self.head = 0;
        }
    }

    /// Gives back a large buffer's capacity once it holds little ([`Budget::shrink`]).
    pub fn shrink(&mut self, budget: &mut Budget) {
        if self.buf.capacity() > KEEP_CAP && self.held() <= KEEP_CAP {
            self.compact();
            budget.shrink(&mut self.buf);
        }
    }

    /// Appends one PES payload with its timestamps (pts/dts already unwrapped, NOPTS if absent).
    /// False, with nothing appended, when the budget has no room for it.
    pub fn push(&mut self, payload: &[u8], meta: AuMeta, budget: &mut Budget) -> bool {
        self.compact();
        if !budget.grow(&mut self.buf, payload) {
            return false;
        }
        self.marks[0] = self.marks[1].take();
        self.marks[1] = Some(PesMark {
            at: self.buf.len() - payload.len(),
            meta,
            taken: false,
        });
        true
    }

    /// The complete access unit reported by the last [`Step::Au`]; call [`AuSplitter::consume`]
    /// with its length afterwards.
    pub fn au(&self, len: usize) -> &[u8] {
        &self.buf[self.head..self.head + len]
    }

    pub fn consume(&mut self, len: usize) {
        self.head += len;
    }

    /// Takes the timestamps for an access unit whose start code is at `sc` and whose deciding byte
    /// (H.264: the NAL header; HEVC: the byte after the 2-byte header, measured) is at `key`.
    fn take_meta(&mut self, sc: usize, key: usize) -> AuMeta {
        for m in self.marks.iter_mut().rev().flatten() {
            if m.at <= key {
                if m.taken {
                    return AuMeta::NONE;
                }
                // A start code that straddles the PES boundary takes the new PES's timestamps
                // without using them up: the next access unit beginning inside that PES gets them
                // again (measured).
                if m.at <= sc {
                    m.taken = true;
                }
                return m.meta;
            }
        }
        AuMeta::NONE
    }

    /// Meta of an access unit whose start code is at `sc` (see `take_meta` for `key`). Updates
    /// `frame_dur`, the stream's smallest dts step per access unit (FFmpeg's video durations,
    /// measured: a step over k access units without dts counts k frames). The first access unit
    /// after a (re)start does not count: entering mid-stream can pair it with the wrong PES.
    fn begin(&mut self, sc: usize, key: usize, frame_dur: &mut i64, first: bool) -> AuMeta {
        let mut meta = self.take_meta(sc, key);
        if first {
            self.last_dts = NOPTS;
            self.since = 0;
        } else if meta.dts != NOPTS {
            if self.last_dts != NOPTS && meta.dts > self.last_dts && self.since > 0 {
                let step = (meta.dts - self.last_dts) / self.since;
                if step > 0 && (*frame_dur == 0 || step < *frame_dur) {
                    *frame_dur = step;
                }
            }
            self.last_dts = meta.dts;
            self.since = 0;
        }
        self.since += 1;
        meta.duration = *frame_dur;
        meta
    }

    /// Scans for the next access-unit boundary. `frame_dur` is the stream's frame duration, kept
    /// up to date as access units begin. At the end of the stream (`last`) the access unit in
    /// progress is returned once.
    pub fn step(&mut self, codec: Codec, frame_dur: &mut i64, last: bool) -> Step {
        let hevc = codec == Codec::Hevc;
        loop {
            let from = self.scan;
            let Some(rel) = super::es::start_codes(&self.buf[from..]).next() else {
                // Keep the last two bytes: they may begin a start code.
                self.scan = self.buf.len().saturating_sub(2).max(from);
                break;
            };
            let s = from + rel;
            // The NAL header decides; a VCL NAL also needs the byte holding its first-slice flag,
            // and the PES is chosen by the byte at key_at (see `take_meta`).
            let first_at = s + if hevc { 5 } else { 4 };
            let key_at = s + if hevc { 5 } else { 3 };
            let Some(&h) = self.buf.get(s + 3) else {
                if !last {
                    self.scan = s;
                    break;
                }
                self.scan = s + 3;
                continue;
            };
            let vcl_type = if hevc {
                (h >> 1) & 0x3F < 32
            } else {
                matches!(h & 0x1F, 1..=5)
            };
            let need = if vcl_type {
                first_at.max(key_at)
            } else {
                key_at
            };
            if need >= self.buf.len() && !last {
                self.scan = s;
                break;
            }
            self.scan = s + 3;
            // (starts a new access unit, begins a picture)
            let first = self.buf.get(first_at).is_some_and(|b| b & 0x80 != 0);
            let (new_au, vcl) = if hevc {
                let t = (h >> 1) & 0x3F;
                let layer = ((h & 1) << 5) | self.buf.get(s + 4).map_or(0, |b| b >> 3);
                match t {
                    _ if layer > 0 => (false, false),
                    0..=9 | 16..=21 if first => (self.vcl_seen, true),
                    32..=37 | 39 | 41..=44 | 48..=55 => (self.vcl_seen, false),
                    _ => (false, false),
                }
            } else {
                match h & 0x1F {
                    1 | 2 | 5 if first => (self.vcl_seen, true),
                    6..=9 => (self.vcl_seen, false),
                    _ => (false, false),
                }
            };
            if !self.active {
                // The first access unit takes the bytes before the first start code too (FFmpeg's parser after a
                // seek glues the tail of a cut access unit to the next one, measured with 9.1); its timestamps
                // are those of the PES the start code is in.
                self.active = true;
                self.vcl_seen = vcl;
                let meta = self.begin(s, key_at, frame_dur, true);
                self.meta = Some(meta);
                continue;
            }
            if new_au {
                let cut = self.cut_at(s);
                if cut > self.head {
                    let done = self.meta.take().unwrap_or(AuMeta::NONE);
                    let meta = self.begin(s, key_at, frame_dur, false);
                    self.meta = Some(meta);
                    self.vcl_seen = vcl;
                    return Step::Au(cut - self.head, done);
                }
            }
            self.vcl_seen |= vcl;
        }
        if last && self.active {
            let len = self.buf.len() - self.head;
            self.active = false;
            self.vcl_seen = false;
            self.scan = self.buf.len();
            let meta = self.meta.take().unwrap_or(AuMeta::NONE);
            if len > 0 {
                return Step::Au(len, meta);
            }
        }
        if !self.active && self.buf.len() - self.head > LEAD_MAX {
            // Nothing started for a long while: drop what was scanned, keeping a possible partial start code.
            let keep = self.buf.len() - self.scan.min(self.buf.len());
            self.head = self.buf.len() - keep;
            self.scan = self.head;
        }
        Step::Need
    }

    /// Where an access unit starting with the start code at `s` begins: with the zero_byte of a
    /// 4-byte start code, even when that byte ended the previous PES (measured).
    fn cut_at(&self, s: usize) -> usize {
        if s > self.head && self.buf[s - 1] == 0 {
            s - 1
        } else {
            s
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meta(pts: i64, pos: i64) -> AuMeta {
        AuMeta {
            pts,
            dts: pts,
            pos,
            duration: 0,
        }
    }

    fn push(s: &mut AuSplitter, payload: &[u8], m: AuMeta) {
        let mut b = Budget {
            live: 0,
            max: usize::MAX,
        };
        assert!(s.push(payload, m, &mut b));
    }

    fn drain(s: &mut AuSplitter, last: bool) -> Vec<(Vec<u8>, AuMeta)> {
        let mut v = Vec::new();
        let mut dur = 3600;
        while let Step::Au(n, m) = s.step(Codec::H264, &mut dur, last) {
            v.push((s.au(n).to_vec(), m));
            s.consume(n);
        }
        v
    }

    // AUD, IDR slice (first_mb 0), then AUD, P slice.
    const AU1: &[u8] = &[0, 0, 0, 1, 9, 0xF0, 0, 0, 0, 1, 0x65, 0x88, 1, 2];
    const AU2: &[u8] = &[0, 0, 0, 1, 9, 0x30, 0, 0, 0, 1, 0x41, 0x9A, 3, 4];

    #[test]
    fn one_au_per_pes_is_the_payload() {
        let mut s = AuSplitter::default();
        push(&mut s, AU1, meta(10, 100));
        assert!(drain(&mut s, false).is_empty());
        push(&mut s, AU2, meta(20, 200));
        let out = drain(&mut s, false);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].0, AU1);
        assert_eq!(out[0].1.pts, 10);
        assert_eq!(out[0].1.pos, 100);
        let out = drain(&mut s, true);
        assert_eq!(out[0].0, AU2);
        assert_eq!(out[0].1.pts, 20);
    }

    #[test]
    fn two_aus_in_one_pes_second_has_no_timestamps() {
        let mut s = AuSplitter::default();
        push(&mut s, &[AU1, AU2].concat(), meta(10, 100));
        let out = drain(&mut s, true);
        assert_eq!(out.len(), 2);
        assert_eq!((out[0].0.as_slice(), out[0].1.pts), (AU1, 10));
        assert_eq!(out[1].0, AU2);
        assert_eq!((out[1].1.pts, out[1].1.pos), (NOPTS, -1));
        assert_eq!(out[1].1.duration, 3600);
    }

    #[test]
    fn straddling_au_takes_the_pes_it_starts_in() {
        let all = [AU1, AU2].concat();
        // PES 0 ends 6 bytes into AU2 (past its AUD header); PES 1 has AU2's rest.
        let cut = AU1.len() + 6;
        let mut s = AuSplitter::default();
        push(&mut s, &all[..cut], meta(10, 100));
        // AU2's AUD is complete in PES 0, so AU1 is cut without waiting for PES 1.
        let mut out = drain(&mut s, false);
        assert_eq!(out.len(), 1);
        push(&mut s, &all[cut..], meta(20, 200));
        out.extend(drain(&mut s, true));
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].0, AU1);
        // AU2 began in PES 0, whose timestamps AU1 took; PES 1's go to no access unit.
        assert_eq!(out[1].0, AU2);
        assert_eq!((out[1].1.pts, out[1].1.pos), (NOPTS, -1));
    }

    #[test]
    fn start_code_split_over_pes_boundary() {
        let all = [AU1, AU2].concat();
        for (cut, pts) in [
            (AU1.len() + 3, 20),
            (AU1.len() + 4, 20),
            (AU1.len() + 5, NOPTS),
        ] {
            // The AU takes the timestamps of the PES holding its NAL header byte (start + 4 for a
            // 4-byte start code): +3 and +4 put it in PES 1, +5 leaves it in PES 0, whose
            // timestamps AU1 took.
            let mut s = AuSplitter::default();
            push(&mut s, &all[..cut], meta(10, 100));
            let mut out = drain(&mut s, false);
            push(&mut s, &all[cut..], meta(20, 200));
            out.extend(drain(&mut s, true));
            assert_eq!(out.len(), 2);
            assert_eq!(out[0].0, AU1);
            assert_eq!(out[1].0, AU2);
            assert_eq!(out[1].1.pts, pts);
        }
    }

    #[test]
    fn half_aus_over_two_pes() {
        let mut s = AuSplitter::default();
        let mut out = Vec::new();
        for (k, au) in [AU1, AU2, AU1].iter().enumerate() {
            let h = au.len() / 2;
            push(&mut s, &au[..h], meta(k as i64 * 10, k as i64 * 100));
            out.extend(drain(&mut s, false));
            push(&mut s, &au[h..], meta(NOPTS, -1));
            out.extend(drain(&mut s, false));
        }
        out.extend(drain(&mut s, true));
        assert_eq!(out.len(), 3);
        assert_eq!(out[1].0, AU2);
        assert_eq!((out[1].1.pts, out[1].1.pos), (10, 100));
        assert_eq!(out[2].1.pts, 20);
    }

    #[test]
    fn leading_bytes_join_the_first_access_unit_and_input_without_start_codes_stays_bounded() {
        // A cut access unit's tail before the first start code goes out with the first access unit (FFmpeg's
        // parser after a seek), with the timestamps of the PES its start code is in.
        let mut s = AuSplitter::default();
        push(&mut s, &[[1, 2, 3].as_slice(), AU1].concat(), meta(5, 0));
        let out = drain(&mut s, true);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].0, [[1, 2, 3].as_slice(), AU1].concat());
        assert_eq!(out[0].1.pts, 5);
        // Input without any start code is not kept past LEAD_MAX.
        let mut s = AuSplitter::default();
        for _ in 0..(LEAD_MAX / 1000 + 10) {
            push(&mut s, &[0x55; 1000], meta(NOPTS, -1));
            assert!(drain(&mut s, false).is_empty());
            assert!(s.held() <= LEAD_MAX + 1000);
        }
    }

    /// A PPS ending one PES and the delimiter starting the next: the PPS begins the next access unit (a picture
    /// had begun), the delimiter does not split again (none has begun since), as FFmpeg's parser (measured on a
    /// broadcast capture: one 30388-byte packet, not 8 + 30380).
    #[test]
    fn delimiter_after_a_parameter_set_does_not_split() {
        let mut s = AuSplitter::default();
        push(
            &mut s,
            &[AU1, &[0, 0, 0, 1, 0x68, 0xFF, 0x3C, 0xB0]].concat(),
            meta(10, 100),
        );
        push(&mut s, AU2, meta(20, 200));
        let out = drain(&mut s, true);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].0, AU1);
        assert_eq!(
            out[1].0,
            [&[0, 0, 0, 1, 0x68, 0xFF, 0x3C, 0xB0][..], AU2].concat()
        );
        // It began in the first PES, whose timestamps AU1 took: none of its own.
        assert_eq!((out[1].1.pts, out[1].1.pos), (NOPTS, -1));
    }

    /// Slices of a picture that has not begun (first_mb_in_slice != 0, after a seek) and data partitions B/C set
    /// nothing: the delimiter that follows them does not split.
    #[test]
    fn only_first_slices_begin_a_picture() {
        let mut s = AuSplitter::default();
        // A P slice with first_mb_in_slice 1 (ue '010'), then AU2.
        push(
            &mut s,
            &[&[0, 0, 0, 1, 0x41, 0x40, 7, 7][..], AU2].concat(),
            meta(10, 100),
        );
        let out = drain(&mut s, true);
        assert_eq!(out.len(), 1);
    }
}
