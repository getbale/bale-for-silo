//! The container-neutral demuxer interface. Each container (Matroska, MPEG-TS now; MP4 later) implements
//! [`Demuxer`] in its own module and registers one [`ContainerEntry`] in [`CONTAINERS`]. Everything above this
//! trait (the handle, the C ABI, the start-time probe, the codec-parameter join) is shared and knows no container.
//!
//! Contract for an implementation:
//! - **IO** only through the [`Ctx`] it is given ([`Ctx::reader`]); never hold the source elsewhere. On a
//!   forward-only source ([`Reader::seekable`] false) never ask for an offset below what was already read: the
//!   reader refuses it with [`Error::Seek`], which the implementation returns as is.
//! - **Packet memory** only from [`Ctx::alloc`]. A packet returned from [`Demuxer::read_packet`] hands its
//!   [`Mem`] to the caller. Memory the implementation still holds (a queue, a half-read block) is released with
//!   [`PacketAlloc::release`] in [`Demuxer::reset`], [`Demuxer::seek`] and [`Demuxer::close`]. Per packet nothing else may be
//!   allocated on the common path (no Vec per packet): the TS module needs ~1,200 packets/s on 4 shared cores.
//!   `block_additional` / `new_extradata` are the exception (rare side data).
//! - **Timestamps** are in the track's time base ([`TrackInfo::time_base`]), signed 64-bit, [`NOPTS`] when
//!   unknown. Start times may be negative (codec delay, MPEG-TS wrap handling).
//! - **Errors**: [`Error::Data`] / [`Error::Limit`] in `read_packet` mean "this element was skipped; the next call
//!   resyncs" (the wrapper counts them against its SkipErrors). [`Error::Io`] / [`Error::Aborted`] keep no partial
//!   packet; after [`Demuxer::reset`] the next `read_packet` resumes after the last complete packet where the
//!   source allows, else returns [`Error::Seek`]. IO errors are never turned into end of file. `Ok(None)` is end of
//!   file only.
//! - **Seek** without an index must still work (Matroska without Cues scans cluster headers once; MPEG-TS bisects
//!   by PCR/pts). A forward-only source returns [`Error::Seek`].
//! - **Duration** may be unknown ([`FormatInfo::duration`] None), e.g. a forward-only TS or live Matroska.

use super::io::{Error, Limits, Mem, PacketAlloc, Reader, Result, Stats};
use crate::codecpar::BaleContainerVideo;
use std::ffi::{CStr, CString};

pub const NOPTS: i64 = i64::MIN;

/// Track kinds (`BALE_DEMUX_KIND_*`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Kind {
    Video = 0,
    Audio = 1,
    Data = 2,
    Subtitle = 3,
    Attachment = 4,
}

/// `BALE_DEMUX_PKT_*`.
pub const PKT_KEY: u32 = 1;
pub const PKT_CORRUPT: u32 = 2;
pub const PKT_DISCARD: u32 = 4;

/// `BALE_DEMUX_TRACK_*`.
pub const TRACK_ATTACHED_PIC: u32 = 1;
pub const TRACK_ENCODED: u32 = 2;

/// `BALE_DEMUX_FMT_*`.
pub const FMT_INDEX: u32 = 1;
pub const FMT_LIVE: u32 = 2;

/// `BALE_DEMUX_FORMAT_*`.
pub const FORMAT_MATROSKA: u32 = 1;
pub const FORMAT_MP4: u32 = 2;
pub const FORMAT_FMP4_STREAM: u32 = 4;
pub const FORMAT_MPEGTS: u32 = 8;

/// One packet. Its memory (if any) belongs to whoever holds the packet.
#[derive(Debug)]
pub struct Packet {
    pub track: u32,
    pub pts: i64,
    pub dts: i64,
    /// 0 = unknown.
    pub duration: i64,
    /// Byte offset FFmpeg would report as pkt->pos, -1 = none.
    pub pos: i64,
    pub data: Option<Mem>,
    pub flags: u32,
    pub skip_samples: u32,
    pub discard_padding: u32,
    pub new_extradata: Option<Vec<u8>>,
    /// (BlockAddID, BlockAdditional) of the first BlockMore.
    pub block_additional: Option<(u64, Vec<u8>)>,
}

impl Packet {
    pub fn new(track: u32) -> Self {
        Self {
            track,
            pts: NOPTS,
            dts: NOPTS,
            duration: 0,
            pos: -1,
            data: None,
            flags: 0,
            skip_samples: 0,
            discard_padding: 0,
            new_extradata: None,
            block_additional: None,
        }
    }
    pub fn size(&self) -> usize {
        self.data.as_ref().map_or(0, |m| m.len)
    }
    pub fn key(&self) -> bool {
        self.flags & PKT_KEY != 0
    }
    /// Gives the memory back to the allocator (a packet that is dropped, never handed out).
    pub fn release(self, alloc: &mut dyn PacketAlloc) {
        if let Some(m) = self.data {
            alloc.release(m);
        }
    }
}

/// One stream as FFmpeg would number it (`BaleDemuxTrack`). Strings are owned here and stay put until close.
#[derive(Clone, Debug)]
pub struct TrackInfo {
    pub kind: Kind,
    /// `BALE_CODEC_*` / `BALE_DEMUX_CODEC_*`, 0 = other.
    pub codec: u32,
    pub codec_name: &'static CStr,
    pub time_base: (u32, u32),
    /// Track time base. NOPTS here = the shared probe computes it from the first packets (FFmpeg's rule:
    /// first pts plus the skipped samples, subtitles get the format start).
    pub start_time: i64,
    pub duration: i64,
    pub disposition: u32,
    /// ISO 639-2 + NUL; all zero = no tag.
    pub language: [u8; 4],
    pub title: Option<CString>,
    pub extradata: Vec<u8>,
    pub codec_tag: u32,
    pub bit_rate: u32,
    pub sample_rate: u32,
    /// FFmpeg's codecpar.sample_rate before it decodes (Matroska OutputSamplingFrequency), 0 = `sample_rate`.
    pub out_sample_rate: u32,
    /// FFmpeg's layout from a Matroska FLAC's own channel mask comment, 0 = none.
    pub flac_mask: u64,
    pub channels: u32,
    pub channel_mask: u64,
    pub bits_per_coded_sample: u32,
    pub block_align: u32,
    pub frame_size: u32,
    pub initial_padding: u32,
    pub trailing_padding: u32,
    pub seek_preroll: u32,
    pub width: u32,
    pub height: u32,
    pub rotation: i32,
    pub flags: u32,
    pub file_name: Option<CString>,
    pub mime_type: Option<CString>,
    pub attachment_size: u64,
    /// Matroska V_MS/VFW/FOURCC: FFmpeg reads the block timestamps as dts, so its start-time probe finds no
    /// pts and the track gets the format start and duration.
    pub ms_compat: bool,
}

impl TrackInfo {
    pub fn new(kind: Kind, codec_name: &'static CStr, time_base: (u32, u32)) -> Self {
        Self {
            kind,
            codec: 0,
            codec_name,
            time_base,
            start_time: NOPTS,
            duration: NOPTS,
            disposition: 0,
            language: [0; 4],
            title: None,
            extradata: Vec::new(),
            codec_tag: 0,
            bit_rate: 0,
            sample_rate: 0,
            out_sample_rate: 0,
            flac_mask: 0,
            channels: 0,
            channel_mask: 0,
            bits_per_coded_sample: 0,
            block_align: 0,
            frame_size: 0,
            initial_padding: 0,
            trailing_padding: 0,
            seek_preroll: 0,
            width: 0,
            height: 0,
            rotation: 0,
            flags: 0,
            file_name: None,
            mime_type: None,
            attachment_size: 0,
            ms_compat: false,
        }
    }
    /// Takes part in the start-time probe (audio and video that are not cover art).
    pub fn is_av(&self) -> bool {
        matches!(self.kind, Kind::Video | Kind::Audio) && self.flags & TRACK_ATTACHED_PIC == 0
    }
}

/// `BaleDemuxFormat` minus what the shared layer fills (start time).
#[derive(Clone, Debug)]
pub struct FormatInfo {
    pub format: u32,
    pub name: &'static CStr,
    /// Microseconds; None = unknown.
    pub duration: Option<i64>,
    pub title: Option<CString>,
    pub flags: u32,
}

#[derive(Clone, Debug)]
pub struct ChapterInfo {
    pub start_ns: i64,
    pub end_ns: i64,
    pub uid: u64,
    pub title: Option<CString>,
}

/// `bale_demux_seek` arguments, already checked: `track` is a non-attachment track or None (the container's
/// default: first video, else first track).
#[derive(Clone, Copy, Debug)]
pub struct SeekRequest {
    pub track: Option<usize>,
    pub min_ts: i64,
    pub ts: i64,
    pub max_ts: i64,
    /// `BALE_DEMUX_SEEK_ANY`: the landing packet may be a non-keyframe.
    pub any: bool,
}

/// The direction FFmpeg's avformat_seek_file takes for a container without read_seek2 (Matroska, MPEG-TS): it
/// calls av_seek_frame with AVSEEK_FLAG_BACKWARD when ts is further from min_ts than from max_ts (unsigned
/// distances, so INT64_MIN/INT64_MAX ends count as far). av_seek_frame(BACKWARD) is (INT64_MIN, ts, ts):
/// backward; the wrapper's forward seek (min between the position and ts, max INT64_MAX): forward.
pub fn backward(req: &SeekRequest) -> bool {
    (req.ts as u64).wrapping_sub(req.min_ts as u64)
        > (req.max_ts as u64).wrapping_sub(req.ts as u64)
}

/// What a demuxer works with: the source, the caller's allocator, the limits and the shared counters.
pub struct Ctx {
    pub reader: Reader,
    pub alloc: Box<dyn PacketAlloc>,
    pub limits: Limits,
}

impl Ctx {
    pub fn stats(&mut self) -> &mut Stats {
        &mut self.reader.stats
    }
}

/// A container demuxer. See the module doc for the contract.
pub trait Demuxer {
    fn format(&self) -> &FormatInfo;
    /// Every stream in FFmpeg's order (tracks, then attachments).
    fn tracks(&self) -> &[TrackInfo];
    /// End of a track (largest pts + duration) in its time base from a read of the end of the source,
    /// NOPTS = not known (Matroska: never read).
    fn track_end(&self, _track: usize) -> i64 {
        NOPTS
    }
    fn chapters(&self) -> &[ChapterInfo] {
        &[]
    }
    /// Next packet in file order; `Ok(None)` at the end.
    fn read_packet(&mut self, ctx: &mut Ctx) -> Result<Option<Packet>>;
    /// Positions so the next packets start at the landing keyframe (avformat_seek_file semantics, track time
    /// base). Drops queued packets and per-codec state.
    fn seek(&mut self, ctx: &mut Ctx, req: &SeekRequest) -> Result<()>;
    /// AVDISCARD_ALL on or off for one track, from the next block/packet on. Discarded payloads must not be
    /// allocated.
    fn set_discard(&mut self, track: usize, discard: bool);
    /// After Io/Aborted: drop partial state (see the module doc).
    fn reset(&mut self, ctx: &mut Ctx);
    /// Releases every packet memory still held (before the handle is freed).
    fn close(&mut self, ctx: &mut Ctx);
    /// The container half of `bale_codecpar` for a video track, with the Dolby Vision record (borrowed, owned by
    /// the demuxer). `dovi_record` in the returned struct is left NULL; the caller points it at the slice.
    fn container_video(&self, _track: usize) -> Option<(BaleContainerVideo, &[u8])> {
        None
    }
    /// Bytes of an attachment or cover-art track from `offset`; Arg for other tracks.
    fn read_attachment(
        &mut self,
        _ctx: &mut Ctx,
        _track: usize,
        _offset: u64,
        _buf: &mut [u8],
    ) -> Result<usize> {
        Err(Error::Arg)
    }
}

/// One registered container.
pub struct ContainerEntry {
    pub format: u32,
    /// Sniffs the first bytes (total size None = unknown). Pure.
    pub probe: fn(head: &[u8], total: Option<u64>) -> bool,
    /// Reads the headers (reader at offset 0).
    pub open: fn(ctx: &mut Ctx) -> Result<Box<dyn Demuxer>>,
}

/// Every container, in probe order.
pub static CONTAINERS: &[ContainerEntry] = &[
    ContainerEntry {
        format: FORMAT_MATROSKA,
        probe: super::mkv::probe,
        open: super::mkv::open,
    },
    ContainerEntry {
        format: FORMAT_MPEGTS,
        probe: super::ts::probe,
        open: super::ts::open,
    },
];
