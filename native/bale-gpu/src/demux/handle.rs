//! One open demuxer as the C ABI sees it: the container's [`Demuxer`], its IO context, and a queue of packets
//! read ahead (for FFmpeg's start times and for `bale_demux_video_params`'s first keyframe). Queued packets are
//! handed out by `read_packet` in file order, so nothing is read twice and nothing is copied.

use super::audio_params::{self, AudioParams};
use super::demuxer::{
    CONTAINERS, ChapterInfo, Ctx, Demuxer, FORMAT_MPEGTS, FormatInfo, Kind, NOPTS, Packet,
    SeekRequest, TrackInfo,
};
use super::io::{Error, Limits, PacketAlloc, Reader, Result, Source};
use super::mkv::codec as ids;
use std::collections::VecDeque;

/// Packets per audio/video track the start-time probe waits for (enough for B-frame reordering).
const PROBE_PACKETS_PER_TRACK: u32 = 8;
/// Probe bound: packets in total.
const PROBE_MAX_PACKETS: usize = 2000;
/// Probe bound while reading on for extradata, MPEG-TS starts or PGS (FFmpeg's 5 s analyzeduration and 5 MB
/// probesize decide first; up to 4.5 MB of 4K video plus two TrueHD tracks were ~12000 packets).
const LATE_MAX_PACKETS: usize = 20000;
/// FFmpeg's default probesize: bytes of packet data find_stream_info reads at most.
const FFMPEG_PROBE_BYTES: usize = 5_000_000;
/// FFmpeg's default analyzeduration: one stream's packets spanning this much ends find_stream_info.
const FFMPEG_PROBE_US: i64 = 5_000_000;
/// Read-ahead bound for the first keyframe of a video track (bale_codecpar's suggestion is 300 packets).
const KEYFRAME_MAX_PACKETS: usize = 2000;

pub struct Handle {
    pub demux: Box<dyn Demuxer>,
    pub ctx: Ctx,
    pending: VecDeque<Packet>,
    pending_bytes: usize,
    /// The error that ended a read-ahead, for the read_packet after the queued packets.
    deferred: Option<Error>,
    discard: Vec<bool>,
    timings: Option<Timings>,
}

/// Stream timings and probe results as FFmpeg has them after avformat_find_stream_info
/// ([`Handle::timings`]).
#[derive(Clone, Debug)]
pub struct Timings {
    /// Start per track (track time base) and the format start (microseconds); NOPTS = unknown.
    pub starts: (Vec<i64>, i64),
    /// Duration per track (track time base); NOPTS = unknown.
    pub durations: Vec<i64>,
    /// Microseconds.
    pub format_duration: Option<i64>,
    /// Extradata taken from the first packet where the container has none (FFmpeg's extract_extradata).
    pub extradata: Vec<Option<Vec<u8>>>,
    /// PGS tracks whose size the container does not state: the video size from the presentation composition
    /// segment of their first packet, when the window has one (FFmpeg decodes one for it).
    pub size: Vec<Option<(u32, u32)>>,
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
            deferred: None,
            discard: vec![false; n],
            timings: None,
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
        if self.deferred.is_some() || self.pending_bytes >= self.ctx.limits.max_packet_bytes {
            return false;
        }
        match self.demux.read_packet(&mut self.ctx) {
            Ok(Some(p)) => {
                self.push_pending(p);
                true
            }
            // The demuxer has moved past the bad element.
            Ok(None) | Err(Error::Data | Error::Limit) => false,
            // A read failure or an abort: the caller has to see it, and the demuxer may read on without one.
            Err(e) => {
                self.deferred = Some(e);
                false
            }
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
        if let Some(e) = self.deferred.take() {
            return Err(e);
        }
        self.demux.read_packet(&mut self.ctx)
    }

    fn drop_pending(&mut self) {
        while let Some(p) = self.pending.pop_front() {
            p.release(self.ctx.alloc.as_mut());
        }
        self.pending_bytes = 0;
        self.deferred = None;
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

    /// Start times per track (track time base) and the format start (microseconds); see [`Timings`].
    pub fn starts(&mut self) -> &(Vec<i64>, i64) {
        &self.timings().starts
    }

    /// Track durations (track time base, NOPTS = unknown), see [`Timings`].
    pub fn durations(&mut self) -> &[i64] {
        &self.timings().durations
    }

    /// The format duration in microseconds, see [`Timings`].
    pub fn format_duration(&mut self) -> Option<i64> {
        self.timings().format_duration
    }

    /// A track's extradata: the container's, else what FFmpeg extracts from the track's first packet.
    pub fn extradata(&mut self, track: usize) -> &[u8] {
        if self
            .timings()
            .extradata
            .get(track)
            .is_some_and(Option::is_some)
        {
            let t = self.timings.as_ref().expect("set above");
            return t.extradata[track].as_deref().unwrap_or(&[]);
        }
        &self.demux.tracks()[track].extradata
    }

    /// FFmpeg's timings, computed once (reads the probe window ahead; those packets stay queued).
    pub fn timings(&mut self) -> &Timings {
        if self.timings.is_none() {
            let t = self.compute_timings();
            self.timings = Some(t);
        }
        self.timings.as_ref().expect("set above")
    }

    /// Reads packets from the start until the timings have theirs, within the bounds of FFmpeg's
    /// avformat_find_stream_info. Returns how many queued packets that window holds. FFmpeg reads on for two more
    /// things, up to 5 MB, that playback has no use for: only with [`Limits::whole_probe`].
    fn probe_window(&mut self) -> usize {
        let infos = self.tracks();
        let n = infos.len();
        let ts = self.format().format == FORMAT_MPEGTS;
        let whole = self.ctx.limits.whole_probe;
        // Audio/video tracks whose start the window gives: PROBE_PACKETS_PER_TRACK each (the old bound).
        let av: Vec<bool> = infos
            .iter()
            .map(|t| t.is_av() && !t.ms_compat && t.start_time == NOPTS)
            .collect();
        // Tracks to read on for, within FFmpeg's own bounds (FFMPEG_PROBE_*): MPEG-1/2/4 video without extradata
        // extracts it from its first packet; MPEG-TS has no header (AVFMTCTX_NOHEADER), so FFmpeg always reads to
        // the bound and every stream that shows up in it gets its own start. PGS needs a packet for its size
        // (has_codec_parameters), which every PGS packet states again.
        let late: Vec<bool> = infos
            .iter()
            .map(|t| {
                t.start_time == NOPTS
                    && ((whole && t.codec == ids::HDMV_PGS)
                        || (ts && t.kind != Kind::Attachment)
                        || wants_extradata(t))
            })
            .collect();
        // A stream FFmpeg has no codec for (an attachment of unknown MIME type, an unknown CodecID) never gets
        // its parameters: FFmpeg then reads to its bounds, and every stream seen on the way gets its own start.
        let to_bound = whole
            && infos
                .iter()
                .any(|t| t.kind != Kind::Data && ffmpeg_unknown(t));
        let mut count = vec![0u32; n];
        let mut span: Vec<Option<(i64, i64, i64)>> = vec![None; n]; // (first pts, last end, sum of durations)
        let mut bytes = 0usize;
        let mut ffmpeg_bound = false;
        let mut i = 0;
        loop {
            let av_done = (0..n).all(|t| !av[t] || count[t] >= PROBE_PACKETS_PER_TRACK);
            let late_done = ffmpeg_bound || (!to_bound && (0..n).all(|t| !late[t] || count[t] > 0));
            if av_done && late_done {
                break;
            }
            let mut cap = if av_done { 0 } else { PROBE_MAX_PACKETS };
            if !late_done {
                cap = cap.max(LATE_MAX_PACKETS);
            }
            if i >= cap || (i == self.pending.len() && !self.read_ahead()) {
                break;
            }
            let p = &self.pending[i];
            i += 1;
            let t = p.track as usize;
            if t >= n {
                continue;
            }
            count[t] += 1;
            bytes += p.size();
            if bytes >= FFMPEG_PROBE_BYTES {
                ffmpeg_bound = true;
            }
            let info = &self.demux.tracks()[t];
            if info.is_av() && p.pts != NOPTS {
                let s = span[t].get_or_insert((p.pts, p.pts, 0));
                s.1 = s.1.max(p.pts + p.duration.max(0));
                s.2 += p.duration.max(0);
                let ticks = (s.1 - s.0).max(s.2);
                let us = rescale(ticks, info.time_base, (1, 1_000_000));
                if us >= FFMPEG_PROBE_US {
                    ffmpeg_bound = true;
                }
            }
        }
        i
    }

    /// FFmpeg's stream timings, from the probe window:
    /// - own start: the container's, else the earliest pts among an audio/video track's first packets plus its
    ///   skipped samples (rescaled, rounded); subtitle and data tracks: their first packet's pts; Matroska VFW
    ///   video (FFmpeg reads dts only) and cover art: none;
    /// - duration: the container's, else (MPEG-TS) the end of the source's tail minus the own start;
    /// - format start/duration as update_stream_timings: earliest audio/video start (a subtitle/data start less
    ///   than 1 s earlier wins), the container's duration, else the largest of the track durations and the
    ///   latest end minus the start; every value rescaled on its own (av_rescale_q, halves away from zero);
    /// - tracks with no own start then get the format start and the format duration (fill_all_stream_timings).
    fn compute_timings(&mut self) -> Timings {
        let window = self.probe_window();
        let infos = self.demux.tracks();
        let n = infos.len();
        let mut first: Vec<Option<(i64, u32)>> = vec![None; n];
        let mut first_pkt: Vec<Option<usize>> = vec![None; n];
        for (k, p) in self.pending.iter().take(window).enumerate() {
            let t = p.track as usize;
            if t >= n {
                continue;
            }
            first_pkt[t].get_or_insert(k);
            if p.pts == NOPTS {
                continue;
            }
            match &mut first[t] {
                // Only the CodecDelay counts, not a block's own trimming (measured with ffprobe 9.1).
                None => first[t] = Some((p.pts, p.skip_samples.min(infos[t].initial_padding))),
                // Audio/video: the earliest of the first packets (B-frame reordering).
                Some((m, _)) if p.pts < *m && infos[t].is_av() => *m = p.pts,
                _ => {}
            }
        }
        let mut starts = vec![NOPTS; n];
        let mut durations = vec![NOPTS; n];
        let mut extradata: Vec<Option<Vec<u8>>> = vec![None; n];
        let mut size: Vec<Option<(u32, u32)>> = vec![None; n];
        for t in 0..n {
            let info = &infos[t];
            if info.start_time != NOPTS {
                starts[t] = info.start_time;
            } else if let Some((pts, skip)) = first[t] {
                match info.kind {
                    Kind::Video | Kind::Audio if info.is_av() && !info.ms_compat => {
                        let (num, den) = (info.time_base.0 as i128, info.time_base.1 as i128);
                        let mut ticks = pts as i128;
                        if info.kind == Kind::Audio && skip > 0 && info.sample_rate > 0 && num > 0 {
                            let (nn, d) = (skip as i128 * den, info.sample_rate as i128 * num);
                            ticks += (2 * nn + d).div_euclid(2 * d);
                        }
                        starts[t] = ticks.clamp(i64::MIN as i128 + 1, i64::MAX as i128) as i64;
                    }
                    Kind::Subtitle | Kind::Data => starts[t] = pts,
                    _ => {}
                }
            }
            durations[t] = if info.duration != NOPTS {
                info.duration
            } else {
                let end = self.demux.track_end(t);
                match (end, starts[t]) {
                    (e, s) if e != NOPTS && s != NOPTS && e.saturating_sub(s) > 0 => e - s,
                    _ => NOPTS,
                }
            };
            if wants_extradata(info)
                && let Some(k) = first_pkt[t]
                && let Some(m) = &self.pending[k].data
            {
                extradata[t] = extract_extradata(info.codec_name, m.data());
            }
            if info.codec == ids::HDMV_PGS
                && info.width == 0
                && let Some(k) = first_pkt[t]
                && let Some(m) = &self.pending[k].data
                && let [0x16, _, _, w0, w1, h0, h1, ..] = *m.data()
            {
                let (w, h) = (u16::from_be_bytes([w0, w1]), u16::from_be_bytes([h0, h1]));
                size[t] = Some((w as u32, h as u32));
            }
        }
        // update_stream_timings
        let us = |t: usize, v: i64| rescale(v, infos[t].time_base, (1, 1_000_000));
        let (mut start, mut start_text) = (i64::MAX, i64::MAX);
        let (mut end, mut end_text) = (i64::MIN, i64::MIN);
        let (mut dur, mut dur_text) = (i64::MIN, i64::MIN);
        for t in 0..n {
            let text = matches!(infos[t].kind, Kind::Subtitle | Kind::Data);
            if starts[t] != NOPTS && infos[t].time_base.1 != 0 {
                let s1 = us(t, starts[t]);
                if text {
                    start_text = start_text.min(s1);
                } else {
                    start = start.min(s1);
                }
                if durations[t] != NOPTS
                    && let Some(e1) = s1.checked_add(us(t, durations[t]))
                {
                    if text {
                        end_text = end_text.max(e1);
                    } else {
                        end = end.max(e1);
                    }
                }
            }
            if durations[t] != NOPTS {
                let d1 = us(t, durations[t]);
                if text {
                    dur_text = dur_text.max(d1);
                } else {
                    dur = dur.max(d1);
                }
            }
        }
        let near = |a: i64, b: i64| (a as i128 - b as i128) < 1_000_000;
        if start == i64::MAX || (start > start_text && near(start, start_text)) {
            start = start_text;
        }
        if end == i64::MIN || (end < end_text && near(end_text, end)) {
            end = end_text;
        }
        if dur == i64::MIN || (dur < dur_text && near(dur_text, dur)) {
            dur = dur_text;
        }
        let fmt_start = if start == i64::MAX { NOPTS } else { start };
        if fmt_start != NOPTS && end != i64::MIN && end >= fmt_start {
            dur = dur.max(end - fmt_start);
        }
        let fmt_duration = self
            .demux
            .format()
            .duration
            .or((dur != i64::MIN && dur > 0).then_some(dur));
        // fill_all_stream_timings
        for t in 0..n {
            if starts[t] == NOPTS {
                let tb = infos[t].time_base;
                if fmt_start != NOPTS {
                    starts[t] = rescale(fmt_start, (1, 1_000_000), tb);
                }
                if let Some(d) = fmt_duration {
                    durations[t] = rescale(d, (1, 1_000_000), tb);
                }
            }
        }
        Timings {
            starts: (starts, fmt_start),
            durations,
            format_duration: fmt_duration,
            extradata,
            size,
        }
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

    /// Audio stream parameters as FFmpeg has them after avformat_find_stream_info, None when `track` is not audio. Reads
    /// ahead to the track's first packet (bounded like [`Self::first_keyframe`]; the packets stay queued).
    pub fn audio_params(&mut self, track: usize) -> Option<AudioParams> {
        if self.tracks().get(track)?.kind != Kind::Audio {
            return None;
        }
        // FFmpeg's window first: values it averages over the packets it reads are compared across it.
        self.timings();
        let mine = |p: &Packet| p.track as usize == track;
        if !self.pending.iter().any(mine) {
            while self.pending.len() < KEYFRAME_MAX_PACKETS
                && self.read_ahead()
                && !self.pending.back().is_some_and(mine)
            {}
        }
        let t = &self.demux.tracks()[track];
        let c = audio_params::Container {
            codec: t.codec,
            codec_name: t.codec_name.to_str().unwrap_or(""),
            codec_tag: t.codec_tag,
            extradata: &t.extradata,
            sample_rate: if t.out_sample_rate != 0 {
                t.out_sample_rate
            } else {
                t.sample_rate
            },
            channels: t.channels,
            channel_mask: if t.flac_mask != 0 {
                t.flac_mask
            } else {
                t.channel_mask
            },
            bits_per_coded_sample: t.bits_per_coded_sample,
        };
        let frames: Vec<&[u8]> = self
            .pending
            .iter()
            .filter(|p| mine(p))
            .map(|p| p.data.as_ref().map_or(&[][..], |m| m.data()))
            .collect();
        Some(audio_params::resolve(&c, &frames))
    }
}

/// av_rescale_q with AV_ROUND_NEAR_INF: v * from / to, halves away from zero. NOPTS stays NOPTS.
pub fn rescale(v: i64, from: (u32, u32), to: (u32, u32)) -> i64 {
    if v == NOPTS {
        return NOPTS;
    }
    let num = v as i128 * from.0 as i128 * to.1 as i128;
    let den = (from.1 as i128 * to.0 as i128).max(1);
    let q = if num >= 0 {
        (num + den / 2) / den
    } else {
        (num - den / 2) / den
    };
    q.clamp(i64::MIN as i128 + 1, i64::MAX as i128) as i64
}

/// No FFmpeg codec: an attachment without a font MIME type, a track named by its CodecID.
fn ffmpeg_unknown(t: &TrackInfo) -> bool {
    matches!(
        t.codec_name.to_bytes(),
        b"" | b"unknown" | b"V_MS/VFW/FOURCC" | b"A_MS/ACM"
    )
}

/// Video codecs whose extradata FFmpeg's find_stream_info takes from the first packet when the container gives
/// none (extract_extradata; H.264/HEVC/AV1/VC-1 are on its list too but always carry a CodecPrivate in
/// Matroska, and MPEG-TS derives theirs itself).
fn wants_extradata(t: &TrackInfo) -> bool {
    t.kind == Kind::Video
        && t.extradata.is_empty()
        && t.flags & super::demuxer::TRACK_ATTACHED_PIC == 0
        && matches!(
            t.codec_name.to_bytes(),
            b"mpeg4" | b"mpeg1video" | b"mpeg2video"
        )
}

/// extract_extradata_mpeg4 / _mpeg12 on one packet: MPEG-4 Part 2, everything before the first GOV (0x1B3)
/// or VOP (0x1B6) start code (none if it starts there); MPEG-1/2, from a sequence header (0x1B3) on, everything
/// before the first start code after it that is not an extension (0x1B5).
fn extract_extradata(codec_name: &std::ffi::CStr, data: &[u8]) -> Option<Vec<u8>> {
    let mut state = u32::MAX;
    if codec_name.to_bytes() == b"mpeg4" {
        for (i, &b) in data.iter().enumerate() {
            state = (state << 8) | b as u32;
            if state == 0x1B3 || state == 0x1B6 {
                // i is the code's last byte: the code starts at i - 3.
                return (i + 1 > 4).then(|| data[..i - 3].to_vec());
            }
        }
        return None;
    }
    let mut found = false;
    for (i, &b) in data.iter().enumerate() {
        state = (state << 8) | b as u32;
        if state == 0x1B3 {
            found = true;
        } else if found && state != 0x1B5 && (0x100..0x200).contains(&state) {
            return Some(data[..i - 3].to_vec());
        }
    }
    None
}
