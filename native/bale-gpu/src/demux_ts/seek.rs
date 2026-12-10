//! Seeking without an index, as FFmpeg's generic timestamp search does it for MPEG-TS (behaviour measured with
//! ffprobe/libavformat 9.1 and read from its documentation and observable results; no code taken):
//!
//! - A timestamp probe demuxes from a byte offset (rounded up to the packet grid, everything in flight dropped)
//!   and returns the first packet of the seek track that has a dts and a byte position at or after that offset.
//! - The search brackets the target between the first packet of the file and the last one (found by stepping
//!   back from the end in doubling windows from 1 KiB), then interpolates the byte offset, falls back to
//!   bisection when an interpolation did not move the bracket, and to a linear step after that, until the
//!   bracket closes.
//! - It lands on the bracket's upper end (first probed packet with dts at or after the target) for a forward
//!   seek, on its lower end (dts at or before it) for a backward one. Reading then starts at that packet's
//!   transport packet with nothing in flight, and nothing is dropped: the first packets need not be keyframes.

use super::{Error, NOPTS, SeekMode, Source, TsDemuxer};

/// One probe reads at most this much past its start (FFmpeg's has no bound; a track this sparse cannot be
/// placed by its timestamps anyway).
const PROBE_LIMIT: u64 = 64 << 20;
/// The search gives up after this many probes (a well-formed file needs a few dozen).
const MAX_PROBES: u32 = 4096;

impl<S: Source> TsDemuxer<S> {
    /// Seeks on `track` (None: the first video track, else the first track) to `ts` in 90 kHz.
    /// The next `read_packet` returns packets from the landing point on. On an error the demuxer reads on
    /// exactly where it was.
    pub fn seek(&mut self, track: Option<usize>, ts: i64, mode: SeekMode) -> Result<(), Error> {
        // The search needs the size: a seekable source without one cannot seek.
        if !self.rd.seekable() || self.rd.size().is_none() {
            return Err(Error::Seek);
        }
        let tracks = self.tracks();
        let track = match track {
            Some(t) if t < tracks.len() => t,
            Some(_) => return Err(Error::Data("no such track")),
            None => tracks.iter().position(|t| t.codec.is_video()).unwrap_or(0),
        };
        if let Some(p) = self.current.take() {
            self.parser.recycle(p.data);
        }
        // The probes run the parser: set its state aside, so a failed seek can put it back.
        let saved = self.parser.save_transient();
        let (next, eof) = (self.next, self.eof);
        self.rd.chunk = super::reader::SEEK_CHUNK;
        let land = self.search(track, ts, mode == SeekMode::Backward);
        self.rd.chunk = super::reader::READ_BUFFER;
        self.parser.reset();
        self.parser.restore_transient(saved);
        match land {
            Ok(Some(pos)) => {
                self.parser.reset();
                self.next = pos;
                self.eof = false;
                Ok(())
            }
            Ok(None) => {
                self.next = next;
                self.eof = eof;
                Err(Error::Data("no timestamps to seek on"))
            }
            Err(e) => {
                self.next = next;
                self.eof = eof;
                Err(e)
            }
        }
    }

    /// The landing offset, None when the track has no timestamp where the search looks.
    fn search(&mut self, track: usize, target: i64, backward: bool) -> Result<Option<u64>, Error> {
        let size = self.rd.size().ok_or(Error::Seek)? as i64;
        let mut probes = 0u32;
        let mut probe = |d: &mut Self, pos: &mut i64, limit: i64| -> Result<i64, Error> {
            probes += 1;
            if probes > MAX_PROBES {
                return Ok(NOPTS);
            }
            d.probe_dts(track, pos, limit)
        };
        let mut pos_min = self.first_offset as i64;
        let mut ts_min = probe(self, &mut pos_min, i64::MAX)?;
        if ts_min == NOPTS {
            return Ok(None);
        }
        if ts_min >= target {
            return Ok(Some(pos_min as u64));
        }
        // The last packet: step back from the end until a probe finds one, then on to the very last.
        let mut step = 1024i64;
        let mut pos_max = size - 1;
        let mut ts_max;
        loop {
            let limit = pos_max;
            pos_max = (pos_max - step).max(0);
            ts_max = probe(self, &mut pos_max, limit)?;
            step += step;
            if ts_max != NOPTS || 2 * limit <= step {
                break;
            }
        }
        if ts_max == NOPTS {
            return Ok(None);
        }
        loop {
            let mut p = pos_max + 1;
            let t = probe(self, &mut p, i64::MAX)?;
            if t == NOPTS || p <= pos_max {
                break;
            }
            ts_max = t;
            pos_max = p;
            if p >= size {
                break;
            }
        }
        let mut pos_limit = pos_max;
        if ts_max <= target {
            return Ok(Some(pos_max as u64));
        }
        if ts_min >= ts_max {
            return Ok(None);
        }
        let mut no_change = 0;
        while pos_min < pos_limit {
            let mut pos = match no_change {
                0 => {
                    // Interpolate, less the bracket's slack (the distance a probe reads past its start).
                    let slack = pos_max - pos_limit;
                    rescale(target - ts_min, pos_max - pos_min, ts_max - ts_min) + pos_min - slack
                }
                1 => (pos_min + pos_limit) >> 1,
                _ => pos_min,
            };
            if pos <= pos_min {
                pos = pos_min + 1;
            } else if pos > pos_limit {
                pos = pos_limit;
            }
            let start = pos;
            let t = probe(self, &mut pos, i64::MAX)?;
            no_change = if pos == pos_max { no_change + 1 } else { 0 };
            if t == NOPTS {
                return Ok(None);
            }
            if target <= t {
                pos_limit = start - 1;
                pos_max = pos;
                ts_max = t;
            }
            if target >= t {
                pos_min = pos;
                ts_min = t;
            }
        }
        Ok(Some(if backward { pos_min } else { pos_max } as u64))
    }

    /// A timestamp probe: demuxes from `*pos` rounded up to the transport packet grid, with nothing in flight,
    /// and returns the dts of the first packet of `track` with a dts and a position at or after `*pos` (which
    /// it then holds). Reads on while the last packet's position (-1 for packets without one) is below
    /// `limit`. NOPTS when none is found (end of data, the limit, or PROBE_LIMIT bytes read).
    fn probe_dts(&mut self, track: usize, pos: &mut i64, limit: i64) -> Result<i64, Error> {
        let ps = self.packet_size as i64;
        let grid = self.first_offset as i64 % ps;
        let mut at = (*pos + ps - 1 - grid).div_euclid(ps) * ps + grid;
        at = at.max(0);
        self.parser.reset();
        self.next = at as u64;
        self.eof = false;
        let start = self.next;
        while at < limit {
            let p = match self.next_packet() {
                Err(Error::Limit) => continue,
                r => r?,
            };
            let Some(p) = p else {
                return Ok(NOPTS);
            };
            let (stream, dts, ppos) = (p.stream, p.dts, p.pos);
            self.parser.recycle(p.data);
            if dts != NOPTS && ppos >= 0 && stream == track && ppos >= *pos {
                *pos = ppos;
                return Ok(dts);
            }
            at = ppos;
            if self.next - start > PROBE_LIMIT {
                return Ok(NOPTS);
            }
        }
        Ok(NOPTS)
    }
}

/// a * b / c rounded to nearest (halves away from zero), in 128 bits.
fn rescale(a: i64, b: i64, c: i64) -> i64 {
    if c == 0 {
        return 0;
    }
    let (a, b, c) = (a as i128, b as i128, c as i128);
    let n = a * b;
    let r = if (n < 0) == (c < 0) {
        (n + c / 2) / c
    } else {
        (n - c / 2) / c
    };
    r.clamp(i64::MIN as i128, i64::MAX as i128) as i64
}
