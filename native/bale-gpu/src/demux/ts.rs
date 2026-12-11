//! MPEG-TS / M2TS behind the shared [`Demuxer`] trait: an adapter over [`crate::demux_ts::TsDemuxer`], which
//! does the parsing (see its module doc for the output rules). This file maps its tracks, packets, errors, seeks
//! and limits to the shared layer's.
//!
//! - **IO**: the TS demuxer buffers on its own (64 KiB, one transport packet at a time). Its [`TsSource`] reads
//!   through the handle's [`Reader`] with [`Reader::read_through`]: the bytes open's format probe already holds are
//!   served from that buffer (so a forward-only source is not read twice), the rest go to the caller's `read_at`.
//!   The reader is moved into the source for the length of each call and back afterwards ([`Ts::lend`]), so the
//!   forward-only floor, the abort check and the read counters stay the shared ones.
//! - **Packets**: the TS demuxer lends each payload; it is copied once into caller memory (plus zeroed padding).
//!   Packets of discarded tracks are not copied and need no allocation (TS multiplexes every PID into one byte
//!   stream, so their bytes are still read and parsed). `corrupt` (continuity-counter gap) is
//!   `BALE_DEMUX_PKT_CORRUPT`. Video dts is the stream's (unlike Matroska).
//! - **Errors**: TS `Data` -> [`Error::Data`], `Limit` -> [`Error::Limit`], `Seek` -> [`Error::Seek`], `Io` -> the
//!   shared reader's error (Io, Aborted, or Seek for a backward read on a forward-only source).
//! - **Limits**: `max_packet_bytes` bounds one PES / access unit; all assembly buffers together are bounded by
//!   64 MiB, or twice `max_packet_bytes` when that is larger.
//! - **Seek**: FFmpeg's generic timestamp search (no index, see `demux_ts::seek`); min_ts/max_ts only pick the
//!   direction ([`backward`]). A failed seek leaves the TS demuxer where it was (its parser state is set aside
//!   during the probes and put back), so the handle's queued packets stay valid.

use super::demuxer::{
    Ctx, Demuxer, FMT_LIVE, FORMAT_MPEGTS, FormatInfo, Kind, NOPTS, PKT_CORRUPT, PKT_KEY, Packet,
    SeekRequest, TrackInfo, backward,
};
use super::io::{Error, PADDING, Reader, Result, Source};
use super::mkv::codec as ids;
use crate::codecpar::{
    BaleContainerVideo, BaleVideoParams, CODEC_H264, CODEC_HEVC, CODEC_MPEG2, CODEC_MPEG4,
    CODEC_VC1, PARAMS_SIZE_1, bale_codecpar_video,
};
use crate::demux_ts::{self, Codec, Options, SeekMode, TsDemuxer};
use std::ffi::CStr;
use std::{io, ptr};

/// Sniffs 188/192/204-byte packets (five sync bytes in a row, after M2TS's 4-byte prefix for 192).
pub fn probe(head: &[u8], _total: Option<u64>) -> bool {
    demux_ts::probe(head)
}

pub fn open(ctx: &mut Ctx) -> Result<Box<dyn Demuxer>> {
    Ok(Box::new(Ts::open(ctx)?))
}

/// Stands in for the handle's source while the real reader is lent to the TS demuxer. Never read.
struct Detached;

impl Source for Detached {
    fn read_at(&mut self, _offset: u64, _buf: &mut [u8]) -> Result<usize> {
        Err(Error::Io)
    }
    fn size(&self) -> Option<u64> {
        None
    }
    fn seekable(&self) -> bool {
        false
    }
}

/// A reader with no buffer and a zero-size source: no allocation.
fn placeholder() -> Reader {
    Reader::new(Box::new(Detached), 0)
}

/// The TS demuxer's view of the handle's reader.
struct TsSource {
    reader: Option<Reader>,
    size: Option<u64>,
    seekable: bool,
    /// The shared error behind the last failed read.
    err: Option<Error>,
}

impl demux_ts::Source for TsSource {
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> io::Result<usize> {
        let Some(r) = self.reader.as_mut() else {
            self.err = Some(Error::Io);
            return Err(io::Error::other("reader not lent"));
        };
        r.read_through(offset, buf).map_err(|e| {
            self.err = Some(e);
            io::Error::other("read failed")
        })
    }
    fn size(&self) -> Option<u64> {
        self.size
    }
    fn seekable(&self) -> bool {
        self.seekable
    }
}

fn map_err(e: demux_ts::Error, src: &mut TsSource) -> Error {
    match e {
        demux_ts::Error::Io(_) => src.err.take().unwrap_or(Error::Io),
        demux_ts::Error::Data(_) => Error::Data,
        demux_ts::Error::Limit => Error::Limit,
        demux_ts::Error::Seek => Error::Seek,
    }
}

/// `BALE_CODEC_*` / `BALE_DEMUX_CODEC_*` and FFmpeg's name. Codecs with no number in the header get 0.
fn codec_ids(c: Codec) -> (u32, &'static CStr) {
    match c {
        Codec::Mpeg1Video => (0, c"mpeg1video"),
        Codec::Mpeg2Video => (CODEC_MPEG2, c"mpeg2video"),
        Codec::Mpeg4 => (CODEC_MPEG4, c"mpeg4"),
        Codec::H264 => (CODEC_H264, c"h264"),
        Codec::Hevc => (CODEC_HEVC, c"hevc"),
        Codec::Vc1 => (CODEC_VC1, c"vc1"),
        Codec::Aac => (ids::AAC, c"aac"),
        // LATM-wrapped AAC is a different FFmpeg decoder (aac_latm): not BALE_DEMUX_CODEC_AAC.
        Codec::AacLatm => (0, c"aac_latm"),
        Codec::Ac3 => (ids::AC3, c"ac3"),
        Codec::Eac3 => (ids::EAC3, c"eac3"),
        Codec::Mp1 => (ids::MP1, c"mp1"),
        Codec::Mp2 => (ids::MP2, c"mp2"),
        Codec::Mp3 => (ids::MP3, c"mp3"),
        Codec::Dts => (ids::DTS, c"dts"),
        Codec::Opus => (ids::OPUS, c"opus"),
        Codec::TrueHd => (ids::TRUEHD, c"truehd"),
        Codec::PcmBluray => (0, c"pcm_bluray"),
        Codec::Pgs => (ids::HDMV_PGS, c"hdmv_pgs_subtitle"),
        Codec::PgsText => (0, c"hdmv_text_subtitle"),
        Codec::DvbSub => (ids::DVB_SUBTITLE, c"dvb_subtitle"),
        Codec::DvbTeletext => (ids::DVB_TELETEXT, c"dvb_teletext"),
        Codec::Data => (ids::BIN_DATA, c"bin_data"),
    }
}

pub struct Ts {
    ts: TsDemuxer<TsSource>,
    format: FormatInfo,
    infos: Vec<TrackInfo>,
    /// Per track: MPEG-1/2 sequence-header frame rate for container_video.
    frame_rates: Vec<(u32, u32)>,
    discard: Vec<bool>,
    seen: Seen,
}

impl Ts {
    fn open(ctx: &mut Ctx) -> Result<Self> {
        let reader = std::mem::replace(&mut ctx.reader, placeholder());
        let src = TsSource {
            size: reader.size(),
            seekable: reader.seekable(),
            reader: Some(reader),
            err: None,
        };
        let mp = ctx.limits.max_packet_bytes;
        let options = Options {
            max_packet_bytes: mp,
            max_buffered_bytes: (64usize << 20).max(mp.saturating_mul(2)),
        };
        // On failure the reader goes down with the source; the handle is not created then.
        let mut ts = TsDemuxer::open(src, options).map_err(open_error)?;
        ctx.reader = ts.source_mut().reader.take().unwrap_or_else(placeholder);
        let tf = ts.format();
        let format = FormatInfo {
            format: FORMAT_MPEGTS,
            name: c"mpegts",
            // The shared layer works the format start and duration out from the tracks (FFmpeg's
            // update_stream_timings), so they come out rounded as FFmpeg rounds them.
            duration: None,
            title: None,
            flags: if tf.forward_only { FMT_LIVE } else { 0 },
        };
        let mut infos = Vec::with_capacity(ts.tracks().len());
        let mut frame_rates = Vec::with_capacity(ts.tracks().len());
        for t in ts.tracks() {
            let kind = match t.kind() {
                demux_ts::Kind::Video => Kind::Video,
                demux_ts::Kind::Audio => Kind::Audio,
                demux_ts::Kind::Data => Kind::Data,
                demux_ts::Kind::Subtitle => Kind::Subtitle,
            };
            let (codec, name) = codec_ids(t.codec);
            let mut info = TrackInfo::new(kind, name, demux_ts::TIME_BASE);
            info.codec = codec;
            // Only a start the track's own packets gave; the shared layer reads further for subtitle and
            // data tracks and fills the rest from the format start.
            info.start_time = t.first_pts;
            info.disposition = t.disposition;
            if let Some(l) = &t.language {
                let b = l.as_bytes();
                if b.len() == 3 && b.iter().all(|c| c.is_ascii_graphic()) {
                    info.language = [b[0], b[1], b[2], 0];
                }
            }
            info.extradata = t.extradata.clone().unwrap_or_default();
            info.sample_rate = t.sample_rate;
            info.channels = t.channels;
            info.width = t.width;
            info.height = t.height;
            if t.codec.au_split() && info.width == 0 {
                // H.264/HEVC: the size is in the SPS (extradata), as bale_codecpar reads it.
                if let Some((w, h)) = sps_size(codec, &info.extradata) {
                    (info.width, info.height) = (w, h);
                }
            }
            frame_rates.push(t.frame_rate);
            infos.push(info);
        }
        let n = infos.len();
        let s = ts.stats();
        Ok(Self {
            ts,
            format,
            infos,
            frame_rates,
            discard: vec![false; n],
            seen: Seen(s.resyncs, s.dropped),
        })
    }
}

/// TS counters already added to the shared stats (resyncs, dropped).
#[derive(Default)]
struct Seen(u64, u64);

/// Runs `f` with the handle's reader lent to the TS demuxer's source, then takes it back and adds the TS
/// counters to the shared stats.
fn lend<R>(
    ts: &mut TsDemuxer<TsSource>,
    seen: &mut Seen,
    reader: &mut Reader,
    f: impl FnOnce(&mut TsDemuxer<TsSource>) -> R,
) -> R {
    let src = ts.source_mut();
    src.reader = Some(std::mem::replace(reader, placeholder()));
    src.err = None;
    let r = f(ts);
    *reader = ts.source_mut().reader.take().unwrap_or_else(placeholder);
    let s = ts.stats();
    let add = (s.resyncs - seen.0).min(u32::MAX as u64) as u32;
    reader.stats.resyncs = reader.stats.resyncs.saturating_add(add);
    reader.stats.dropped += s.dropped - seen.1;
    *seen = Seen(s.resyncs, s.dropped);
    r
}

fn open_error(e: demux_ts::Error) -> Error {
    match e {
        // The source's own error is lost with the source; at open every failure means "fall back".
        demux_ts::Error::Io(_) => Error::Io,
        demux_ts::Error::Data(_) => Error::Data,
        demux_ts::Error::Limit => Error::Limit,
        demux_ts::Error::Seek => Error::Seek,
    }
}

/// Display size of an H.264/HEVC track from its parameter sets (no frame needed).
fn sps_size(codec: u32, extradata: &[u8]) -> Option<(u32, u32)> {
    if extradata.is_empty() {
        return None;
    }
    let c = BaleContainerVideo {
        codec,
        ..BaleContainerVideo::default()
    };
    let mut p = BaleVideoParams {
        struct_size: PARAMS_SIZE_1,
        ..Default::default()
    };
    // SAFETY: valid structs of their ABI 1 size; extradata readable for its length; no frame.
    let r = unsafe {
        bale_codecpar_video(
            &c,
            extradata.as_ptr(),
            extradata.len() as u64,
            ptr::null(),
            0,
            &mut p,
        )
    };
    (r >= 0 && p.width > 0 && p.height > 0).then_some((p.width, p.height))
}

impl Demuxer for Ts {
    fn format(&self) -> &FormatInfo {
        &self.format
    }

    fn track_end(&self, track: usize) -> i64 {
        self.ts.tracks().get(track).map_or(NOPTS, |t| t.end_ts)
    }

    fn tracks(&self) -> &[TrackInfo] {
        &self.infos
    }

    fn read_packet(&mut self, ctx: &mut Ctx) -> Result<Option<Packet>> {
        let Ctx { reader, alloc, .. } = ctx;
        let discard = &self.discard;
        let mut dropped = 0u64;
        let r = lend(&mut self.ts, &mut self.seen, reader, |d| {
            loop {
                let p = match d.read_packet() {
                    Ok(Some(p)) => p,
                    Ok(None) => return Ok(None),
                    Err(e) => return Err(map_err(e, d.source_mut())),
                };
                if discard.get(p.track).copied().unwrap_or(true) {
                    dropped += 1;
                    continue;
                }
                let mut out = Packet::new(p.track as u32);
                out.pts = p.pts;
                out.dts = p.dts;
                out.duration = p.duration;
                out.pos = p.pos;
                out.flags =
                    if p.key { PKT_KEY } else { 0 } | if p.corrupt { PKT_CORRUPT } else { 0 };
                if !p.data.is_empty() {
                    let len = p.data.len();
                    let mut m = alloc.alloc(len).ok_or(Error::NoMem)?;
                    let b = m.buf_mut();
                    b[..len].copy_from_slice(p.data);
                    b[len..len + PADDING].fill(0);
                    out.data = Some(m);
                }
                return Ok(Some(out));
            }
        });
        reader.stats.dropped += dropped;
        r
    }

    fn seek(&mut self, ctx: &mut Ctx, req: &SeekRequest) -> Result<()> {
        if !ctx.reader.seekable() {
            return Err(Error::Seek);
        }
        let n = self.infos.len();
        let live = |t: usize| !self.discard[t];
        let track = match req.track {
            Some(t) if t < n => {
                if !live(t) {
                    return Err(Error::Arg);
                }
                t
            }
            Some(_) => return Err(Error::Arg),
            None => (0..n)
                .find(|&t| live(t) && self.infos[t].kind == Kind::Video)
                .or_else(|| (0..n).find(|&t| live(t)))
                .unwrap_or(0),
        };
        // FFmpeg's avformat_seek_file falls back to av_seek_frame here (MPEG-TS has no read_seek2), backward when
        // ts is further from min_ts than from max_ts. SEEK_ANY changes nothing: the search has no keyframes.
        let mode = if backward(req) {
            SeekMode::Backward
        } else {
            SeekMode::Forward
        };
        let ts = req.ts;
        lend(&mut self.ts, &mut self.seen, &mut ctx.reader, |d| {
            d.seek(Some(track), ts, mode)
                .map_err(|e| map_err(e, d.source_mut()))
        })
    }

    fn set_discard(&mut self, track: usize, discard: bool) {
        if let Some(d) = self.discard.get_mut(track) {
            *d = discard;
        }
    }

    /// The TS demuxer keeps no partial packet across an IO error: it retries the transport packet it failed on.
    /// On a forward-only source a retry below the bytes already read fails with Seek, as the ABI says.
    fn reset(&mut self, _ctx: &mut Ctx) {}

    /// Nothing of the caller's memory is held here (payloads live in the TS demuxer's own buffers).
    fn close(&mut self, _ctx: &mut Ctx) {}

    fn container_video(&self, track: usize) -> Option<(BaleContainerVideo, &[u8])> {
        let info = self.infos.get(track)?;
        if info.kind != Kind::Video {
            return None;
        }
        let mut c = BaleContainerVideo {
            codec: info.codec,
            ..BaleContainerVideo::default()
        };
        // MPEG-1/2 size and rate come from the sequence header; H.264/HEVC leave them to bale_codecpar.
        if !matches!(info.codec, CODEC_H264 | CODEC_HEVC) {
            (c.width, c.height) = (info.width, info.height);
        }
        let (num, den) = self.frame_rates[track];
        if num > 0 && den > 0 {
            (c.frame_rate_num, c.frame_rate_den) = (num, den);
        }
        Some((c, &[]))
    }
}
