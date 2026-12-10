//! MPEG transport stream demuxer: 188-byte TS, 192-byte BDAV/M2TS (and 204-byte) packets, for
//! the shared `bale_demux` layer. Written from ITU-T H.222.0 | ISO/IEC 13818-1, public Blu-ray
//! descriptions and the codec specifications; the output follows what ffprobe 9.0.2 reports
//! (measured in the TS research A/B), never FFmpeg's source.
//!
//! # Output (matches FFmpeg's mpegts demuxer packet for packet, except where noted)
//! - Time base 1/90000 for every track. Track order: the PMT ES loops, program by program in PAT
//!   order. The list is fixed at the end of open: streams of a later PMT version are dropped (the
//!   wrapper drops them today; FFmpeg would append them).
//! - A HDMV TrueHD PID (stream type 0x83) gives two tracks: TrueHD, then its AC-3 core at the next
//!   index (no language, present even with no core in the file), so indexes equal FFmpeg's.
//! - Audio PES are split into frames. The first frame starting in a PES takes its pts and byte
//!   position; later ones get running timestamps and pos -1. AC-3, E-AC-3 and DTS hold a PES's last
//!   frame until the stream's next PES (FFmpeg's interleaving).
//! - H.264/HEVC are cut into access units across PES boundaries (`au`); an access unit takes the
//!   pts/dts/pos of the PES its start code begins in, unless an earlier access unit took them (then
//!   NOPTS and -1). Video is output once the next access unit has begun (FFmpeg's order), with the
//!   smallest dts step as duration. Other video codecs: one packet per PES.
//! - pts/dts are signed 64-bit 90 kHz values: when the first timestamp is within 60 s of the 33-bit
//!   wrap, values before the wrap become negative (so a start time can be negative); otherwise
//!   values after a wrap get + 2^33. Discontinuities are not corrected (parity).
//! - A continuity-counter gap flags one packet corrupt; a repeated counter drops the duplicate.
//! - Duration: from the last ~256 KiB (one tail read) on seekable sources with a known size;
//!   `NOPTS` on forward-only sources, which are never read backwards. Streams of a later PMT
//!   version seen only in the tail still count toward the format duration (as in ffprobe), though
//!   the streams themselves are dropped.
//! - Extradata: H.264/HEVC parameter sets from the first access unit that has them (open reads on
//!   until each such track has them, within the probe limit); parameter-set changes stay in-band
//!   (Annex B). MPEG-1/2 sequence header, LATM AudioSpecificConfig, DVB subtitle descriptor.
//!
//! # Seeking
//! No index: bisection over byte offsets on PES timestamps, then (keyframe mode) the last keyframe
//! of the seek track whose **pts** is at or before the target, searched backwards in doubling
//! windows up to 64 MiB. Audio and video before that keyframe are dropped; subtitles are not
//! (the Matroska rule). [`SeekMode::Any`] lands on the first PES with dts >= target, as FFmpeg
//! roughly does (FFmpeg is not keyframe-exact here: measured 7/74). After a keyframe seek,
//! reading ends the wait at the seek track's first keyframe, or at the packet the seek landed on
//! (a random_access_indicator or keyframe the seek found), and in any case after 10 s of stream
//! time or 64 MiB of dropped data. A seekable source with no known size cannot bisect: seeking
//! fails with [`Error::Seek`].
//!
//! # Memory
//! [`Options::max_packet_bytes`] bounds one PES or access unit; [`Options::max_buffered_bytes`]
//! bounds the capacity of all buffers in assembly together (PES, access-unit splitters, audio
//! carry) across all PIDs. A PES that would pass either is dropped with [`Error::Limit`]. A buffer
//! that grew past 1 MiB is shrunk back once its large PES is done. The PAT keeps at most 64
//! programs.
//!
//! # What the adapter to the shared `Demuxer` trait needs
//! - IO: implement [`Source`] over the shared IO (`read_at`, `size`, `seekable`); map an aborted
//!   read to an `io::Error` and [`Error::Io`] back to `E_IO`/`E_ABORTED`.
//! - Errors: [`Error::Data`] -> `E_DATA` (at open: not a TS / no streams), [`Error::Limit`] ->
//!   `E_LIMIT` (the PES or access unit was dropped; the next read continues), [`Error::Seek`] ->
//!   `E_SEEK`.
//! - Format: `BALE_DEMUX_FORMAT_MPEGTS`, name "mpegts", start/duration via [`TsDemuxer::format`]
//!   rescaled from 90 kHz to microseconds (NOPTS stays NOPTS). Flags: no index, timestamps may
//!   jump, seek by bisection ([`Format`]); live when the source is forward-only.
//! - Tracks: [`Track`] fields map one to one (`pid` = AVStream.id, codec via [`Codec`],
//!   `language` 3 bytes, disposition bits are AV_DISPOSITION_*). Width/height of H.264/HEVC come
//!   from `bale_codecpar` on the extradata and first keyframe, not from here.
//! - Packets: [`TsDemuxer::read_packet`] lends the payload until the next call; the adapter copies
//!   it once into caller memory (plus padding). Discard is the adapter's: drop by track index.
//! - Limits: [`Options::max_packet_bytes`] from `max_packet_bytes`; [`Options::max_buffered_bytes`]
//!   from the shared memory limit, if any. The probe limits are fixed.
//! - Seek: `track` -1 = first video track else the first ([`TsDemuxer::seek`] takes `None`); the
//!   timestamp is in 90 kHz. `BALE_DEMUX_SEEK_ANY` -> [`SeekMode::Any`]. min/max_ts are not used.
//! - Stats: [`Stats`] has the shared counters (read calls/bytes, non-contiguous reads, resyncs,
//!   packets dropped after a seek).

// The shared layer (`demux::ts`) uses part of the API; the rest serves the tests and the research example.
#![allow(dead_code)]

mod au;
mod es;
mod parser;
mod reader;
mod seek;
#[cfg(test)]
pub(crate) mod tests;

pub use es::{Codec, Kind};

use parser::{OutPacket, ParseError, Parser};
use reader::Reader;
use std::collections::VecDeque;
use std::{fmt, io};

/// No timestamp (`AV_NOPTS_VALUE`).
pub const NOPTS: i64 = i64::MIN;
/// Every track's time base.
pub const TIME_BASE: (u32, u32) = (1, 90000);

pub const DISPOSITION_HEARING_IMPAIRED: u32 = 0x80;
pub const DISPOSITION_VISUAL_IMPAIRED: u32 = 0x100;
pub const DISPOSITION_CLEAN_EFFECTS: u32 = 0x200;

/// FFmpeg reads about this much media time at open (measured: 299 KB = 5.4 s of a 55.8 KB/s file).
const PROBE_SPAN: i64 = 5 * 90000;
const PROBE_BYTES: u64 = 5_000_000;
/// End-of-file window for the duration estimate.
const TAIL_BYTES: u64 = 256 * 1024;

/// True when `head` starts with transport packets (188, 192 with M2TS's 4-byte prefix, or 204 bytes):
/// five sync bytes in a row at one of those strides.
pub fn probe(head: &[u8]) -> bool {
    parser::sniff(head).is_some()
}

/// Byte source, the shape of the shared ABI's IO callback.
pub trait Source {
    /// Reads up to `buf.len()` bytes at `offset`: fewer only at the end of the data, 0 at or past
    /// the end.
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> io::Result<usize>;
    /// Total size, `None` when unknown.
    fn size(&self) -> Option<u64>;
    /// False for a forward-only source: offsets never go below the end of the last read.
    fn seekable(&self) -> bool;
}

#[derive(Debug)]
pub enum Error {
    /// The source failed.
    Io(io::Error),
    /// Not a transport stream, or nothing usable in it.
    Data(&'static str),
    /// A PES or access unit above [`Options::max_packet_bytes`]; it was dropped.
    Limit,
    /// Seeking is not possible: a forward-only source (it would need a backward read), or a
    /// seekable source with no known size (nothing to bisect).
    Seek,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(e) => write!(f, "read failed: {e}"),
            Error::Data(what) => write!(f, "invalid data: {what}"),
            Error::Limit => f.write_str("packet above the size limit"),
            Error::Seek => f.write_str("backward read on a forward-only source"),
        }
    }
}

impl std::error::Error for Error {}

#[derive(Clone, Copy, Debug)]
pub struct Options {
    /// Largest PES or access unit kept (an unbounded video PES that never ends is dropped).
    pub max_packet_bytes: usize,
    /// Capacity of all assembly buffers together, across all PIDs (keep it at least twice
    /// `max_packet_bytes`: a PES is copied into its access-unit splitter).
    pub max_buffered_bytes: usize,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            max_packet_bytes: 32 << 20,
            max_buffered_bytes: 64 << 20,
        }
    }
}

/// After a keyframe seek: audio/video is dropped until this ends ([`TsDemuxer::read_packet`]).
#[derive(Clone, Copy, Debug)]
struct WaitKey {
    track: usize,
    /// File offset of the PES the seek landed on (its packet ends the wait too).
    land: i64,
    /// First dts/pts seen while waiting, and bytes dropped.
    t0: i64,
    bytes: u64,
}

/// The wait after a keyframe seek ends after this much stream time or dropped data at most.
const WAIT_SPAN: i64 = 10 * 90000;
const WAIT_BYTES: u64 = 64 << 20;

/// One AVStream.
#[derive(Clone, Debug)]
pub struct Track {
    pub index: usize,
    /// The PID (FFmpeg's AVStream.id).
    pub pid: u16,
    pub stream_type: u8,
    pub codec: Codec,
    /// The AC-3 core track that follows a HDMV TrueHD track (same PID).
    pub truehd_core: bool,
    /// ISO 639-2 code from descriptor 0x0A or 0x59.
    pub language: Option<String>,
    /// AV_DISPOSITION_* bits (hearing/visual impaired, clean effects).
    pub disposition: u32,
    pub extradata: Option<Vec<u8>>,
    /// MPEG-1/2 (sequence header) and PGS (composition segment); 0 for H.264/HEVC.
    pub width: u32,
    pub height: u32,
    /// MPEG-1/2 sequence header frame rate (num, den); (0, 1) = unknown.
    pub frame_rate: (u32, u32),
    pub sample_rate: u32,
    pub channels: u32,
    /// 90 kHz: pts of the track's first packet at open, else the format start; NOPTS = unknown.
    pub start_time: i64,
    /// 90 kHz, from the tail read; NOPTS = unknown.
    pub duration: i64,
    /// 90 kHz: pts of the track's first packet at open; NOPTS = none seen (start_time then holds the
    /// format start).
    pub first_pts: i64,
    /// 90 kHz: the largest pts + duration in the tail read; NOPTS = unknown.
    pub end_ts: i64,
}

impl Track {
    fn new(index: usize, pid: u16, stream_type: u8, codec: Codec) -> Self {
        Self {
            index,
            pid,
            stream_type,
            codec,
            truehd_core: false,
            language: None,
            disposition: 0,
            extradata: None,
            width: 0,
            height: 0,
            frame_rate: (0, 1),
            sample_rate: 0,
            channels: 0,
            start_time: NOPTS,
            duration: NOPTS,
            first_pts: NOPTS,
            end_ts: NOPTS,
        }
    }

    pub fn kind(&self) -> Kind {
        self.codec.kind()
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Format {
    /// 188, 192 (M2TS) or 204.
    pub packet_size: u32,
    /// 90 kHz; earliest track start, NOPTS if nothing had a timestamp.
    pub start_time: i64,
    /// 90 kHz; NOPTS when unknown (forward-only source, or no timestamps in the tail).
    pub duration: i64,
    /// Always false: TS has no index (seeks bisect, `BALE_DEMUX_FMT_INDEX` stays clear).
    pub index: bool,
    /// Always true: timestamps may jump or wrap; durations and seeks are approximate.
    pub discontinuities: bool,
    /// The source is forward-only (`BALE_DEMUX_FMT_LIVE`): no duration, no seek.
    pub forward_only: bool,
}

/// One demuxed packet; `data` is lent until the next call on the demuxer.
#[derive(Clone, Copy, Debug)]
pub struct Packet<'a> {
    pub track: usize,
    pub pts: i64,
    pub dts: i64,
    /// 0 = unknown.
    pub duration: i64,
    /// Offset of the TS packet (or 192-byte unit) where the PES started; -1 = none.
    pub pos: i64,
    pub key: bool,
    pub corrupt: bool,
    pub data: &'a [u8],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeekMode {
    /// Land on the seek track's last keyframe with pts at or before the target.
    Keyframe,
    /// Land on the first PES of the seek track with dts at or after the target.
    Any,
}

/// Counters for the caller's log lines.
#[derive(Clone, Copy, Debug, Default)]
pub struct Stats {
    pub read_calls: u64,
    pub read_bytes: u64,
    /// Reads that did not start where the previous one ended.
    pub seeks: u64,
    /// Lost-sync recoveries.
    pub resyncs: u64,
    /// Packets dropped after a keyframe seek.
    pub dropped: u64,
    /// Bytes read at open before the first packet (probe), without the tail.
    pub probe_bytes: u64,
}

pub struct TsDemuxer<S: Source> {
    rd: Reader<S>,
    parser: Parser,
    packet_size: u64,
    prefix: u64,
    first_offset: u64,
    /// Offset of the next transport packet.
    next: u64,
    eof: bool,
    start_time: i64,
    duration: i64,
    /// After a keyframe seek: drop audio/video until the seek track's keyframe.
    wait_key: Option<WaitKey>,
    /// The packet lent out by the last `read_packet`.
    current: Option<OutPacket>,
    resyncs: u64,
    dropped: u64,
    probe_bytes: u64,
    /// Seek probes' payload scratch (reused).
    seek_head: Vec<u8>,
}

impl<S: Source> TsDemuxer<S> {
    /// Sniffs the packet size, reads PAT/PMT and about 5 s of packets (kept for `read_packet`)
    /// and, on a seekable source, the tail for the duration.
    pub fn open(src: S, options: Options) -> Result<Self, Error> {
        let mut rd = Reader::new(src);
        let head = rd.peek(reader::READ_BUFFER)?;
        let (packet_size, prefix, first) =
            parser::sniff(head).ok_or(Error::Data("not a transport stream"))?;
        let mut d = TsDemuxer {
            rd,
            parser: Parser::new(options.max_packet_bytes, options.max_buffered_bytes),
            packet_size,
            prefix,
            first_offset: first,
            next: first,
            eof: false,
            start_time: NOPTS,
            duration: NOPTS,
            wait_key: None,
            current: None,
            resyncs: 0,
            dropped: 0,
            probe_bytes: 0,
            seek_head: Vec::new(),
        };
        d.probe()?;
        if d.parser.tracks.is_empty() {
            return Err(Error::Data("no streams"));
        }
        Ok(d)
    }

    pub fn tracks(&self) -> &[Track] {
        &self.parser.tracks
    }

    pub fn format(&self) -> Format {
        Format {
            packet_size: self.packet_size as u32,
            start_time: self.start_time,
            duration: self.duration,
            index: false,
            discontinuities: true,
            forward_only: !self.rd.seekable(),
        }
    }

    pub fn stats(&self) -> Stats {
        Stats {
            resyncs: self.resyncs,
            dropped: self.dropped,
            probe_bytes: self.probe_bytes,
            ..self.rd.stats
        }
    }

    /// The source (for the caller's own counters).
    pub fn source(&self) -> &S {
        &self.rd.src
    }

    pub fn source_mut(&mut self) -> &mut S {
        &mut self.rd.src
    }

    /// Reads about 5 s of media (like FFmpeg's open), keeping the packets queued: stream list
    /// (PMT updates included), first timestamps, codec parameters.
    fn probe(&mut self) -> Result<(), Error> {
        let mut queued = VecDeque::new();
        let mut lo = i64::MAX;
        let mut hi = i64::MIN;
        let mut seen: Vec<u32> = Vec::new();
        loop {
            if self.next - self.first_offset > PROBE_BYTES
                || (lo != i64::MAX && hi - lo >= PROBE_SPAN)
            {
                break;
            }
            // Done once a PMT was read, every audio/video track has two packets (video: the frame
            // duration needs two dts; H.264/HEVC: two that have one, as a PES may carry several
            // access units) and every H.264/HEVC track has its parameter sets; subtitle and data
            // tracks are not waited for.
            let tracks = &self.parser.tracks;
            seen.resize(tracks.len(), 0);
            if !tracks.is_empty()
                && tracks
                    .iter()
                    .all(|t| !t.codec.is_av() || seen[t.index] >= 2)
                && tracks.iter().all(|t| {
                    !t.codec.au_split()
                        || (t.extradata.is_some() && self.parser.st[t.index].frame_dur != 0)
                })
            {
                break;
            }
            // An oversized PES is dropped; open goes on (reading reports it as Limit later).
            let next = match self.next_packet() {
                Err(Error::Limit) => continue,
                r => r?,
            };
            match next {
                Some(p) => {
                    let t = if p.dts != NOPTS { p.dts } else { p.pts };
                    if t != NOPTS {
                        lo = lo.min(t);
                        hi = hi.max(t);
                    }
                    seen.resize(self.parser.tracks.len(), 0);
                    seen[p.stream] += 1;
                    queued.push_back(p);
                }
                None => break,
            }
        }
        self.probe_bytes = self.next - self.first_offset;
        self.parser.frozen = true;
        // Access units output before their track's first dts step (several in the first PES) get
        // the frame duration known now (`Parser::drain_au` does the same for queued ones).
        for p in queued.iter_mut() {
            let dur = self.parser.st[p.stream].frame_dur;
            if p.duration == 0 && self.parser.tracks[p.stream].codec.au_split() {
                p.duration = dur;
            }
        }
        for p in &queued {
            let t = &mut self.parser.tracks[p.stream];
            if t.start_time == NOPTS {
                t.start_time = p.pts;
                t.first_pts = p.pts;
            }
        }
        let start = self
            .parser
            .tracks
            .iter()
            .map(|t| t.start_time)
            .filter(|&s| s != NOPTS)
            .min()
            .unwrap_or(NOPTS);
        self.start_time = start;
        for t in &mut self.parser.tracks {
            if t.start_time == NOPTS {
                t.start_time = start;
            }
        }
        // The probe packets go back in front of whatever the parser still holds.
        let rest: Vec<OutPacket> = self.parser.out.drain(..).collect();
        queued.extend(rest);
        self.parser.out = queued;
        self.estimate_duration()
    }

    /// Duration from the timestamps in the last TAIL_BYTES (seekable sources with a size only).
    fn estimate_duration(&mut self) -> Result<(), Error> {
        let Some(size) = self.rd.size() else {
            return Ok(());
        };
        if !self.rd.seekable() || self.start_time == NOPTS {
            return Ok(());
        }
        let ps = self.packet_size;
        let from = if size > TAIL_BYTES + self.first_offset {
            self.first_offset + (size - TAIL_BYTES - self.first_offset) / ps * ps
        } else {
            self.first_offset
        };
        // Parse the tail with the transient state set aside, then restore it. Streams of a later
        // PMT version count for the format duration (as in FFmpeg) and are dropped afterwards.
        let saved = self.parser.save_transient();
        let versions = self.parser.program_versions();
        self.parser.frozen = false;
        let (next, eof) = (self.next, self.eof);
        self.next = from;
        self.eof = false;
        self.parser.estimating = true;
        let n = self.parser.tracks.len();
        let mut end = vec![NOPTS; n];
        let mut late_end = NOPTS;
        let result = loop {
            match self.next_packet() {
                Ok(Some(p)) => {
                    if p.pts != NOPTS {
                        let e = p.pts + p.duration;
                        match end.get_mut(p.stream) {
                            Some(x) => *x = (*x).max(e),
                            None => late_end = late_end.max(e),
                        }
                    }
                    self.parser.recycle(p.data);
                }
                Ok(None) => break Ok(()),
                // A dropped oversized PES in the tail does not matter for the estimate.
                Err(Error::Limit) => {}
                Err(e) => break Err(e),
            }
        };
        self.parser.estimating = false;
        self.parser.frozen = true;
        self.parser.forget_late(n, &versions);
        self.parser.restore_transient(saved);
        self.next = next;
        self.eof = eof;
        result?;
        for (i, &e) in end.iter().enumerate() {
            self.parser.st[i].end_ts = e;
            let t = &mut self.parser.tracks[i];
            t.end_ts = e;
            if e != NOPTS && t.start_time != NOPTS {
                t.duration = e - t.start_time;
            }
        }
        if let Some(e) = end
            .iter()
            .copied()
            .chain([late_end])
            .filter(|&e| e != NOPTS)
            .max()
        {
            self.duration = e - self.start_time;
        }
        Ok(())
    }

    /// Ends the wait after a keyframe seek if it waits on `track` (the caller discarded that track:
    /// its keyframe would never be delivered).
    pub fn end_wait_on(&mut self, track: usize) {
        if self.wait_key.is_some_and(|w| w.track == track) {
            self.wait_key = None;
        }
    }

    /// The next packet in file order, or `None` at the end. The data is lent until the next call.
    pub fn read_packet(&mut self) -> Result<Option<Packet<'_>>, Error> {
        if let Some(p) = self.current.take() {
            self.parser.recycle(p.data);
        }
        loop {
            let Some(p) = self.next_packet()? else {
                return Ok(None);
            };
            if let Some(w) = &mut self.wait_key {
                let t = if p.dts != NOPTS { p.dts } else { p.pts };
                if t != NOPTS && w.t0 == NOPTS {
                    w.t0 = t;
                }
                let landed = p.stream == w.track && (p.key || (p.pos >= 0 && p.pos == w.land));
                let late = w.bytes >= WAIT_BYTES || (t != NOPTS && t - w.t0 >= WAIT_SPAN);
                if landed || late {
                    self.wait_key = None;
                } else if self.parser.tracks[p.stream].codec.is_av() {
                    w.bytes += p.data.len() as u64;
                    self.dropped += 1;
                    self.parser.recycle(p.data);
                    continue;
                }
            }
            let p = self.current.insert(p);
            return Ok(Some(Packet {
                track: p.stream,
                pts: p.pts,
                dts: p.dts,
                duration: p.duration,
                pos: p.pos,
                key: p.key,
                corrupt: p.corrupt,
                data: &p.data,
            }));
        }
    }

    fn next_packet(&mut self) -> Result<Option<OutPacket>, Error> {
        let ps = self.packet_size as usize;
        let pre = self.prefix as usize;
        loop {
            if let Some(p) = self.parser.out.pop_front() {
                return Ok(Some(p));
            }
            if let Some(ParseError::Limit) = self.parser.error.take() {
                return Err(Error::Limit);
            }
            if self.eof {
                return Ok(None);
            }
            let off = self.next;
            self.rd.seek(off)?;
            let buf = self.rd.peek(ps)?;
            if buf.len() < ps {
                self.eof = true;
                self.parser.flush();
                continue;
            }
            if buf[pre] != 0x47 {
                // Lost sync: the next offset where three packets in a row start with 0x47.
                self.resyncs += 1;
                self.next = self.resync(off + 1)?;
                continue;
            }
            let mut pkt = [0u8; 188];
            pkt.copy_from_slice(&buf[pre..pre + 188]);
            self.next = off + self.packet_size;
            self.parser.push(&pkt, off);
        }
    }

    fn resync(&mut self, from: u64) -> Result<u64, Error> {
        let pre = self.prefix as usize;
        let ps = self.packet_size as usize;
        let mut at = from;
        loop {
            self.rd.seek(at)?;
            let b = self.rd.peek(reader::READ_BUFFER)?;
            if b.len() < ps {
                return Ok(at + b.len() as u64);
            }
            for i in 0..b.len().saturating_sub(pre) {
                if b[i + pre] == 0x47
                    && (1..3).all(|k| b.get(i + pre + k * ps).is_none_or(|&x| x == 0x47))
                {
                    return Ok(at + i as u64);
                }
            }
            // Every start in the buffer was tried (research fuzz run 1: advancing by len - ps did
            // not move when len == ps, a hang).
            at += (b.len() - pre).max(1) as u64;
        }
    }
}
