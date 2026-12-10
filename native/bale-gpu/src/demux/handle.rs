//! One open demuxer as the C ABI sees it: the container's [`Demuxer`], its IO context, and a queue of packets
//! read ahead (for FFmpeg's start times and for `bale_demux_video_params`'s first keyframe). Queued packets are
//! handed out by `read_packet` in file order, so nothing is read twice and nothing is copied.

use super::demuxer::{
    CONTAINERS, ChapterInfo, Ctx, Demuxer, FormatInfo, Kind, NOPTS, Packet, SeekRequest, TrackInfo,
};
use super::io::{Error, Limits, PacketAlloc, Reader, Result, Source};
use std::collections::VecDeque;

/// Packets per audio/video track the start-time probe waits for (enough for B-frame reordering).
const PROBE_PACKETS_PER_TRACK: u32 = 8;
/// Probe bound: packets in total.
const PROBE_MAX_PACKETS: usize = 2000;
/// Read-ahead bound for the first keyframe of a video track (bale_codecpar's suggestion is 300 packets).
const KEYFRAME_MAX_PACKETS: usize = 2000;

pub struct Handle {
    pub demux: Box<dyn Demuxer>,
    pub ctx: Ctx,
    pending: VecDeque<Packet>,
    pending_bytes: usize,
    discard: Vec<bool>,
    starts: Option<(Vec<i64>, i64)>,
}

impl Handle {
    /// Probes the first bytes against the registered containers in `formats` and opens the first match.
    pub fn open(
        src: Box<dyn Source>,
        alloc: Box<dyn PacketAlloc>,
        limits: Limits,
        formats: u32,
    ) -> Result<Self> {
        let mut reader = Reader::new(src, limits.read_chunk);
        let total = reader.size();
        let head = reader.peek(4096)?.to_vec();
        let mut ctx = Ctx {
            reader,
            alloc,
            limits,
        };
        let entry = CONTAINERS
            .iter()
            .find(|c| formats & c.format != 0 && (c.probe)(&head, total))
            .ok_or(Error::Unsupported)?;
        let demux =
            (entry.open)(&mut ctx).map_err(|e| if e == Error::Eof { Error::Data } else { e })?;
        let n = demux.tracks().len();
        Ok(Self {
            demux,
            ctx,
            pending: VecDeque::new(),
            pending_bytes: 0,
            discard: vec![false; n],
            starts: None,
        })
    }

    pub fn tracks(&self) -> &[TrackInfo] {
        self.demux.tracks()
    }
    pub fn format(&self) -> &FormatInfo {
        self.demux.format()
    }
    pub fn chapters(&self) -> &[ChapterInfo] {
        self.demux.chapters()
    }

    fn push_pending(&mut self, p: Packet) {
        self.pending_bytes += p.size();
        self.pending.push_back(p);
    }

    /// Reads one packet into the queue. False at the end, on an error, or when the queue is at its bound.
    fn read_ahead(&mut self) -> bool {
        if self.pending_bytes >= self.ctx.limits.max_packet_bytes {
            return false;
        }
        match self.demux.read_packet(&mut self.ctx) {
            Ok(Some(p)) => {
                self.push_pending(p);
                true
            }
            // Errors are not lost: Data/Limit already moved past the bad element; Io makes the next
            // read_packet fail the same way (the demuxer resyncs from its last good block).
            _ => false,
        }
    }

    pub fn read_packet(&mut self) -> Result<Option<Packet>> {
        while let Some(p) = self.pending.pop_front() {
            self.pending_bytes -= p.size();
            if self.discard.get(p.track as usize).copied().unwrap_or(false) {
                self.ctx.stats().dropped += 1;
                p.release(self.ctx.alloc.as_mut());
                continue;
            }
            return Ok(Some(p));
        }
        self.demux.read_packet(&mut self.ctx)
    }

    fn drop_pending(&mut self) {
        while let Some(p) = self.pending.pop_front() {
            p.release(self.ctx.alloc.as_mut());
        }
        self.pending_bytes = 0;
    }

    pub fn set_discard(&mut self, track: usize, discard: bool) {
        if let Some(d) = self.discard.get_mut(track) {
            *d = discard;
        }
        self.demux.set_discard(track, discard);
    }

    pub fn seek(&mut self, req: &SeekRequest) -> Result<()> {
        if !self.ctx.reader.seekable() {
            return Err(Error::Seek);
        }
        // On failure the demuxer keeps its position, so the queued packets are still the next ones.
        match self.demux.seek(&mut self.ctx, req) {
            Ok(()) => {
                self.drop_pending();
                Ok(())
            }
            Err(Error::Eof) => Err(Error::Data),
            Err(e) => Err(e),
        }
    }

    pub fn reset(&mut self) {
        self.drop_pending();
        self.demux.reset(&mut self.ctx);
    }

    pub fn close(&mut self) {
        self.drop_pending();
        self.demux.close(&mut self.ctx);
    }

    /// Start times per track (track time base) and the format start (microseconds), FFmpeg's rule: the
    /// earliest pts among a track's first packets plus its skipped samples (rescaled, rounded); the format start
    /// is the earliest audio/video start; every other stream gets the format start. Reads ahead at most
    /// PROBE_MAX_PACKETS packets (they stay queued).
    pub fn starts(&mut self) -> &(Vec<i64>, i64) {
        if self.starts.is_none() {
            let s = self.compute_starts();
            self.starts = Some(s);
        }
        self.starts.as_ref().expect("set above")
    }

    fn compute_starts(&mut self) -> (Vec<i64>, i64) {
        let tracks: Vec<(bool, i64)> = self
            .tracks()
            .iter()
            .map(|t| (t.is_av(), t.start_time))
            .collect();
        let n = tracks.len();
        let probe = |t: usize| tracks[t].0 && tracks[t].1 == NOPTS;
        let done = |pending: &VecDeque<Packet>| {
            let mut seen = vec![0u32; n];
            for p in pending {
                if let Some(s) = seen.get_mut(p.track as usize) {
                    *s += 1;
                }
            }
            (0..n).all(|t| !probe(t) || seen[t] >= PROBE_PACKETS_PER_TRACK)
        };
        while !done(&self.pending) && self.pending.len() < PROBE_MAX_PACKETS && self.read_ahead() {}
        let mut first: Vec<Option<(i64, u32)>> = vec![None; n];
        for p in &self.pending {
            let t = p.track as usize;
            if t >= n || p.pts == NOPTS {
                continue;
            }
            match &mut first[t] {
                None => first[t] = Some((p.pts, p.skip_samples)),
                Some((m, _)) if p.pts < *m => *m = p.pts,
                _ => {}
            }
        }
        let infos = self.tracks();
        let mut starts = vec![NOPTS; n];
        for t in 0..n {
            let info = &infos[t];
            if info.start_time != NOPTS {
                starts[t] = info.start_time;
            } else if let (true, Some((pts, skip))) = (info.is_av(), first[t]) {
                let (num, den) = (info.time_base.0 as i128, info.time_base.1 as i128);
                let mut ticks = pts as i128;
                if info.kind == Kind::Audio && skip > 0 && info.sample_rate > 0 && num > 0 {
                    let (nn, d) = (skip as i128 * den, info.sample_rate as i128 * num);
                    ticks += (2 * nn + d).div_euclid(2 * d);
                }
                starts[t] = ticks.clamp(i64::MIN as i128 + 1, i64::MAX as i128) as i64;
            }
        }
        let to_us = |t: &TrackInfo, v: i64| -> i64 {
            let (num, den) = (t.time_base.0 as i128, t.time_base.1.max(1) as i128);
            let x = v as i128 * num * 1_000_000;
            ((2 * x + den).div_euclid(2 * den)).clamp(i64::MIN as i128 + 1, i64::MAX as i128) as i64
        };
        let fmt = (0..n)
            .filter(|&t| infos[t].is_av() && starts[t] != NOPTS)
            .map(|t| to_us(&infos[t], starts[t]))
            .min()
            // No audio/video start (a subtitle-only transport stream): the earliest start the container states
            // for any stream, as FFmpeg reports it. Matroska states none for subtitles, so this stays NOPTS there.
            .or_else(|| {
                (0..n)
                    .filter(|&t| starts[t] != NOPTS)
                    .map(|t| to_us(&infos[t], starts[t]))
                    .min()
            })
            .unwrap_or(NOPTS);
        if fmt != NOPTS {
            // Every other stream (subtitles, cover art, attachments) gets the format start, as FFmpeg fills them.
            for t in 0..n {
                let info = &infos[t];
                if starts[t] == NOPTS {
                    let (num, den) = (info.time_base.0.max(1) as i128, info.time_base.1 as i128);
                    let x = fmt as i128 * den;
                    let d = num * 1_000_000;
                    starts[t] = ((2 * x + d).div_euclid(2 * d)) as i64;
                }
            }
        }
        (starts, fmt)
    }

    /// The first keyframe of `track`, read ahead into the queue if needed (bounded). None if not found.
    pub fn first_keyframe(&mut self, track: usize) -> Option<&[u8]> {
        let has =
            |q: &VecDeque<Packet>| q.iter().position(|p| p.track as usize == track && p.key());
        let mut at = has(&self.pending);
        while at.is_none() && self.pending.len() < KEYFRAME_MAX_PACKETS && self.read_ahead() {
            let last = self.pending.len() - 1;
            let p = &self.pending[last];
            if p.track as usize == track && p.key() {
                at = Some(last);
            }
        }
        self.pending[at?].data.as_ref().map(|m| m.data())
    }
}
