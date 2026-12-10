//! Seeking without an index: bisection over byte offsets on PES timestamps, then a keyframe search.

use super::es::{self, Codec};
use super::parser::pes_header;
use super::reader::{READ_BUFFER, SEEK_CHUNK};
use super::{Error, NOPTS, SeekMode, Source, TsDemuxer};

/// Bisection stops when the bracket is this small, then scans linearly.
const WINDOW: u64 = 64 * 1024;
/// A high-rate video PES can be several hundred KB: a probe scans this far for the next PES start.
const PROBE_LIMIT: u64 = 8 << 20;
/// The backward keyframe search doubles its window up to this (~13 s of 40 Mbit/s Blu-ray).
const BACK_LIMIT: u64 = 64 << 20;
/// Payload bytes looked at for the keyframe test (an encoder SEI can push the IDR slice past the
/// first transport packet).
const KEY_PEEK: usize = 4096;

/// A PES start found by a probe.
#[derive(Clone, Copy, Debug)]
struct PesAt {
    off: u64,
    /// dts, else pts (the bisection key; monotonic in decode order).
    t: i64,
    /// pts, else dts (the keyframe test against the target).
    pts: i64,
    key: bool,
}

impl<S: Source> TsDemuxer<S> {
    /// Seeks on `track` (None: the first video track, else the first track) to `ts` in 90 kHz.
    /// The next `read_packet` returns packets from the landing point on.
    pub fn seek(&mut self, track: Option<usize>, ts: i64, mode: SeekMode) -> Result<(), Error> {
        // Bisection needs the size: a seekable source without one cannot seek.
        if !self.rd.seekable() || self.rd.size().is_none() {
            return Err(Error::Seek);
        }
        let tracks = self.tracks();
        let track = match track {
            Some(t) if t < tracks.len() => t,
            Some(_) => return Err(Error::Data("no such track")),
            None => tracks.iter().position(|t| t.codec.is_video()).unwrap_or(0),
        };
        let codec = self.parser.tracks[track].codec;
        self.rd.chunk = SEEK_CHUNK;
        let land = self.find_landing(track, ts, mode);
        self.rd.chunk = READ_BUFFER;
        let land = land?;
        if let Some(p) = self.current.take() {
            self.parser.recycle(p.data);
        }
        self.parser.reset();
        self.next = land;
        self.eof = false;
        self.wait_key =
            (mode == SeekMode::Keyframe && codec.is_video()).then_some(super::WaitKey {
                track,
                land: land as i64,
                t0: NOPTS,
                bytes: 0,
            });
        Ok(())
    }

    fn find_landing(&mut self, track: usize, ts: i64, mode: SeekMode) -> Result<u64, Error> {
        let pid = self.parser.pid_of(track);
        let codec = self.parser.tracks[track].codec;
        let size = self.rd.size().ok_or(Error::Seek)?;
        let ps = self.packet_size;
        // Bisection: the first PES start of the track at or after lo has t < target, the one at or
        // after hi has t >= target (or there is none).
        let (mut lo, mut hi) = (self.first_offset, size.max(self.first_offset));
        while hi - lo > WINDOW {
            let mid = lo + (hi - lo) / 2 / ps * ps;
            match self.next_pes(mid, pid, PROBE_LIMIT, codec)? {
                Some(p) if p.t < ts => lo = mid,
                _ => hi = mid,
            }
        }
        // Linear scan from lo for the first PES with t >= target, noting keyframes on the way.
        let mut at = lo;
        let mut last_key = None;
        let mut land = None;
        while let Some(p) = self.next_pes(at, pid, size.saturating_sub(at) + ps, codec)? {
            if p.t >= ts {
                land = Some(p);
                break;
            }
            // A keyframe counts by its pts: with B-frames its dts can be at or before the target
            // while it is shown after it (research §9).
            if p.key && p.pts <= ts {
                last_key = Some(p.off);
            }
            at = p.off + ps;
        }
        if mode == SeekMode::Any {
            return Ok(land.map_or(lo, |p| p.off));
        }
        if let Some(p) = land
            && p.key
            && p.pts <= ts
        {
            return Ok(p.off);
        }
        if let Some(k) = last_key {
            return Ok(k);
        }
        // The keyframe is before lo: step back in doubling windows and take the last keyframe PES
        // before lo whose pts is at or before the target.
        let mut span = WINDOW;
        while span <= BACK_LIMIT {
            let back = lo.saturating_sub(span).max(self.first_offset);
            let mut a = back;
            let mut found = None;
            while let Some(p) = self.next_pes(a, pid, lo.saturating_sub(a) + ps, codec)? {
                if p.off >= lo {
                    break;
                }
                if p.key && p.pts <= ts {
                    found = Some(p.off);
                }
                a = p.off + ps;
            }
            if let Some(f) = found {
                return Ok(f);
            }
            if back == self.first_offset {
                break;
            }
            span *= 2;
        }
        // No keyframe at or before the target: the first one after it, else lo.
        Ok(land.map_or(lo, |p| p.off))
    }

    /// The first PES start of `pid` at or after `off` that carries a timestamp, scanning at most
    /// `limit` bytes. The keyframe test looks at the adaptation field's random_access_indicator and
    /// at the first KEY_PEEK bytes of the PES payload.
    fn next_pes(
        &mut self,
        off: u64,
        pid: u16,
        limit: u64,
        codec: Codec,
    ) -> Result<Option<PesAt>, Error> {
        let ps = self.packet_size;
        let pre = self.prefix as usize;
        let mut at = self.first_offset + (off.saturating_sub(self.first_offset)) / ps * ps;
        let stop = at.saturating_add(limit);
        let mut found: Option<(PesAt, bool)> = None;
        let mut head = std::mem::take(&mut self.seek_head);
        head.clear();
        while at < stop || found.is_some() {
            self.rd.seek(at)?;
            let b = self.rd.peek(ps as usize)?;
            if b.len() < ps as usize {
                break;
            }
            let mut p = [0u8; 188];
            p.copy_from_slice(&b[pre..pre + 188]);
            if p[0] != 0x47 {
                at = self.resync(at + 1)?;
                continue;
            }
            let ppid = (((p[1] & 0x1F) as u16) << 8) | p[2] as u16;
            if ppid == pid {
                let pusi = p[1] & 0x40 != 0;
                let afc = (p[3] >> 4) & 3;
                let mut o = 4usize;
                let rai = afc & 2 != 0 && p[4] > 0 && p[5] & 0x40 != 0;
                if afc & 2 != 0 {
                    o += 1 + p[4] as usize;
                }
                let pl = if afc & 1 != 0 && o < 188 {
                    &p[o..]
                } else {
                    &[][..]
                };
                if found.is_some() {
                    if pusi {
                        break;
                    }
                    head.extend_from_slice(pl);
                    if head.len() >= KEY_PEEK {
                        break;
                    }
                } else if pusi && let Some(h) = pes_header(pl) {
                    let t = if h.dts != NOPTS { h.dts } else { h.pts };
                    if t != NOPTS {
                        let t = self.parser.unwrap_ts(t);
                        let pts = if h.pts != NOPTS {
                            self.parser.unwrap_ts(h.pts)
                        } else {
                            t
                        };
                        head.extend_from_slice(&pl[h.payload.min(pl.len())..]);
                        found = Some((
                            PesAt {
                                off: at,
                                t,
                                pts,
                                key: false,
                            },
                            rai,
                        ));
                        if !codec.is_video() || rai {
                            break;
                        }
                    }
                }
            }
            at += ps;
            if found.as_ref().is_some_and(|f| at > f.0.off + 512 * 1024) {
                break;
            }
        }
        let r = found.map(|(mut f, rai)| {
            f.key = rai || !codec.is_video() || es::video_key(codec, &head);
            f
        });
        self.seek_head = head;
        Ok(r)
    }
}
