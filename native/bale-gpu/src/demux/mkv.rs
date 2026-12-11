//! Matroska/WebM demuxer, written from the Matroska specification (RFC 9559) and FFmpeg's behaviour. For what
//! was read of FFmpeg and what new work may use, see [`crate::demux`] (demux.rs).
//!
//! Parsing is strictly in file order, so a forward-only source is never read backwards:
//! - open reads level-1 elements up to the first Cluster. Masters (SeekHead, Info, Tracks, Chapters) are read
//!   whole into memory within the header budget and parsed from the slice; Attachments are walked child by child
//!   and their FileData is skipped (fonts are never read; cover art only through `read_attachment`). Cues are
//!   only located (lazy) unless the config asks for them. On a seekable source the SeekHead's Info, Tracks,
//!   Chapters and Attachments after the clusters are followed; Cues stay lazy. No usable track: E_UNSUPPORTED.
//! - read_packet walks clusters. A SimpleBlock's laces are read one per call, when their turn comes. A
//!   BlockGroup is read payload first: its frames go into packet memory as the Block is met, and the later
//!   children (BlockDuration, ReferenceBlock, DiscardPadding, BlockAdditions) patch timing and flags afterwards.
//! - seek uses Cues (read on the first seek; damaged ones count as none) or a one-time scan of cluster and block
//!   headers, then drops audio and video until the seek track's keyframe (FFmpeg's measured rule; subtitles
//!   pass). The direction is avformat_seek_file's fallback ([`backward`]): backward lands on the last keyframe at
//!   or before the target, forward on the first at or after it, else on the last one at or after min_ts, else
//!   [`Error::Seek`]. Without Cues the scan keeps each cluster's first keyframe; the seek then
//!   walks on (bounded) to the keyframes around the target, as FFmpeg's index of every keyframe read does.
//!   SEEK_ANY drops whole audio/video blocks before the target until the first one at or after it. TrueHD/MLP
//!   then wait for a major sync ([`MlpWait`]).

pub mod codec;

use super::demuxer::{
    ChapterInfo, Ctx, Demuxer, FMT_INDEX, FMT_LIVE, FORMAT_MATROSKA, FormatInfo, Kind, NOPTS,
    PKT_KEY, Packet, SeekRequest, TRACK_ATTACHED_PIC, TRACK_ENCODED, TrackInfo, backward,
};
use super::ebml::{self, Header, UNKNOWN_SIZE};
use super::io::{Error, Mem, PADDING, Reader, Result};
use crate::codecpar::{BaleContainerVideo, UNSET};
use std::collections::VecDeque;
use std::ffi::CString;

mod id {
    pub const EBML: u32 = 0x1A45DFA3;
    pub const EBML_MAX_ID_LENGTH: u32 = 0x42F2;
    pub const EBML_MAX_SIZE_LENGTH: u32 = 0x42F3;
    pub const DOC_TYPE: u32 = 0x4282;
    pub const SEGMENT: u32 = 0x18538067;
    pub const SEEK_HEAD: u32 = 0x114D9B74;
    pub const SEEK: u32 = 0x4DBB;
    pub const SEEK_ID: u32 = 0x53AB;
    pub const SEEK_POSITION: u32 = 0x53AC;
    pub const INFO: u32 = 0x1549A966;
    pub const TIMESTAMP_SCALE: u32 = 0x2AD7B1;
    pub const DURATION: u32 = 0x4489;
    pub const TITLE: u32 = 0x7BA9;
    pub const TRACKS: u32 = 0x1654AE6B;
    pub const TRACK_ENTRY: u32 = 0xAE;
    pub const TRACK_NUMBER: u32 = 0xD7;
    pub const TRACK_TYPE: u32 = 0x83;
    pub const FLAG_DEFAULT: u32 = 0x88;
    pub const FLAG_FORCED: u32 = 0x55AA;
    pub const FLAG_HEARING_IMPAIRED: u32 = 0x55AB;
    pub const FLAG_VISUAL_IMPAIRED: u32 = 0x55AC;
    pub const FLAG_ORIGINAL: u32 = 0x55AE;
    pub const FLAG_COMMENTARY: u32 = 0x55AF;
    pub const DEFAULT_DURATION: u32 = 0x23E383;
    pub const NAME: u32 = 0x536E;
    pub const LANGUAGE: u32 = 0x22B59C;
    pub const CODEC_ID: u32 = 0x86;
    pub const CODEC_PRIVATE: u32 = 0x63A2;
    pub const CODEC_DELAY: u32 = 0x56AA;
    pub const SEEK_PRE_ROLL: u32 = 0x56BB;
    pub const TRACK_TIMESTAMP_SCALE: u32 = 0x23314F;
    pub const VIDEO: u32 = 0xE0;
    pub const AUDIO: u32 = 0xE1;
    pub const PIXEL_WIDTH: u32 = 0xB0;
    pub const PIXEL_HEIGHT: u32 = 0xBA;
    pub const PIXEL_CROP_BOTTOM: u32 = 0x54AA;
    pub const PIXEL_CROP_TOP: u32 = 0x54BB;
    pub const PIXEL_CROP_LEFT: u32 = 0x54CC;
    pub const PIXEL_CROP_RIGHT: u32 = 0x54DD;
    pub const DISPLAY_WIDTH: u32 = 0x54B0;
    pub const DISPLAY_HEIGHT: u32 = 0x54BA;
    pub const DISPLAY_UNIT: u32 = 0x54B2;
    pub const FLAG_INTERLACED: u32 = 0x9A;
    pub const FIELD_ORDER: u32 = 0x9D;
    pub const COLOUR: u32 = 0x55B0;
    pub const MATRIX_COEFFICIENTS: u32 = 0x55B1;
    pub const CHROMA_SITING_HORZ: u32 = 0x55B7;
    pub const CHROMA_SITING_VERT: u32 = 0x55B8;
    pub const RANGE: u32 = 0x55B9;
    pub const TRANSFER_CHARACTERISTICS: u32 = 0x55BA;
    pub const PRIMARIES: u32 = 0x55BB;
    pub const MAX_CLL: u32 = 0x55BC;
    pub const MAX_FALL: u32 = 0x55BD;
    pub const MASTERING_METADATA: u32 = 0x55D0;
    pub const PROJECTION: u32 = 0x7670;
    pub const PROJECTION_TYPE: u32 = 0x7671;
    pub const PROJECTION_POSE_YAW: u32 = 0x7673;
    pub const PROJECTION_POSE_PITCH: u32 = 0x7674;
    pub const PROJECTION_POSE_ROLL: u32 = 0x7675;
    pub const SAMPLING_FREQUENCY: u32 = 0xB5;
    pub const OUTPUT_SAMPLING_FREQUENCY: u32 = 0x78B5;
    pub const CHANNELS: u32 = 0x9F;
    pub const BIT_DEPTH: u32 = 0x6264;
    pub const CONTENT_ENCODINGS: u32 = 0x6D80;
    pub const CONTENT_ENCODING: u32 = 0x6240;
    pub const CONTENT_ENCODING_ORDER: u32 = 0x5031;
    pub const CONTENT_ENCODING_SCOPE: u32 = 0x5032;
    pub const CONTENT_ENCODING_TYPE: u32 = 0x5033;
    pub const CONTENT_COMPRESSION: u32 = 0x5034;
    pub const CONTENT_COMP_ALGO: u32 = 0x4254;
    pub const CONTENT_COMP_SETTINGS: u32 = 0x4255;
    pub const BLOCK_ADDITION_MAPPING: u32 = 0x41E4;
    pub const BLOCK_ADD_ID_VALUE: u32 = 0x41F0;
    pub const BLOCK_ADD_ID_TYPE: u32 = 0x41E7;
    pub const BLOCK_ADD_ID_EXTRA_DATA: u32 = 0x41ED;
    pub const CLUSTER: u32 = 0x1F43B675;
    pub const TIMESTAMP: u32 = 0xE7;
    pub const SIMPLE_BLOCK: u32 = 0xA3;
    pub const BLOCK_GROUP: u32 = 0xA0;
    pub const BLOCK: u32 = 0xA1;
    pub const BLOCK_DURATION: u32 = 0x9B;
    pub const REFERENCE_BLOCK: u32 = 0xFB;
    pub const DISCARD_PADDING: u32 = 0x75A2;
    pub const BLOCK_ADDITIONS: u32 = 0x75A1;
    pub const BLOCK_MORE: u32 = 0xA6;
    pub const BLOCK_ADD_ID: u32 = 0xEE;
    pub const BLOCK_ADDITIONAL: u32 = 0xA5;
    pub const CUES: u32 = 0x1C53BB6B;
    pub const CUE_POINT: u32 = 0xBB;
    pub const CUE_TIME: u32 = 0xB3;
    pub const CUE_TRACK_POSITIONS: u32 = 0xB7;
    pub const CUE_TRACK: u32 = 0xF7;
    pub const CUE_CLUSTER_POSITION: u32 = 0xF1;
    pub const CHAPTERS: u32 = 0x1043A770;
    pub const EDITION_ENTRY: u32 = 0x45B9;
    pub const CHAPTER_ATOM: u32 = 0xB6;
    pub const CHAPTER_UID: u32 = 0x73C4;
    pub const CHAPTER_TIME_START: u32 = 0x91;
    pub const CHAPTER_TIME_END: u32 = 0x92;
    pub const CHAPTER_DISPLAY: u32 = 0x80;
    pub const CHAP_STRING: u32 = 0x85;
    pub const ATTACHMENTS: u32 = 0x1941A469;
    pub const ATTACHED_FILE: u32 = 0x61A7;
    pub const FILE_NAME: u32 = 0x466E;
    pub const FILE_MEDIA_TYPE: u32 = 0x4660;
    pub const FILE_DATA: u32 = 0x465C;
    pub const TAGS: u32 = 0x1254C367;
    pub const POSITION: u32 = 0xA7;
    pub const PREV_SIZE: u32 = 0xAB;
    pub const SILENT_TRACKS: u32 = 0x5854;
    pub const VOID: u32 = 0xEC;
    pub const CRC32: u32 = 0xBF;
}

const CLUSTER_ID: [u8; 4] = id::CLUSTER.to_be_bytes();

/// Level-1 elements: an unknown-size Cluster ends where one of these starts.
fn is_level1(i: u32) -> bool {
    matches!(
        i,
        id::CLUSTER
            | id::CUES
            | id::TAGS
            | id::CHAPTERS
            | id::ATTACHMENTS
            | id::SEEK_HEAD
            | id::INFO
            | id::TRACKS
    )
}

/// Bytes of the EBML header we accept (DocType and friends; real ones are ~40 bytes).
const MAX_EBML_HEADER: u64 = 4096;
/// Largest Cues element read on the first seek (1M entries of ~32 bytes; the entry count limit applies too).
const MAX_CUES_BYTES: u64 = 64 << 20;
/// Cue'd Clusters searched for a keyframe when the cue a seek landed on was wrong.
const CUE_PROBES: usize = 8;
/// SeekHead entries followed (chained SeekHeads included).
const MAX_SEEK_HEADS: usize = 8;
/// Files joined to the first one that seeks look into.
const MAX_JOINED: usize = 64;

/// Sniffs the EBML magic and a matroska/webm DocType in the first bytes.
pub fn probe(head: &[u8], _total: Option<u64>) -> bool {
    if !head.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) {
        return false;
    }
    let window = &head[..head.len().min(MAX_EBML_HEADER as usize)];
    window.windows(8).any(|w| w == b"matroska") || window.windows(4).any(|w| w == b"webm")
}

pub fn open(ctx: &mut Ctx) -> Result<Box<dyn Demuxer>> {
    Ok(Box::new(Mkv::open(ctx)?))
}

#[derive(Clone, Debug)]
enum Encoding {
    HeaderStrip(Vec<u8>),
    Zlib,
}

#[derive(Clone, Debug, Default)]
struct VideoHdr {
    width: u64,
    height: u64,
    display_width: Option<u64>,
    display_height: Option<u64>,
    display_unit: u64,
    interlaced: Option<u64>,
    field_order: Option<u64>,
    primaries: Option<u64>,
    transfer: Option<u64>,
    matrix: Option<u64>,
    range: Option<u64>,
    siting_h: Option<u64>,
    siting_v: Option<u64>,
    max_cll: Option<u64>,
    max_fall: Option<u64>,
    /// R x,y, G x,y, B x,y, white x,y, luminance max, min.
    mastering: [Option<f64>; 10],
    cropped: bool,
    projection: u64,
    yaw_or_pitch: bool,
    roll: Option<f64>,
}

/// Where a seek lands: the first keyframe of the seek track from the cluster at `cluster` on whose block data is
/// at or after `key_pos` (0 = any) and whose time, in that cluster, is at or after `cue` (the cue it came from).
#[derive(Clone, Copy, Debug)]
struct Landing {
    cluster: u64,
    key_pos: u64,
    cue: Option<i64>,
    /// The time of the file's first keyframe when that is where it lands, in the first Cluster.
    lead_in: Option<i64>,
}

/// A seek that landed on a cue, until the cue has proved right: its Cluster is one and a keyframe comes out.
/// Nothing is read to check it at the seek; only when what the walk meets says otherwise does
/// [`Mkv::reland`] look for a better place.
#[derive(Clone, Copy, Debug)]
struct CueCheck {
    req: SeekRequest,
    ti: usize,
    cluster: u64,
    time: i64,
    failed: bool,
}

/// Packet flag between the walk and [`Mkv::deliver`] only: one of several frames of its block.
const LACED: u32 = 1 << 31;

/// The state of [`Mkv::walk_keys`].
struct KeyWalk {
    cluster: Option<WalkCluster>,
    /// Where a search for the next Cluster starts: just inside the last element that made sense (see
    /// [`Mkv::anchor`]).
    anchor: u64,
    /// The element before was of no known kind.
    stray: bool,
    /// The block before was of no declared track.
    foreign: bool,
    /// The end of the Segment it started in.
    segment_end: Option<u64>,
}

/// How [`Mkv::walk_keys`] ended.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Walked {
    /// By the caller's word.
    Stopped,
    /// At the cap.
    Capped,
    End,
    /// At another file joined to this one: its Segment's data and end.
    Joined(u64, Option<u64>),
}

/// Another file joined to this one, as far as seeks have learned it.
#[derive(Default)]
struct Joined {
    /// Its Segment's data and end.
    data: u64,
    end: Option<u64>,
    /// Its Clusters from the first on, in file order: (Timestamp, position).
    clusters: Vec<(i64, u64)>,
    /// The level-1 element that `clusters` goes on at, None at the end.
    hop: Option<u64>,
    /// Just inside the last Cluster's header: where a search for the next one starts.
    anchor: u64,
    cues_pos: Option<u64>,
    /// Its Cues (see [`Mkv::cues`]), None until loaded.
    cues: Option<Vec<(u64, i64, u64)>>,
}

/// The seek track's keyframes around a target, and their times: the last one at or before it and the first one after
/// it.
#[derive(Clone, Copy, Default)]
struct Around {
    last: Option<(Landing, i64)>,
    next: Option<(Landing, i64)>,
}

#[derive(Clone, Copy)]
struct WalkCluster {
    pos: u64,
    end: Option<u64>,
    ts: i64,
}

impl KeyWalk {
    /// An element that made sense, its data at `data`.
    fn sensible(&mut self, data: u64) {
        self.anchor = data;
        self.stray = false;
        self.foreign = false;
    }
}

/// What [`Mkv::search_cues`] came to.
enum Search {
    Found(Landing),
    /// Clusters, but no keyframe.
    NoKey,
    /// The cues point at no Cluster.
    NoCluster,
}

/// What the cluster walk needs of a track.
#[derive(Clone, Debug)]
struct MkvTrack {
    number: u64,
    kind: Kind,
    codec_id: String,
    codec_private: Vec<u8>,
    default_duration_ns: Option<u64>,
    codec_delay_ns: u64,
    seek_preroll_ns: u64,
    sample_rate: f64,
    out_sample_rate: f64,
    channels: u64,
    bit_depth: Option<u64>,
    video: Option<VideoHdr>,
    /// Frame-scope encodings in decoding order (highest ContentEncodingOrder first).
    encodings: Vec<Encoding>,
    dovi: Vec<u8>,
    /// BlockAddIDs mapped to ITU-T T.35 metadata (BlockAddIDType 4).
    t35_ids: Vec<u64>,
    vorbis: Option<codec::VorbisDur>,
    /// CodecDelay in ticks (rounded half up); set once open has read Info.
    delay_ticks: i64,
    /// CodecDelay in samples (skip_samples of the first packet).
    delay_samples: u32,
    flags: (bool, bool, bool, bool, bool, bool), // default, forced, hearing, visual, original, commentary
    name: Option<String>,
    language: Option<String>,
}

impl MkvTrack {
    /// The decoded sample rate, in which FFmpeg counts delays and padding: OutputSamplingFrequency (HE-AAC), else
    /// SamplingFrequency; Opus always decodes at 48 kHz.
    fn output_rate(&self) -> f64 {
        if self.codec_id == "A_OPUS" {
            48000.0
        } else if self.out_sample_rate.is_finite() && self.out_sample_rate > 0.0 {
            self.out_sample_rate
        } else {
            self.sample_rate
        }
    }
}

#[derive(Clone, Debug)]
struct AttachmentRec {
    name: String,
    mime: String,
    data_pos: u64,
    data_len: u64,
}

/// A block whose laces are being handed out.
#[derive(Debug)]
struct Lace {
    ti: usize,
    sizes: Vec<u64>,
    idx: usize,
    block_end: u64,
    pos: u64,
    block_ts: i64,
    key: bool,
    block_dur: Option<i64>,
    next_pts: i64,
}

#[derive(Default)]
struct GroupExtras {
    duration: Option<i64>,
    has_reference: bool,
    discard_padding_ns: i64,
    /// The first BlockAdditions: (BlockAddID, BlockAdditional) of each BlockMore.
    additions: Option<Vec<(u64, Vec<u8>)>>,
}

pub struct Mkv {
    format: FormatInfo,
    infos: Vec<TrackInfo>,
    chapters: Vec<ChapterInfo>,
    tracks: Vec<MkvTrack>,
    attachments: Vec<AttachmentRec>,
    timestamp_scale: u64,
    segment_data: u64,
    segment_end: Option<u64>,
    first_cluster: Option<u64>,
    cues_pos: Option<u64>,
    /// Per track number: (time, cluster position), sorted. None until loaded.
    cues: Option<Vec<(u64, i64, u64)>>,
    /// The files joined to this one that playback or a seek has come to, in order.
    joined: Vec<Joined>,
    /// The end of this file's own Segment (`segment_end` follows playback into joined files).
    own_end: Option<u64>,
    /// Cluster scan: (track index, first keyframe ts, cluster position).
    scanned: Option<Vec<(u32, i64, u64)>>,
    // Walk state.
    in_cluster: bool,
    cluster_end: Option<u64>,
    cluster_ts: i64,
    lace: Option<Lace>,
    spare_sizes: Vec<u64>,
    out: VecDeque<Packet>,
    discard: Vec<bool>,
    first_packet: Vec<bool>,
    skip_to_key: Option<usize>,
    /// Block data position the awaited keyframe must be at or after (0 = any).
    skip_pos: u64,
    /// (cluster position, time): the seek track's blocks of that cluster before the cued time are dropped, so the
    /// landing is the cued block.
    skip_cue: Option<(u64, i64)>,
    /// A seek to the file's first keyframe: audio from this time on passes before it.
    lead_in: Option<i64>,
    cue_check: Option<CueCheck>,
    /// SEEK_ANY: audio and video blocks before this are dropped until the first one at or after it.
    skip_ts: Option<i64>,
    /// Per track, after a seek: a TrueHD/MLP track waits for its first major sync (see [`MlpWait`]).
    mlp_wait: Vec<Option<MlpWait>>,
    elem_start: u64,
    /// Where a resync searches from: just inside the last element that made sense. Bytes missing at that element's
    /// end make it swallow what follows, and the next Cluster's header with it, so the search has to cover it.
    anchor: u64,
    /// The element before was of no known kind: a second one in a row is damage.
    stray: bool,
    last_good: u64,
    resync: bool,
    resync_from: u64,
    dead: bool,
}

fn ns_ticks_half_up(ns: u64, scale: u64) -> i64 {
    ((ns as i128 * 2 + scale as i128).div_euclid(2 * scale as i128)).min(i64::MAX as i128) as i64
}

fn gcd(a: u64, b: u64) -> u64 {
    if b == 0 { a } else { gcd(b, a % b) }
}

/// The fraction nearest to num / den (den > 0) with neither term above `max`, by continued fraction.
pub(super) fn nearest_ratio(num: u64, den: u64, max: u64) -> (u64, u64) {
    // Two successive convergents p / q; the first is infinity.
    let ((mut p0, mut q0), (mut p, mut q)) = ((0, 1), (1, 0));
    let (mut n, mut d) = (num, den);
    while d != 0 {
        let a = n / d;
        // The largest coefficient that keeps both terms within max.
        let room = |last: u64, before: u64| (max - before).checked_div(last).unwrap_or(u64::MAX);
        let fit = room(p, p0).min(room(q, q0));
        if a > fit {
            // The last convergent, or the fraction between the two that still fits when that is nearer.
            let (ps, qs) = (fit * p + p0, fit * q + q0);
            let off = |p: u64, q: u64| (p as u128 * den as u128).abs_diff(num as u128 * q as u128);
            let nearer = q == 0 || off(ps, qs) * (q as u128) < off(p, q) * qs as u128;
            return if nearer { (ps, qs) } else { (p, q) };
        }
        (p0, q0, p, q) = (p, q, a * p + p0, a * q + q0);
        (n, d) = (d, n % d);
    }
    (p, q)
}

fn opt_u8(v: Option<u64>) -> u8 {
    v.filter(|&x| x < 255).map_or(UNSET, |x| x as u8)
}

impl Mkv {
    fn open(ctx: &mut Ctx) -> Result<Self> {
        let r = &mut ctx.reader;
        let h = ebml::read_header(r)?.ok_or(Error::Data)?;
        if h.id != id::EBML || h.size > MAX_EBML_HEADER {
            return Err(Error::Data);
        }
        let body = r.read_vec(h.size as usize).map_err(eof_is_data)?;
        let mut doc_type = String::from("matroska");
        for c in ebml::children(&body) {
            let (cid, b) = c?;
            match cid {
                id::DOC_TYPE => doc_type = ebml::string(b),
                id::EBML_MAX_SIZE_LENGTH if ebml::uint(b) > 8 => return Err(Error::Unsupported),
                id::EBML_MAX_ID_LENGTH if ebml::uint(b) > 4 => return Err(Error::Unsupported),
                _ => {}
            }
        }
        if doc_type != "matroska" && doc_type != "webm" {
            return Err(Error::Data);
        }
        // Anything (Void, a second EBML header's padding) until the Segment.
        let seg = loop {
            let s = ebml::read_header(r)?.ok_or(Error::Data)?;
            if s.id == id::SEGMENT {
                break s;
            }
            match s.end() {
                Some(e) => r.seek(e)?,
                None => return Err(Error::Data),
            }
        };
        let mut m = Mkv {
            format: FormatInfo {
                format: FORMAT_MATROSKA,
                name: c"matroska,webm",
                duration: None,
                title: None,
                flags: if seg.size == UNKNOWN_SIZE {
                    FMT_LIVE
                } else {
                    0
                },
            },
            infos: Vec::new(),
            chapters: Vec::new(),
            tracks: Vec::new(),
            attachments: Vec::new(),
            timestamp_scale: 1_000_000,
            segment_data: seg.data,
            segment_end: seg.end(),
            first_cluster: None,
            cues_pos: None,
            cues: None,
            joined: Vec::new(),
            own_end: seg.end(),
            scanned: None,
            in_cluster: false,
            cluster_end: None,
            cluster_ts: 0,
            lace: None,
            spare_sizes: Vec::new(),
            out: VecDeque::new(),
            discard: Vec::new(),
            first_packet: Vec::new(),
            skip_to_key: None,
            skip_pos: 0,
            skip_cue: None,
            lead_in: None,
            cue_check: None,
            skip_ts: None,
            mlp_wait: Vec::new(),
            elem_start: 0,
            anchor: 0,
            stray: false,
            last_good: 0,
            resync: false,
            resync_from: 0,
            dead: false,
        };
        let mut budget = ctx.limits.max_header_bytes as u64;
        let mut seek_head: Vec<(u32, u64)> = Vec::new();
        let mut seen: Vec<u32> = Vec::new();
        let mut duration_ticks: Option<f64> = None;
        loop {
            let r = &mut ctx.reader;
            let here = r.pos();
            if m.segment_end.is_some_and(|e| here >= e)
                && !(m.goes_on(r) && m.segment_end.is_none())
            {
                break;
            }
            let Some(e) = ebml::read_header(r)? else {
                break;
            };
            if e.id == id::CLUSTER {
                m.first_cluster = Some(here);
                m.anchor = here;
                r.seek(here)?;
                break;
            }
            let Some(end) = e.end() else {
                return Err(Error::Data);
            };
            m.level1(
                ctx,
                here,
                &e,
                &mut budget,
                &mut seek_head,
                &mut duration_ticks,
            )?;
            seen.push(e.id);
            ctx.reader.seek(end)?;
        }
        // SeekHead targets after the clusters, seekable sources only: Info, Tracks, Chapters and Attachments (Cues
        // stay lazy).
        if ctx.reader.seekable() {
            let back = ctx.reader.pos();
            let mut followed = 0;
            let mut i = 0;
            while i < seek_head.len() {
                let (target, rel) = seek_head[i];
                i += 1;
                if target == id::CUES {
                    m.cues_pos.get_or_insert(m.segment_data.saturating_add(rel));
                    continue;
                }
                if seen.contains(&target)
                    || !matches!(
                        target,
                        id::INFO | id::TRACKS | id::CHAPTERS | id::ATTACHMENTS | id::SEEK_HEAD
                    )
                {
                    continue;
                }
                followed += 1;
                if followed > MAX_SEEK_HEADS {
                    break;
                }
                let Some(pos) = m.segment_data.checked_add(rel) else {
                    continue;
                };
                if m.segment_end.is_some_and(|e| pos >= e)
                    || ctx.reader.size().is_some_and(|s| pos >= s)
                {
                    continue;
                }
                ctx.reader.seek(pos)?;
                let e = match ebml::read_header(&mut ctx.reader) {
                    Ok(Some(e)) if e.id == target && e.size != UNKNOWN_SIZE => e,
                    Ok(_) | Err(Error::Data) => continue,
                    Err(err) => return Err(err),
                };
                match m.level1(
                    ctx,
                    pos,
                    &e,
                    &mut budget,
                    &mut seek_head,
                    &mut duration_ticks,
                ) {
                    Ok(()) => seen.push(target),
                    // A broken element after the clusters is not worth failing open over.
                    Err(Error::Data | Error::Eof) => {}
                    Err(err) => return Err(err),
                }
            }
            ctx.reader.seek(back)?;
        }
        // Nothing to play without tracks. Info or Tracks after the clusters that could not be read (a forward-only
        // source, a wrong SeekHead) leave the timestamps or everything unknown: both are left to libavformat.
        let listed = |target: u32| seek_head.iter().any(|s| s.0 == target);
        if m.tracks.is_empty() || (!seen.contains(&id::INFO) && listed(id::INFO)) {
            return Err(Error::Unsupported);
        }
        // Only now is TimestampScale known for certain: Info may follow Tracks.
        for t in &mut m.tracks {
            t.delay_ticks = ns_ticks_half_up(t.codec_delay_ns, m.timestamp_scale);
        }
        if let Some(d) = duration_ticks.filter(|d| d.is_finite() && *d > 0.0) {
            let us = d * m.timestamp_scale as f64 / 1000.0;
            if us < 9.2e18 {
                m.format.duration = Some(us.round() as i64);
            }
        }
        if m.cues_pos.is_some() {
            m.format.flags |= FMT_INDEX;
        }
        if ctx.limits.eager_index && ctx.reader.seekable() && m.cues_pos.is_some() {
            let back = ctx.reader.pos();
            m.load_cues(ctx)?;
            ctx.reader.seek(back)?;
        }
        m.build_infos()?;
        let n = m.infos.len();
        m.discard = vec![false; n];
        m.first_packet = vec![true; n];
        m.last_good = ctx.reader.pos();
        Ok(m)
    }

    /// One level-1 element before the clusters (or a SeekHead target). Reader at its data.
    fn level1(
        &mut self,
        ctx: &mut Ctx,
        start: u64,
        e: &Header,
        budget: &mut u64,
        seek_head: &mut Vec<(u32, u64)>,
        duration: &mut Option<f64>,
    ) -> Result<()> {
        match e.id {
            id::SEEK_HEAD | id::INFO | id::TRACKS | id::CHAPTERS => {
                if e.size > *budget {
                    return Err(Error::Limit);
                }
                *budget -= e.size;
                let b = ctx.reader.read_vec(e.size as usize).map_err(eof_is_data)?;
                match e.id {
                    id::SEEK_HEAD => parse_seek_head(&b, seek_head)?,
                    id::INFO => self.parse_info(&b, duration)?,
                    id::TRACKS if self.tracks.is_empty() => self.parse_tracks(&b)?,
                    id::CHAPTERS if self.chapters.is_empty() => self.parse_chapters(&b)?,
                    _ => {}
                }
            }
            id::ATTACHMENTS if self.attachments.is_empty() => self.parse_attachments(ctx, e)?,
            id::CUES => {
                self.cues_pos.get_or_insert(start);
            }
            _ => {}
        }
        Ok(())
    }

    fn parse_info(&mut self, b: &[u8], duration: &mut Option<f64>) -> Result<()> {
        for c in ebml::children(b) {
            let (cid, v) = c?;
            match cid {
                id::TIMESTAMP_SCALE => {
                    // 0 is outside the element's range: the default, as for an empty one.
                    self.timestamp_scale = match ebml::uint(v) {
                        0 => 1_000_000,
                        n => n.min(1_000_000_000_000),
                    }
                }
                id::DURATION => *duration = Some(ebml::float(v)),
                id::TITLE => self.format.title = CString::new(ebml::string(v)).ok(),
                _ => {}
            }
        }
        Ok(())
    }

    fn parse_tracks(&mut self, b: &[u8]) -> Result<()> {
        for c in ebml::children(b) {
            let (cid, v) = c?;
            if cid == id::TRACK_ENTRY {
                let Some(t) = parse_track(v)? else {
                    continue;
                };
                // Track numbers are unique; a duplicate's blocks would be ambiguous.
                if t.number == 0 || self.tracks.iter().any(|x| x.number == t.number) {
                    return Err(Error::Data);
                }
                self.tracks.push(t);
            }
        }
        Ok(())
    }

    fn parse_chapters(&mut self, b: &[u8]) -> Result<()> {
        // First edition only (FFmpeg gives the chapters of every edition).
        let Some(ed) =
            ebml::children(b).find_map(|c| c.ok().filter(|(i, _)| *i == id::EDITION_ENTRY))
        else {
            return Ok(());
        };
        for c in ebml::children(ed.1) {
            let (cid, a) = c?;
            if cid != id::CHAPTER_ATOM {
                continue;
            }
            let mut ch = ChapterInfo {
                start_ns: 0,
                end_ns: NOPTS,
                uid: 0,
                title: None,
            };
            for f in ebml::children(a) {
                let (fid, v) = f?;
                match fid {
                    id::CHAPTER_UID => ch.uid = ebml::uint(v),
                    id::CHAPTER_TIME_START => {
                        ch.start_ns = ebml::uint(v).min(i64::MAX as u64) as i64
                    }
                    id::CHAPTER_TIME_END => ch.end_ns = ebml::uint(v).min(i64::MAX as u64) as i64,
                    id::CHAPTER_DISPLAY if ch.title.is_none() => {
                        for g in ebml::children(v) {
                            let (gid, s) = g?;
                            if gid == id::CHAP_STRING && ch.title.is_none() {
                                ch.title = CString::new(ebml::string(s)).ok();
                            }
                        }
                    }
                    _ => {}
                }
            }
            self.chapters.push(ch);
        }
        Ok(())
    }

    /// Walks AttachedFile children in order, keeping FileData's position only (never read here).
    fn parse_attachments(&mut self, ctx: &mut Ctx, e: &Header) -> Result<()> {
        let r = &mut ctx.reader;
        let end = e.end().ok_or(Error::Data)?;
        while r.pos() < end {
            let af = ebml::read_header(r)?.ok_or(Error::Data)?;
            let af_end = af.end().filter(|&x| x <= end).ok_or(Error::Data)?;
            if af.id != id::ATTACHED_FILE {
                r.seek(af_end)?;
                continue;
            }
            let mut a = AttachmentRec {
                name: String::new(),
                mime: String::new(),
                data_pos: 0,
                data_len: 0,
            };
            while r.pos() < af_end {
                let f = ebml::read_header(r)?.ok_or(Error::Data)?;
                let f_end = f.end().filter(|&x| x <= af_end).ok_or(Error::Data)?;
                match f.id {
                    id::FILE_NAME | id::FILE_MEDIA_TYPE if f.size <= 4096 => {
                        let s = ebml::string(&r.read_vec(f.size as usize).map_err(eof_is_data)?);
                        if f.id == id::FILE_NAME {
                            a.name = s;
                        } else {
                            a.mime = s;
                        }
                    }
                    id::FILE_DATA => {
                        a.data_pos = f.data;
                        a.data_len = f.size;
                    }
                    _ => {}
                }
                r.seek(f_end)?;
            }
            if !a.name.is_empty() && !a.mime.is_empty() && a.data_len > 0 {
                if self.attachments.len() >= 4096 {
                    return Err(Error::Limit);
                }
                self.attachments.push(a);
            }
        }
        Ok(())
    }

    fn build_infos(&mut self) -> Result<()> {
        let (mut num, mut den) = (self.timestamp_scale, 1_000_000_000u64);
        let g = gcd(num, den);
        num /= g;
        den /= g;
        let tb = (
            u32::try_from(num).map_err(|_| Error::Unsupported)?,
            u32::try_from(den).map_err(|_| Error::Unsupported)?,
        );
        for t in &self.tracks {
            let (codec, name) =
                codec::identify(&t.codec_id, &t.codec_private, t.bit_depth.unwrap_or(16));
            let mut info = TrackInfo::new(t.kind, name, tb);
            info.codec = codec;
            let (d, f, hi, vi, orig, com) = t.flags;
            info.disposition = (d as u32)
                | (orig as u32) << 2
                | (com as u32) << 3
                | (f as u32) << 6
                | (hi as u32) << 7
                | (vi as u32) << 8;
            // The legacy Language with the spec default "eng"; "und" gives no tag (LanguageBCP47 is ignored, as
            // FFmpeg).
            let lang = t.language.as_deref().unwrap_or("eng");
            if lang != "und" {
                for (i, ch) in lang
                    .bytes()
                    .filter(u8::is_ascii_graphic)
                    .take(3)
                    .enumerate()
                {
                    info.language[i] = ch;
                }
            }
            info.title = t.name.as_ref().and_then(|n| CString::new(n.as_str()).ok());
            info.extradata = codec::extradata(&t.codec_id, &t.codec_private);
            info.codec_tag = codec::codec_tag(&t.codec_id, &t.codec_private);
            info.ms_compat = t.codec_id == "V_MS/VFW/FOURCC";
            if !t.encodings.is_empty() {
                info.flags |= TRACK_ENCODED;
            }
            if t.kind == Kind::Audio {
                info.sample_rate = t.sample_rate.clamp(0.0, u32::MAX as f64) as u32;
                if t.out_sample_rate.is_finite() && t.out_sample_rate < 1e7 {
                    info.out_sample_rate = t.out_sample_rate.max(0.0) as u32;
                }
                if t.codec_id == "A_FLAC" {
                    info.flac_mask = codec::flac_channel_mask(&t.codec_private);
                }
                info.channels = t.channels.min(u32::MAX as u64) as u32;
                info.bits_per_coded_sample = t.bit_depth.unwrap_or(0).min(u32::MAX as u64) as u32;
                if t.codec_id == "A_MS/ACM"
                    && let Some(b) = t.codec_private.get(12..16)
                {
                    info.block_align = u16::from_le_bytes([b[0], b[1]]) as u32;
                    info.bits_per_coded_sample = u16::from_le_bytes([b[2], b[3]]) as u32;
                }
                info.frame_size = codec::fixed_frame_size(&t.codec_id, &t.codec_private);
                info.initial_padding = t.delay_samples;
                info.seek_preroll = ns_to_samples(t.seek_preroll_ns, t.output_rate());
            }
            if let Some(v) = &t.video {
                info.width = v.width.min(u32::MAX as u64) as u32;
                info.height = v.height.min(u32::MAX as u64) as u32;
                info.rotation = rotation(v);
            }
            if t.codec_id == "S_VOBSUB"
                && let Some((w, h)) = codec::vobsub_size(&t.codec_private)
            {
                (info.width, info.height) = (w, h);
            }
            self.infos.push(info);
        }
        for a in &self.attachments {
            // Image attachments become cover-art video streams and fonts get a codec name, by MIME type
            // (measured with ffprobe 9.0.2; anything else is a plain attachment).
            let image = match a.mime.as_str() {
                "image/jpeg" => Some((codec::MJPEG, c"mjpeg")),
                "image/png" => Some((codec::PNG, c"png")),
                "image/gif" => Some((0, c"gif")),
                "image/tiff" => Some((0, c"tiff")),
                _ => None,
            };
            let mut info = match image {
                Some((codec, name)) => {
                    let mut i = TrackInfo::new(Kind::Video, name, (1, 90000));
                    i.codec = codec;
                    i.flags = TRACK_ATTACHED_PIC;
                    i.disposition = 0x400;
                    i
                }
                None => {
                    let name = match a.mime.as_str() {
                        "application/x-truetype-font"
                        | "application/x-font"
                        | "application/x-font-ttf"
                        | "application/x-font-otf"
                        | "application/x-font-opentype" => c"ttf",
                        "application/vnd.ms-opentype" => c"otf",
                        _ => c"",
                    };
                    let mut i = TrackInfo::new(Kind::Attachment, name, (1, 90000));
                    i.codec = codec::ATTACHMENT;
                    i
                }
            };
            info.file_name = CString::new(a.name.as_str()).ok();
            info.mime_type = CString::new(a.mime.as_str()).ok();
            info.attachment_size = a.data_len;
            self.infos.push(info);
        }
        Ok(())
    }

    fn track_of(&self, number: u64) -> Option<usize> {
        self.tracks.iter().position(|t| t.number == number)
    }

    // ---- Cluster walk ----

    /// Whether the file goes on past the end of its Segment, the reader's position: the Segment's size was too small
    /// (the current Cluster runs on, or another level-1 element follows), or another file is joined to it.
    fn goes_on(&mut self, r: &mut Reader) -> bool {
        if r.size().is_some_and(|s| r.pos() >= s) {
            return false;
        }
        let next = match r.peek(12).map(ebml::parse_header) {
            Ok(Ok(Some((next, ..)))) => next,
            _ => return false,
        };
        let same_segment = self.cluster_end.is_some() || is_level1(next);
        if same_segment {
            self.segment_end = None;
        }
        same_segment || matches!(next, id::EBML | id::SEGMENT)
    }

    /// One element at the walk position. False at the end of the segment / source.
    fn step(&mut self, ctx: &mut Ctx) -> Result<bool> {
        let r = &mut ctx.reader;
        let here = r.pos();
        if self.cluster_end.is_some_and(|end| here >= end) {
            self.in_cluster = false;
            self.cluster_end = None;
        }
        if self.segment_end.is_some_and(|e| here >= e) && !self.goes_on(r) {
            return Ok(false);
        }
        self.elem_start = here;
        let e = match ebml::read_header(r) {
            Ok(Some(e)) => e,
            Ok(None) => return Ok(false),
            Err(e) => {
                // A Cluster whose size can't be read: the resync mustn't come back to it.
                if e == Error::Data && r.peek(4)? == CLUSTER_ID {
                    self.anchor = here + 1;
                }
                return Err(e);
            }
        };
        if e.id != id::CLUSTER
            && let Some(c) = self.cue_check.as_mut().filter(|c| c.cluster == here)
        {
            c.failed = true;
            return Ok(true);
        }
        // More than the source holds: the file is cut off here, or this is no element at all but payload read as
        // one, because bytes are missing before it. Only another Cluster ahead tells them apart.
        if e.id != id::CLUSTER
            && let (Some(end), Some(size)) = (e.end(), r.size())
            && end > size
        {
            return self.cut_off(ctx);
        }
        if self.in_cluster
            && e.id != id::CLUSTER
            && let (Some(ce), Some(ee)) = (self.cluster_end, e.end())
            && ee > ce
        {
            return Err(Error::Data);
        }
        let mut known = true;
        match e.id {
            id::CLUSTER => {
                self.in_cluster = true;
                self.cluster_end = e.end();
                self.cluster_ts = 0;
                // A cue's time holds in its own cluster only: a wrong one costs no more than that cluster.
                self.skip_cue = self.skip_cue.filter(|c| c.0 == here);
                self.last_good = here;
                if e.size == UNKNOWN_SIZE {
                    self.format.flags |= FMT_LIVE;
                }
            }
            // Another Matroska file joined to this one, whose Cluster (if any) had no size: read on.
            id::EBML if self.cluster_end.is_none() && e.size <= MAX_EBML_HEADER => {
                self.in_cluster = false;
                r.skip(e.size)?;
            }
            id::SEGMENT if !self.in_cluster => {
                self.segment_end = e.end();
                self.note_joined(e.data, e.end());
            }
            id::TIMESTAMP if self.in_cluster => {
                if e.size > 8 {
                    return Err(Error::Data);
                }
                let v = ebml::uint(&r.read_vec(e.size as usize)?);
                if v > 1 << 53 {
                    return Err(Error::Data);
                }
                self.cluster_ts = v as i64;
            }
            id::SIMPLE_BLOCK | id::BLOCK_GROUP if self.in_cluster => {
                if e.size == UNKNOWN_SIZE {
                    return Err(Error::Data);
                }
                let of_a_track = if e.id == id::SIMPLE_BLOCK {
                    self.begin_block(ctx, &e, true)?
                } else {
                    self.read_group(ctx, &e)?;
                    true
                };
                if !of_a_track {
                    // Skipped: a track this file does not declare, or damage. Not a place to search from.
                    return Ok(true);
                }
            }
            // A Cluster's children outside of one.
            id::TIMESTAMP | id::SIMPLE_BLOCK | id::BLOCK_GROUP => return Err(Error::Data),
            i if is_level1(i) => {
                // Ends an unknown-size cluster; Cues/Tags/... after the clusters are skipped.
                self.in_cluster = false;
                self.cluster_end = None;
                match e.end() {
                    Some(end) => r.seek(end)?,
                    None => return Ok(false),
                }
            }
            i => {
                known = matches!(
                    i,
                    id::VOID
                        | id::CRC32
                        | id::EBML
                        | id::POSITION
                        | id::PREV_SIZE
                        | id::SILENT_TRACKS
                );
                if !known && self.stray {
                    return Err(Error::Data);
                }
                match e.end() {
                    Some(end) => r.seek(end)?,
                    None => return Err(Error::Data),
                }
            }
        }
        self.stray = !known;
        if known {
            self.anchor = e.data;
        }
        Ok(true)
    }

    /// The source ends inside the element at the walk position. False (the end of the stream) when no Cluster lies
    /// ahead, [`Error::Data`] when one does: the resync then starts there.
    fn cut_off(&mut self, ctx: &mut Ctx) -> Result<bool> {
        match self.find_cluster(ctx, self.anchor)? {
            Some(at) => {
                self.anchor = at;
                Err(Error::Data)
            }
            None => {
                if let Some(size) = ctx.reader.size().filter(|&s| s > ctx.reader.pos()) {
                    ctx.reader.seek(size)?;
                }
                Ok(false)
            }
        }
    }

    /// Parses a Block/SimpleBlock header (reader at its data) and starts handing out its laces. Unknown and
    /// discarded tracks are skipped without reading the payload. False = a track number the file does not declare.
    fn begin_block(&mut self, ctx: &mut Ctx, e: &Header, simple: bool) -> Result<bool> {
        let r = &mut ctx.reader;
        let block_end = e.data + e.size;
        let want = (e.size as usize).min(r.chunk());
        let hdr = r.peek(want)?;
        if hdr.len() < want {
            return Err(Error::Eof);
        }
        let (track_no, tl) = ebml::vint(hdr).ok_or(Error::Data)?;
        if hdr.len() < tl + 3 {
            return Err(Error::Data);
        }
        let rel = i16::from_be_bytes([hdr[tl], hdr[tl + 1]]) as i64;
        let flags = hdr[tl + 2];
        let Some(ti) = self.track_of(track_no) else {
            r.seek(block_end)?;
            return Ok(false);
        };
        if self.discard[ti] {
            r.stats.dropped += 1;
            r.seek(block_end)?;
            return Ok(true);
        }
        if let Some(t) = self.skip_ts
            && self.tracks[ti].kind != Kind::Subtitle
        {
            // SEEK_ANY (FFmpeg's measured rule): from the landing cluster, whole audio and video blocks whose
            // timestamp is before the target are dropped until the first one at or after it; then all pass.
            let ts = (self.cluster_ts + rel).saturating_sub(self.tracks[ti].delay_ticks);
            if ts < t {
                r.stats.dropped += 1;
                r.seek(block_end)?;
                return Ok(true);
            }
            self.skip_ts = None;
        }
        // One tick of tolerance for a cue time rounded differently than the block's.
        if let Some((_, t)) = self.skip_cue
            && self.skip_to_key == Some(ti)
            && self.cluster_ts + rel < t.saturating_sub(1)
        {
            r.stats.dropped += 1;
            r.seek(block_end)?;
            return Ok(true);
        }
        let mut sizes = std::mem::take(&mut self.spare_sizes);
        sizes.clear();
        let mut p = tl + 3;
        let lacing = (flags >> 1) & 3;
        if lacing == 0 {
            sizes.push(e.size - p as u64);
        } else {
            let count = *hdr.get(p).ok_or(Error::Data)? as usize + 1;
            p += 1;
            let mut first_ebml = 0u64;
            match lacing {
                1 => {
                    for _ in 0..count - 1 {
                        let mut s = 0u64;
                        loop {
                            let b = *hdr.get(p).ok_or(Error::Data)?;
                            p += 1;
                            s += b as u64;
                            if b != 255 {
                                break;
                            }
                        }
                        sizes.push(s);
                    }
                }
                3 => {
                    let (first, l) =
                        ebml::vint(hdr.get(p..).ok_or(Error::Data)?).ok_or(Error::Data)?;
                    p += l;
                    first_ebml = first;
                    sizes.push(first);
                    let mut prev = first as i64;
                    for _ in 1..count - 1 {
                        let (d, l) =
                            ebml::svint(hdr.get(p..).ok_or(Error::Data)?).ok_or(Error::Data)?;
                        p += l;
                        prev = prev.checked_add(d).filter(|&x| x >= 0).ok_or(Error::Data)?;
                        sizes.push(prev as u64);
                    }
                }
                _ => {}
            }
            let left = e.size.checked_sub(p as u64).ok_or(Error::Data)?;
            if lacing == 2 {
                if left % count as u64 != 0 {
                    return Err(Error::Data);
                }
                sizes.clear();
                sizes.resize(count, left / count as u64);
            } else {
                let used = sizes
                    .iter()
                    .try_fold(0u64, |a, &s| a.checked_add(s))
                    .ok_or(Error::Data)?;
                if lacing == 3 && count == 1 {
                    // One frame: FFmpeg's reading (measured with ffprobe): its size is what follows the coded
                    // size, minus that size; E_DATA when nothing is left.
                    sizes.clear();
                    let one = left
                        .checked_sub(first_ebml)
                        .filter(|&n| n > 0)
                        .ok_or(Error::Data)?;
                    sizes.push(one);
                } else {
                    sizes.push(left.checked_sub(used).ok_or(Error::Data)?);
                }
            }
        }
        r.skip(p as u64)?;
        if sizes
            .iter()
            .any(|&s| s > ctx.limits.max_packet_bytes as u64)
        {
            self.spare_sizes = sizes;
            r.seek(block_end)?;
            return Err(Error::Limit);
        }
        let t = &self.tracks[ti];
        let laces = sizes.len() as i128;
        let block_dur = if simple {
            t.default_duration_ns
                .map(|d| default_block_duration(d, laces, self.timestamp_scale))
        } else {
            None
        };
        let block_ts = self.cluster_ts + rel;
        self.lace = Some(Lace {
            ti,
            sizes,
            idx: 0,
            block_end,
            pos: e.data,
            block_ts,
            key: flags & 0x80 != 0,
            block_dur,
            next_pts: block_ts,
        });
        Ok(true)
    }

    /// The next lace of the current SimpleBlock, timed. None when the block is done, or for an empty frame.
    fn next_lace(&mut self, ctx: &mut Ctx) -> Result<Option<Packet>> {
        let Some(mut lace) = self.lace.take() else {
            return Ok(None);
        };
        if lace.idx >= lace.sizes.len() {
            let end = lace.block_end;
            self.spare_sizes = lace.sizes;
            ctx.reader.seek(end)?;
            self.last_good = end;
            return Ok(None);
        }
        let size = lace.sizes[lace.idx];
        let mem = match self.read_payload(ctx, lace.ti, size) {
            Ok(m) => m,
            Err(e) => {
                if e == Error::Limit {
                    // Skip the rest of the block; the walk continues after it.
                    ctx.reader.seek(lace.block_end)?;
                    self.last_good = lace.block_end;
                }
                self.spare_sizes = lace.sizes;
                return Err(e);
            }
        };
        if mem.is_none() {
            // An empty frame is no packet (FFmpeg drops it too).
            lace.idx += 1;
            self.lace = Some(lace);
            return Ok(None);
        }
        let mut p = Packet::new(lace.ti as u32);
        p.pos = lace.pos as i64;
        p.data = mem;
        if lace.key {
            p.flags |= PKT_KEY;
        }
        let n = lace.sizes.len();
        let i = lace.idx;
        if n > 1 {
            p.flags |= LACED;
        }
        let (pts, dur) =
            self.frame_time(&mut lace, i, n, p.data.as_ref().map_or(&[][..], Mem::data));
        self.finish(&mut p, pts, dur, i, n, 0);
        self.vfw_times(&mut p);
        lace.idx += 1;
        self.lace = Some(lace);
        Ok(Some(p))
    }

    /// (pts, duration) of lace i of n, before the codec delay shift.
    fn frame_time(&mut self, lace: &mut Lace, i: usize, n: usize, data: &[u8]) -> (i64, i64) {
        if let Some(d) = lace.block_dur {
            // Known block duration: frames split it on tick boundaries (FFmpeg's split, measured).
            let a = lace.block_ts + (d as i128 * i as i128 / n as i128) as i64;
            let b = lace.block_ts + (d as i128 * (i + 1) as i128 / n as i128) as i64;
            return (a, b - a);
        }
        // Unknown: the frame's own sample count, floored to ticks; the next frame starts where this one ends.
        let scale = self.timestamp_scale as i128;
        let t = &mut self.tracks[lace.ti];
        let samples: Option<u64> = if t.kind != Kind::Audio {
            None
        } else if t.codec_id == "A_OPUS" {
            codec::opus_samples(data).map(u64::from)
        } else if let Some(v) = t.vorbis.as_mut() {
            v.samples(data).map(u64::from)
        } else if t.codec_id.starts_with("A_PCM/") {
            // Clamped so header garbage can neither overflow nor reach zero (64-bit samples, 255 channels).
            let depth = t.bit_depth.unwrap_or(16).clamp(1, 64);
            let bytes = depth.div_ceil(8) * t.channels.clamp(1, 255);
            Some(data.len() as u64 / bytes)
        } else {
            codec::frame_samples(&t.codec_id, &t.codec_private, data).map(u64::from)
        };
        let rate = (t.sample_rate as i128).max(1);
        let d = samples.map_or(0, |s| {
            (s as i128 * 1_000_000_000 / rate)
                .div_euclid(scale)
                .min(1 << 40) as i64
        });
        // FFmpeg: a lace after one of unknown duration has no timestamp (TrueHD in a laced block: the second
        // frame's pts and dts are unset, measured with 9.1).
        let p = lace.next_pts;
        lace.next_pts = if d == 0 || p == NOPTS {
            NOPTS
        } else {
            p.saturating_add(d)
        };
        (p, d)
    }

    /// Matroska VFW (V_MS/VFW/FOURCC) video stores decode-order timestamps: FFmpeg hands the block timestamp out
    /// as dts and no pts. Its generic layer then gives MPEG-4 Part 2 B-VOPs (shown at once) pts = dts; this does
    /// the same, so the packets match av_read_frame's (measured with 9.1).
    fn vfw_times(&self, p: &mut Packet) {
        let t = &self.tracks[p.track as usize];
        if t.codec_id != "V_MS/VFW/FOURCC" {
            return;
        }
        p.dts = p.pts;
        let data = p.data.as_ref().map_or(&[][..], Mem::data);
        let mpeg4 =
            codec::identify(&t.codec_id, &t.codec_private, 0).0 == crate::codecpar::CODEC_MPEG4;
        if !(mpeg4 && p.dts != NOPTS && codec::mpeg4_first_vop_is_b(data)) {
            p.pts = NOPTS;
        }
    }

    /// Codec delay shift, dts, skip/discard samples.
    fn finish(
        &mut self,
        p: &mut Packet,
        pts: i64,
        dur: i64,
        i: usize,
        n: usize,
        discard_padding_ns: i64,
    ) {
        let ti = p.track as usize;
        let t = &self.tracks[ti];
        p.pts = if pts == NOPTS {
            NOPTS
        } else {
            pts.saturating_sub(t.delay_ticks)
        };
        p.duration = dur;
        // FFmpeg parses MP3 fully in Matroska: the packet duration is the frame's own sample count, rounded down
        // to ticks, whatever DefaultDuration or BlockDuration say (measured with 9.1).
        if t.codec_id == "A_MPEG/L3"
            && let Some(n) = codec::frame_samples(
                &t.codec_id,
                &t.codec_private,
                p.data.as_ref().map_or(&[][..], Mem::data),
            )
            && t.sample_rate > 0.0
        {
            let ns = n as f64 * 1e9 / t.sample_rate;
            p.duration = (ns / self.timestamp_scale.max(1) as f64).floor() as i64;
        }
        p.dts = if t.kind == Kind::Video { NOPTS } else { p.pts };
        if t.kind == Kind::Audio {
            if t.codec_delay_ns > 0 && self.first_packet[ti] {
                p.skip_samples = t.delay_samples;
            } else if discard_padding_ns < 0 && i == 0 {
                // Negative: samples to drop at the block's start.
                p.skip_samples = ns_to_samples(discard_padding_ns.unsigned_abs(), t.output_rate());
            }
            if discard_padding_ns > 0 && i + 1 == n {
                p.discard_padding = ns_to_samples(discard_padding_ns as u64, t.output_rate());
            }
        }
        self.first_packet[ti] = false;
    }

    /// Reads one frame payload into caller memory, undoing content encodings.
    fn read_payload(&mut self, ctx: &mut Ctx, ti: usize, size: u64) -> Result<Option<Mem>> {
        let encs = &self.tracks[ti].encodings;
        let max = ctx.limits.max_packet_bytes;
        let size = size as usize;
        let (prefix, generic): (&[u8], bool) = match encs.as_slice() {
            [] => (&[], false),
            [Encoding::HeaderStrip(p)] => (p.as_slice(), false),
            _ => (&[], true),
        };
        if !generic {
            let total = size + prefix.len();
            if total > max {
                ctx.reader.skip(size as u64)?;
                return Err(Error::Limit);
            }
            if total == 0 {
                return Ok(None);
            }
            let mut mem = ctx.alloc.alloc(total).ok_or(Error::NoMem)?;
            let buf = mem.buf_mut();
            buf[..prefix.len()].copy_from_slice(prefix);
            if let Err(e) = ctx.reader.read_exact(&mut buf[prefix.len()..total]) {
                ctx.alloc.release(mem);
                return Err(e);
            }
            buf[total..total + PADDING].fill(0);
            return Ok(Some(mem));
        }
        let mut data = ctx.reader.read_vec(size)?;
        for enc in encs {
            data = match enc {
                Encoding::HeaderStrip(p) => {
                    if p.len() + data.len() > max {
                        return Err(Error::Limit);
                    }
                    let mut v = Vec::with_capacity(p.len() + data.len());
                    v.extend_from_slice(p);
                    v.extend_from_slice(&data);
                    v
                }
                Encoding::Zlib => inflate(&data, max)?,
            };
        }
        if data.is_empty() {
            return Ok(None);
        }
        let mut mem = ctx.alloc.alloc(data.len()).ok_or(Error::NoMem)?;
        let buf = mem.buf_mut();
        buf[..data.len()].copy_from_slice(&data);
        buf[data.len()..].fill(0);
        Ok(Some(mem))
    }

    /// A BlockGroup, payload first. Frames are queued in `out` once the group is complete.
    fn read_group(&mut self, ctx: &mut Ctx, e: &Header) -> Result<()> {
        let end = e.end().ok_or(Error::Data)?;
        let mut frames: Vec<Packet> = Vec::new();
        let r = self.read_group_inner(ctx, end, &mut frames);
        match r {
            Ok(Some((mut lace, ex))) => {
                let n = frames.len();
                let t = &self.tracks[lace.ti];
                lace.block_dur = ex.duration.filter(|&d| d > 0).or_else(|| {
                    t.default_duration_ns
                        .map(|d| default_block_duration(d, n as i128, self.timestamp_scale))
                });
                let key = !ex.has_reference;
                let mut addition = pick_addition(ex.additions.unwrap_or_default(), &t.t35_ids);
                for (i, mut p) in frames.into_iter().enumerate() {
                    if p.data.is_none() {
                        continue;
                    }
                    let (pts, dur) = self.frame_time(
                        &mut lace,
                        i,
                        n,
                        p.data.as_ref().map_or(&[][..], Mem::data),
                    );
                    self.finish(&mut p, pts, dur, i, n, ex.discard_padding_ns);
                    self.vfw_times(&mut p);
                    if key {
                        p.flags |= PKT_KEY;
                    } else {
                        p.flags &= !PKT_KEY;
                    }
                    if n > 1 {
                        p.flags |= LACED;
                    }
                    p.block_additional = addition.take();
                    self.out.push_back(p);
                }
                self.spare_sizes = lace.sizes;
                Ok(())
            }
            Ok(None) => Ok(()),
            Err(err) => {
                for p in frames {
                    p.release(ctx.alloc.as_mut());
                }
                if err == Error::Limit && ctx.reader.can_reach(end) {
                    // An oversized frame or addition: the group is skipped, the walk continues after it.
                    ctx.reader.seek(end)?;
                    self.last_good = end;
                }
                Err(err)
            }
        }
    }

    fn read_group_inner(
        &mut self,
        ctx: &mut Ctx,
        end: u64,
        frames: &mut Vec<Packet>,
    ) -> Result<Option<(Lace, GroupExtras)>> {
        let mut ex = GroupExtras::default();
        let mut block: Option<Lace> = None;
        let mut seen_block = false;
        while ctx.reader.pos() < end {
            let c = ebml::read_header(&mut ctx.reader)?.ok_or(Error::Eof)?;
            let c_end = c.end().filter(|&x| x <= end).ok_or(Error::Data)?;
            match c.id {
                id::BLOCK if !seen_block => {
                    seen_block = true;
                    self.begin_block(ctx, &c, false)?;
                    if let Some(lace) = self.lace.take() {
                        let lace = block.insert(lace);
                        let mut held = 0usize;
                        for i in 0..lace.sizes.len() {
                            let mem = self.read_payload(ctx, lace.ti, lace.sizes[i])?;
                            held += mem.as_ref().map_or(0, |m| m.len);
                            let mut p = Packet::new(lace.ti as u32);
                            p.pos = lace.pos as i64;
                            p.data = mem;
                            frames.push(p);
                            // All frames of a group are in memory at once, so together they get the limit of one
                            // packet (32 MiB; laces are audio frames, real groups some KiB).
                            if held > ctx.limits.max_packet_bytes {
                                return Err(Error::Data);
                            }
                        }
                    }
                }
                id::BLOCK_DURATION if c.size <= 8 => {
                    ex.duration = Some(
                        ebml::uint(&ctx.reader.read_vec(c.size as usize)?).min(1 << 53) as i64,
                    );
                }
                id::REFERENCE_BLOCK => ex.has_reference = true,
                id::DISCARD_PADDING if c.size <= 8 => {
                    ex.discard_padding_ns = ebml::sint(&ctx.reader.read_vec(c.size as usize)?);
                }
                id::BLOCK_ADDITIONS if ex.additions.is_none() => {
                    if c.size > ctx.limits.max_packet_bytes as u64 {
                        return Err(Error::Limit);
                    }
                    let b = ctx.reader.read_vec(c.size as usize)?;
                    let list = ex.additions.insert(Vec::new());
                    for more in ebml::children(&b) {
                        let (mid, mb) = more?;
                        if mid != id::BLOCK_MORE {
                            continue;
                        }
                        let (mut aid, mut data) = (1u64, None);
                        for f in ebml::children(mb) {
                            let (fid, v) = f?;
                            match fid {
                                id::BLOCK_ADD_ID if !v.is_empty() => aid = ebml::uint(v),
                                id::BLOCK_ADDITIONAL => data = Some(v.to_vec()),
                                _ => {}
                            }
                        }
                        if let Some(d) = data {
                            list.push((aid, d));
                        }
                    }
                }
                _ => {}
            }
            ctx.reader.seek(c_end)?;
        }
        self.last_good = end;
        Ok(block.filter(|_| !frames.is_empty()).map(|b| (b, ex)))
    }
}

// ---- Reading, errors, resync ----

impl Mkv {
    /// Applies discard and the post-seek drop rule; None = dropped (memory released).
    fn deliver(&mut self, ctx: &mut Ctx, mut p: Packet) -> Option<Packet> {
        let ti = p.track as usize;
        let mut drop = self.discard[ti];
        if !drop && let Some(s) = self.skip_to_key {
            // After a seek, audio and video before the seek track's first keyframe are dropped; packets after
            // it are kept even when their pts is earlier. Subtitles pass (measured FFmpeg behaviour).
            let wanted = ti == s && p.key() && (p.pos < 0 || p.pos as u64 >= self.skip_pos);
            let time = p.pts.saturating_add(self.tracks[ti].delay_ticks);
            if let Some(c) = &mut self.cue_check
                && ti == s
                && backward(&c.req)
                && if p.key() {
                    // After the target: the cue's time was not the block's.
                    time > c.req.ts.max(c.time + 1)
                } else {
                    // The block the cue stands for is no keyframe (a forward seek reads on to the next one).
                    self.skip_cue.is_some() && (c.time..=c.time + 1).contains(&time)
                }
            {
                c.failed = true;
                drop = true;
            } else if wanted {
                self.skip_to_key = None;
                self.skip_cue = None;
                self.cue_check = None;
            } else if self.tracks[ti].kind == Kind::Audio
                && p.pts != NOPTS
                && p.flags & LACED == 0
                && self.lead_in.is_some_and(|t| p.pts >= t)
            {
                // Audio stored before the file's first keyframe but not due before it: FFmpeg gives it after a seek
                // to the start, unless it is laced; elsewhere it drops it (measured with 9.1).
            } else if self.tracks[ti].kind != Kind::Subtitle {
                drop = true;
            }
        }
        if !drop && let Some(w) = self.mlp_wait.get_mut(ti).and_then(Option::as_mut) {
            let data = p.data.as_ref().map_or(&[][..], Mem::data);
            let first = *w.first.get_or_insert((p.pts, p.dts, p.pos));
            if codec::mlp_major_sync(data) || w.dropped >= MLP_WAIT_MAX {
                (p.pts, p.dts, p.pos) = first;
                self.mlp_wait[ti] = None;
            } else {
                w.dropped += 1;
                drop = true;
            }
        }
        p.flags &= !LACED;
        if drop {
            ctx.stats().dropped += 1;
            p.release(ctx.alloc.as_mut());
            return None;
        }
        Some(p)
    }

    fn drop_pending(&mut self, ctx: &mut Ctx) {
        if let Some(l) = self.lace.take() {
            self.spare_sizes = l.sizes;
        }
        while let Some(p) = self.out.pop_front() {
            p.release(ctx.alloc.as_mut());
        }
    }

    fn fail(&mut self, ctx: &mut Ctx, e: Error) -> Result<Option<Packet>> {
        if e != Error::Limit {
            self.drop_pending(ctx);
        }
        match e {
            // A block cut off by the end of the source ends the stream (unless it is none, see cut_off).
            Error::Eof => match self.cut_off(ctx) {
                Ok(_) => Ok(None),
                Err(Error::Eof) => Ok(None),
                Err(e) => self.fail(ctx, e),
            },
            Error::Data => {
                self.resync = true;
                self.resync_from = self.anchor;
                Err(e)
            }
            Error::Io | Error::Aborted | Error::NoMem => {
                if ctx.reader.seekable() {
                    self.resync = true;
                    self.resync_from = self.last_good;
                } else {
                    self.dead = true;
                }
                Err(e)
            }
            Error::Seek => {
                self.dead = true;
                Err(e)
            }
            _ => Err(e),
        }
    }

    /// Moves to the next Cluster ID from resync_from. False at the end.
    fn do_resync(&mut self, ctx: &mut Ctx) -> Result<bool> {
        let Some(at) = self.find_cluster(ctx, self.resync_from)? else {
            return Ok(false);
        };
        self.resync = false;
        self.in_cluster = false;
        self.cluster_end = None;
        self.stray = false;
        // Past the ID found: if it leads nowhere, the next resync goes on after it.
        self.anchor = at + 1;
        let r = &mut ctx.reader;
        r.stats.resyncs = r.stats.resyncs.saturating_add(1);
        Ok(true)
    }

    /// The next Cluster ID from `from` on, the reader left there; None at the end.
    fn find_cluster(&self, ctx: &mut Ctx, from: u64) -> Result<Option<u64>> {
        find_cluster_id(&mut ctx.reader, from, self.segment_end)
    }

    fn reset_walk(&mut self, ctx: &mut Ctx) {
        self.drop_pending(ctx);
        self.in_cluster = false;
        self.cluster_end = None;
        self.resync = false;
        self.stray = false;
        self.dead = false;
        self.cue_check = None;
        for t in &mut self.tracks {
            if let Some(v) = t.vorbis.as_mut() {
                v.reset();
            }
        }
    }

    // ---- Seek index ----

    /// Reads the Cues. A damaged element (cut off, broken, too large) counts as none: the cluster scan replaces
    /// it.
    fn load_cues(&mut self, ctx: &mut Ctx) -> Result<()> {
        let mut cues = match self.read_cues(ctx, self.cues_pos, self.segment_data) {
            Ok(c) => c,
            Err(Error::Data | Error::Eof | Error::Limit) => Vec::new(),
            Err(e) => return Err(e),
        };
        cues.sort_unstable();
        self.cues = Some(cues);
        Ok(())
    }

    /// The Cues element at `pos` of the Segment whose data starts at `base`.
    fn read_cues(
        &self,
        ctx: &mut Ctx,
        pos: Option<u64>,
        base: u64,
    ) -> Result<Vec<(u64, i64, u64)>> {
        let mut out = Vec::new();
        let Some(pos) = pos else {
            return Ok(out);
        };
        let r = &mut ctx.reader;
        r.seek(pos)?;
        let e = ebml::read_header(r)?
            .filter(|e| e.id == id::CUES && e.size != UNKNOWN_SIZE)
            .ok_or(Error::Data)?;
        if e.size > MAX_CUES_BYTES {
            return Err(Error::Limit);
        }
        let b = r.read_vec(e.size as usize)?;
        for cp in ebml::children(&b) {
            let (cid, v) = cp?;
            if cid != id::CUE_POINT {
                continue;
            }
            let mut time = 0u64;
            for f in ebml::children(v) {
                let Ok((fid, fv)) = f else { break };
                match fid {
                    id::CUE_TIME => time = ebml::uint(fv),
                    id::CUE_TRACK_POSITIONS => {
                        let (mut track, mut cpos) = (0u64, None);
                        for g in ebml::children(fv) {
                            let Ok((gid, gv)) = g else { break };
                            match gid {
                                id::CUE_TRACK => track = ebml::uint(gv),
                                id::CUE_CLUSTER_POSITION => cpos = Some(ebml::uint(gv)),
                                _ => {}
                            }
                        }
                        if let Some(c) = cpos.and_then(|c| base.checked_add(c)) {
                            if out.len() >= ctx.limits.max_index_entries {
                                return Err(Error::Limit);
                            }
                            out.push((track, time.min(1 << 53) as i64, c));
                        }
                    }
                    _ => {}
                }
            }
        }
        Ok(out)
    }

    /// The end of the Segment that a walk from `from` starts in.
    fn segment_end_at(&self, from: u64) -> Option<u64> {
        let joined = self.joined.iter().rev().find(|j| j.data <= from);
        match joined {
            Some(j) => j.end,
            None if self.joined.is_empty() => self.segment_end,
            None => self.own_end,
        }
    }

    /// No Cues: one walk over cluster and block headers (payloads skipped), keeping each cluster's first
    /// keyframe per track.
    fn scan_clusters(&mut self, ctx: &mut Ctx) -> Result<()> {
        let mut out: Vec<(u32, i64, u64)> = Vec::new();
        if let Some(first) = self.first_cluster {
            let limit = ctx.limits.max_index_entries;
            let mut seen = vec![false; self.tracks.len()];
            let mut cur = None;
            let mut full = false;
            self.walk_keys(ctx, first, u64::MAX, false, |ti, ts, cpos, _| {
                if cur != Some(cpos) {
                    cur = Some(cpos);
                    seen.iter_mut().for_each(|s| *s = false);
                }
                if !seen[ti] {
                    seen[ti] = true;
                    if out.len() >= limit {
                        full = true;
                        return false;
                    }
                    out.push((ti as u32, ts, cpos));
                }
                true
            })?;
            if full {
                return Err(Error::Limit);
            }
        }
        out.sort_unstable();
        self.scanned = Some(out);
        Ok(())
    }

    /// Walks cluster and block headers from the level-1 element at `from` (payloads skipped) and calls
    /// `f(track index, keyframe ts, cluster position, block data position)` for each keyframe block until `f`
    /// returns false, the segment ends or another file joined to it starts. Stops without error once a header starts
    /// more than `cap` bytes past `from`. `past`: also looks past the Segment's end for a joined file.
    ///
    /// Damage costs what it costs playback: the walk goes on at the next Cluster, searched from just after the last
    /// header that made sense. Each search starts past the Cluster the one before found, and a header is read
    /// again only if it lies after that point, so the whole stays linear.
    fn walk_keys(
        &self,
        ctx: &mut Ctx,
        from: u64,
        cap: u64,
        past: bool,
        mut f: impl FnMut(usize, i64, u64, u64) -> bool,
    ) -> Result<Walked> {
        let r = &mut ctx.reader;
        let limit = from.saturating_add(cap);
        let mut w = KeyWalk {
            cluster: None,
            anchor: from,
            stray: false,
            foreign: false,
            segment_end: self.segment_end_at(from),
        };
        r.seek(from)?;
        loop {
            let here = r.pos();
            if here > limit {
                return Ok(Walked::Capped);
            }
            let e = match self.walk_one(r, &mut w, past, &mut f) {
                Ok(None) => continue,
                Ok(Some(end)) => return Ok(end),
                Err(e @ (Error::Data | Error::Eof)) => e,
                Err(e) => return Err(e),
            };
            // Between the Clusters past the Segment's end: what follows is no part of the file.
            let end = w.segment_end.filter(|&x| x > from);
            if w.cluster.is_none() && end.is_some_and(|x| here >= x) {
                return Ok(Walked::End);
            }
            // The Segment's end bounds the search, unless the Cluster runs on past it.
            let end = end.filter(|&x| x > here);
            let stop = end.unwrap_or(u64::MAX).min(limit);
            if let Some(at) = find_cluster_id(r, w.anchor, Some(stop))?.filter(|&at| at < stop) {
                // Past the ID found: if it leads nowhere, the next search goes on after it.
                w.cluster = None;
                w.sensible(at + 1);
            } else if let Some(end) = end.filter(|&x| past && x <= limit) {
                r.seek(end)?;
                w.cluster = None;
                w.sensible(end);
            } else if e == Error::Eof {
                return Err(e);
            } else {
                return Ok(if stop == limit && limit < u64::MAX {
                    Walked::Capped
                } else {
                    Walked::End
                });
            }
        }
    }

    /// One element of [`Mkv::walk_keys`] at the reader. None to go on; [`Error::Data`] on damage, told by the
    /// same signs as in [`Mkv::step`].
    fn walk_one(
        &self,
        r: &mut Reader,
        w: &mut KeyWalk,
        past: bool,
        f: &mut impl FnMut(usize, i64, u64, u64) -> bool,
    ) -> Result<Option<Walked>> {
        let here = r.pos();
        if w.cluster
            .is_some_and(|c| c.end.is_some_and(|end| here >= end))
        {
            w.cluster = None;
        }
        let e = match ebml::read_header(r) {
            Ok(Some(e)) => e,
            Ok(None) => return Ok(Some(Walked::End)),
            Err(e) => {
                if e == Error::Data {
                    r.seek(here)?;
                    if r.peek(4)? == CLUSTER_ID {
                        w.anchor = here + 1;
                    }
                }
                return Err(e);
            }
        };
        let end = e.end();
        if e.id == id::CLUSTER {
            w.cluster = Some(WalkCluster {
                pos: here,
                end,
                ts: 0,
            });
            w.sensible(e.data);
            return Ok(None);
        }
        if let Some(c) = &w.cluster {
            if is_level1(e.id) || e.id == id::EBML && c.end.is_none() {
                // The end of a Cluster without a size, or with one that is too large.
                w.cluster = None;
            } else if let (Some(ce), Some(x)) = (c.end, end)
                && x > ce
            {
                return Err(Error::Data);
            }
        }
        if w.cluster.is_none() {
            if e.id == id::SEGMENT {
                return Ok(Some(Walked::Joined(e.data, end)));
            }
            // Clusters past the Segment's end: its size was too small (see goes_on). Anything else there is
            // another file.
            if !past && w.segment_end.is_some_and(|x| here >= x) {
                return Ok(Some(Walked::End));
            }
        }
        if let (Some(x), Some(size)) = (end, r.size())
            && x > size
        {
            // Cut off by the end of the source, or no element at all.
            return Err(if e.id == id::TIMESTAMP {
                Error::Eof
            } else {
                Error::Data
            });
        }
        let end = end.ok_or(Error::Data)?;
        match (e.id, &mut w.cluster) {
            (id::TIMESTAMP, Some(c)) => {
                if e.size > 8 {
                    return Err(Error::Data);
                }
                let v = ebml::uint(&r.read_vec(e.size as usize)?);
                if v > 1 << 53 {
                    return Err(Error::Data);
                }
                c.ts = v as i64;
                w.sensible(e.data);
            }
            (id::SIMPLE_BLOCK | id::BLOCK_GROUP, &mut Some(c)) => {
                let found = if e.id == id::SIMPLE_BLOCK {
                    let h = r.peek((e.size as usize).min(12))?;
                    let ours = ebml::vint(h).is_some_and(|(n, _)| self.track_of(n).is_some());
                    // Of a track this file doesn't declare, it may be damage: not a place to search from, unless
                    // they go on.
                    if ours || w.foreign {
                        w.sensible(e.data);
                    }
                    w.foreign = !ours;
                    self.block_key(r, e.size, None)?
                } else {
                    w.sensible(e.data);
                    self.group_key(r, end, &mut w.anchor)?
                };
                if let Some((ti, rel, at)) = found
                    && !f(ti, c.ts + rel, c.pos, at)
                {
                    return Ok(Some(Walked::Stopped));
                }
            }
            // A Cluster's children outside of one.
            (id::TIMESTAMP | id::SIMPLE_BLOCK | id::BLOCK_GROUP, None) => return Err(Error::Data),
            (i, _) => {
                let known = is_level1(i)
                    || matches!(
                        i,
                        id::VOID
                            | id::CRC32
                            | id::EBML
                            | id::SEGMENT
                            | id::POSITION
                            | id::PREV_SIZE
                            | id::SILENT_TRACKS
                    );
                if known {
                    w.sensible(e.data);
                } else if w.stray {
                    return Err(Error::Data);
                } else {
                    w.stray = true;
                }
            }
        }
        r.seek(end)?;
        Ok(None)
    }

    /// (track index, relative ts, block data position) of a block header at the reader when it is a keyframe. `group_key` = the
    /// BlockGroup's keyframe status (no ReferenceBlock), None for a SimpleBlock (its flag).
    fn block_key(
        &self,
        r: &mut Reader,
        size: u64,
        group_key: Option<bool>,
    ) -> Result<Option<(usize, i64, u64)>> {
        let at = r.pos();
        let h = r.peek((size as usize).min(12))?;
        let Some((tn, l)) = ebml::vint(h) else {
            return Ok(None);
        };
        if h.len() < l + 3 {
            return Ok(None);
        }
        let key = group_key.unwrap_or(h[l + 2] & 0x80 != 0);
        let rel = i16::from_be_bytes([h[l], h[l + 1]]) as i64;
        Ok(self.track_of(tn).filter(|_| key).map(|ti| (ti, rel, at)))
    }

    /// `anchor`: moved to the data of each child read.
    fn group_key(
        &self,
        r: &mut Reader,
        end: u64,
        anchor: &mut u64,
    ) -> Result<Option<(usize, i64, u64)>> {
        let mut block = None;
        let mut has_ref = false;
        while r.pos() < end {
            let Some(c) = ebml::read_header(r)? else {
                break;
            };
            let Some(c_end) = c.end().filter(|&x| x <= end) else {
                break;
            };
            *anchor = c.data;
            match c.id {
                id::BLOCK if block.is_none() => block = Some((r.pos(), c.size)),
                id::REFERENCE_BLOCK => has_ref = true,
                _ => {}
            }
            r.seek(c_end)?;
        }
        let Some((at, size)) = block else {
            return Ok(None);
        };
        if has_ref {
            return Ok(None);
        }
        r.seek(at)?;
        self.block_key(r, size, Some(true))
    }

    /// Keyframe (time, cluster position) list of a track, sorted by time, and whether it comes from the
    /// cluster scan (first keyframe per cluster only) rather than Cues.
    fn key_index(&mut self, ctx: &mut Ctx, ti: usize) -> Result<(Vec<(i64, u64)>, bool)> {
        if self.cues.is_none() && self.cues_pos.is_some() {
            self.load_cues(ctx)?;
        }
        let number = self.tracks[ti].number;
        let from_cues: Vec<(i64, u64)> = self
            .cues
            .iter()
            .flatten()
            .filter(|c| c.0 == number)
            .map(|c| (c.1, c.2))
            .collect();
        if !from_cues.is_empty() {
            return Ok((from_cues, false));
        }
        if self.scanned.is_none() {
            self.scan_clusters(ctx)?;
        }
        let scanned = self
            .scanned
            .iter()
            .flatten()
            .filter(|s| s.0 as usize == ti)
            .map(|s| (s.1, s.2))
            .collect();
        Ok((scanned, true))
    }
}

impl Mkv {
    /// Where a seek on track ti lands (loads the index; moves the reader).
    ///
    /// FFmpeg's rule (avformat_seek_file falls back to av_seek_frame, Matroska has no read_seek2; measured with
    /// 9.1): the direction is backward when ts is further from min_ts than from max_ts ([`backward`]). The target
    /// is raised to the first index entry. Backward lands on the last keyframe at or before ts; forward on the
    /// first at or after it. When there is none, avformat_seek_file tries min_ts forward; only if a keyframe is at
    /// or after that does it seek to ts backward, so the landing is the last keyframe, in min_ts..=ts. Otherwise the
    /// seek fails ([`Error::Seek`]); it never lands before min_ts.
    /// With Cues the index is the Cues, plus the keyframes after the last cue when ts is past it (FFmpeg reads on
    /// from there too); without, every keyframe (the scan keeps each cluster's first, a walk over block headers
    /// finds the rest). A cue lands on the block of its own time, not on its cluster's first keyframe.
    fn seek_target(&mut self, ctx: &mut Ctx, ti: usize, req: &SeekRequest) -> Result<Landing> {
        let at_pos = |(cluster, key_pos)| Landing {
            cluster,
            key_pos,
            cue: None,
            lead_in: None,
        };
        let (index, scanned) = self.key_index(ctx, ti)?;
        let back = backward(req);
        let Some(first) = index.first().copied() else {
            if !back {
                return Err(Error::Seek);
            }
            return self
                .first_cluster
                .map(|c| at_pos((c, 0)))
                .ok_or(Error::Data);
        };
        let first_cluster = self.first_cluster;
        let lead_in = |time: i64, cluster: u64| {
            ((time, cluster) == first && first_cluster == Some(cluster)).then_some(time)
        };
        let ts = req.ts.max(first.0);
        let i = index.partition_point(|e| e.0 <= ts);
        // ts >= the first entry, so there is one at or before it.
        let below = index[i - 1];
        // An index entry: a cue stands for the block of its time, a scanned one for its cluster's first keyframe.
        let entry = |(time, cluster): (i64, u64)| Landing {
            cluster,
            key_pos: 0,
            cue: (!scanned).then_some(time),
            lead_in: lead_in(time, cluster),
        };
        if !scanned {
            let at_or_after = index[index.partition_point(|e| e.0 < ts)..]
                .first()
                .copied();
            match (back, at_or_after) {
                (true, _) if i < index.len() || below.0 == ts => return Ok(entry(below)),
                (false, Some(a)) => return Ok(entry(a)),
                // `below` is the last cue: keyframes after it may have none.
                _ => {}
            }
        }
        let beyond = i == index.len() && below.0 < ts;
        if back
            && beyond
            && let Some(l) = self.before_in_joined(ctx, ti, ts, below.0)?
        {
            return Ok(l);
        }
        // The scan keeps only each cluster's first keyframe; FFmpeg indexes every keyframe it reads. Walk on from
        // the cluster of the last scanned keyframe at or before ts, noting the last keyframe at or before ts and
        // the first after it. Bounded by Limits::max_key_walk_bytes: when it is hit before a forward seek found
        // its keyframe, the next scanned cluster at or after ts takes its place.
        let (mut found, walked) = self.keys_around(ctx, below.1, ti, ts, back)?;
        for (l, time) in found.last.iter_mut().chain(&mut found.next) {
            l.lead_in = lead_in(*time, l.cluster);
        }
        let mut last = found.last.unwrap_or((entry(below), below.0));
        if back {
            return Ok(last.0);
        }
        if let Some(n) = found.next {
            return Ok(n.0);
        }
        let after = index[index.partition_point(|e| e.0 < ts)..]
            .first()
            .copied();
        if let Some(a) = after {
            return Ok(entry(a));
        }
        // Past this file's keyframes: the files joined to it, in order.
        if walked == Walked::Capped {
            self.find_joined(ctx, 0, self.own_end)?;
        }
        let mut k = 0;
        while k < self.joined.len() {
            let found = self.around_in_joined(ctx, k, ti, ts, false)?;
            if let Some(n) = found.next {
                return Ok(n.0);
            }
            last = found.last.unwrap_or(last);
            k += 1;
            self.find_joined(ctx, k, self.joined[k - 1].end)?;
        }
        if last.1 >= req.min_ts {
            Ok(last.0)
        } else {
            Err(Error::Seek)
        }
    }

    /// The keyframes of track `ti` around ts in a walk from the Cluster at `from`, at most
    /// Limits::max_key_walk_bytes far and not into a joined file; a forward seek's `next` may be at ts.
    fn keys_around(
        &mut self,
        ctx: &mut Ctx,
        from: u64,
        ti: usize,
        ts: i64,
        back: bool,
    ) -> Result<(Around, Walked)> {
        let mut found = Around::default();
        let cap = ctx.limits.max_key_walk_bytes;
        let walked = self.walk_keys(ctx, from, cap, !back, |t, kts, cluster, key_pos| {
            if t != ti {
                return true;
            }
            let here = Landing {
                cluster,
                key_pos,
                cue: None,
                lead_in: None,
            };
            if kts <= ts {
                found.last = Some((here, kts));
            }
            if kts > ts || kts == ts && !back {
                found.next = Some((here, kts));
                return false;
            }
            true
        })?;
        if let Walked::Joined(data, end) = walked {
            self.note_joined(data, end);
        }
        Ok((found, walked))
    }

    // ---- Joined files ----
    //
    // A file appended to this one has Clusters (positions and times of its own) that this one's Cues know nothing
    // of, and may be gigabytes long, so walking its block headers to a target far inside is out of the question.
    // Its own Cues say where to look; without any, its Clusters' sizes lead from one to the next, reading the
    // Timestamp only. Either gives just the Cluster to walk from: what is played is a keyframe the walk met.

    /// A joined file met in the walk or a seek. Known ones, and those before them, are left.
    fn note_joined(&mut self, data: u64, end: Option<u64>) {
        if self.joined.len() < MAX_JOINED && self.joined.last().is_none_or(|j| j.data < data) {
            self.joined.push(Joined {
                data,
                end,
                hop: Some(data),
                anchor: data,
                ..Joined::default()
            });
        }
    }

    /// Looks for joined file `k` at the end of the Segment before it, unless it is known.
    fn find_joined(&mut self, ctx: &mut Ctx, k: usize, end: Option<u64>) -> Result<()> {
        let r = &mut ctx.reader;
        let Some(end) = end.filter(|&e| r.size().is_some_and(|size| e < size)) else {
            return Ok(());
        };
        if k < self.joined.len() {
            return Ok(());
        }
        r.seek(end)?;
        // The EBML header, then the Segment.
        for _ in 0..2 {
            match ebml::read_header(r) {
                Ok(Some(e)) if e.id == id::SEGMENT => {
                    self.note_joined(e.data, e.end());
                    break;
                }
                Ok(Some(e)) if e.id == id::EBML && e.size <= MAX_EBML_HEADER => r.skip(e.size)?,
                Ok(_) | Err(Error::Data) => break,
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }

    /// The last keyframe at or before ts for a backward seek, in the joined files whose times run on from `from`.
    /// Only files already come to count, as FFmpeg's index holds what was read: a backward seek doesn't look for
    /// more.
    fn before_in_joined(
        &mut self,
        ctx: &mut Ctx,
        ti: usize,
        ts: i64,
        mut from: i64,
    ) -> Result<Option<Landing>> {
        let mut best = None;
        for k in 0..self.joined.len() {
            self.hop(ctx, k, None)?;
            let Some(&(start, _)) = self.joined[k].clusters.first() else {
                continue;
            };
            if start <= from || start > ts {
                break;
            }
            let found = self.around_in_joined(ctx, k, ti, ts, true)?;
            if let Some((l, time)) = found.last {
                best = Some(l);
                from = time;
            }
        }
        Ok(best)
    }

    /// The keyframes of track `ti` around ts in joined file `k`.
    fn around_in_joined(
        &mut self,
        ctx: &mut Ctx,
        k: usize,
        ti: usize,
        ts: i64,
        back: bool,
    ) -> Result<Around> {
        self.hop(ctx, k, None)?;
        let Some(&(_, first)) = self.joined[k].clusters.first() else {
            return Ok(Around::default());
        };
        let enough = |a: &Around| a.last.is_some() || !back && a.next.is_some();
        if self.joined[k].cues.is_none() {
            let cues = match self.read_cues(ctx, self.joined[k].cues_pos, self.joined[k].data) {
                Ok(mut c) => {
                    c.sort_unstable();
                    c
                }
                Err(Error::Data | Error::Eof | Error::Limit) => Vec::new(),
                Err(e) => return Err(e),
            };
            self.joined[k].cues = Some(cues);
        }
        let number = self.tracks[ti].number;
        let mut cued = false;
        let mut from = first;
        for c in self.joined[k].cues.iter().flatten() {
            if c.0 == number {
                cued = true;
                if c.1 <= ts {
                    from = c.2;
                }
            }
        }
        if cued {
            ctx.reader.seek(from)?;
            let good = match ebml::read_header(&mut ctx.reader) {
                Ok(h) => h.is_some_and(|h| h.id == id::CLUSTER),
                Err(Error::Data) => false,
                Err(e) => return Err(e),
            };
            if good {
                let (found, walked) = self.keys_around(ctx, from, ti, ts, back)?;
                if walked != Walked::Capped && enough(&found) {
                    return Ok(found);
                }
            }
            // Too few, or wrong.
        }
        self.hop(ctx, k, Some(ts))?;
        // The Cluster before the first one past the target. A long group of pictures may have started before it:
        // further back then, in growing steps, as far as the cap.
        let clusters = &self.joined[k].clusters;
        let mut i = clusters
            .iter()
            .position(|c| c.0 > ts)
            .unwrap_or(clusters.len())
            .saturating_sub(1);
        let top = clusters[i].1;
        let mut step = 1;
        loop {
            let from = self.joined[k].clusters[i].1;
            let (found, _) = self.keys_around(ctx, from, ti, ts, back)?;
            if enough(&found) || i == 0 || top - from > ctx.limits.max_key_walk_bytes {
                return Ok(found);
            }
            i = i.saturating_sub(step);
            step *= 2;
        }
    }

    /// Goes on listing joined file `k`'s Clusters, as far as the first one past `to`; None: its first one.
    fn hop(&mut self, ctx: &mut Ctx, k: usize, to: Option<i64>) -> Result<()> {
        let mut j = std::mem::take(&mut self.joined[k]);
        let next = self.hop_in(ctx, &mut j, to);
        self.joined[k] = j;
        if let Some((data, end)) = next? {
            self.note_joined(data, end);
        }
        Ok(())
    }

    /// Returns the Segment of the next joined file when it gets there.
    fn hop_in(
        &self,
        ctx: &mut Ctx,
        j: &mut Joined,
        to: Option<i64>,
    ) -> Result<Option<(u64, Option<u64>)>> {
        let r = &mut ctx.reader;
        while let Some(pos) = j.hop {
            let there = j
                .clusters
                .last()
                .is_some_and(|c| to.is_none_or(|ts| c.0 > ts));
            if there || j.clusters.len() >= ctx.limits.max_index_entries {
                break;
            }
            r.seek(pos)?;
            let e = match ebml::read_header(r) {
                Ok(None) => {
                    j.hop = None;
                    break;
                }
                Ok(e) => e,
                Err(Error::Data) => None,
                Err(e) => return Err(e),
            };
            let size = r.size();
            let next = match e {
                Some(e) if e.id == id::CLUSTER => {
                    let before = j.clusters.last().map_or(0, |c| c.0);
                    let time = cluster_time(r, &e)?.unwrap_or(before);
                    j.clusters.push((time, pos));
                    j.anchor = e.data;
                    if e.size == UNKNOWN_SIZE {
                        // Where it ends takes a walk over its blocks: listed no further.
                        j.hop = None;
                        break;
                    }
                    e.end()
                }
                Some(e) if e.id == id::SEGMENT => {
                    j.hop = None;
                    return Ok(Some((e.data, e.end())));
                }
                Some(e) if is_level1(e.id) || matches!(e.id, id::EBML | id::VOID | id::CRC32) => {
                    let fits = e.size <= ctx.limits.max_header_bytes as u64;
                    if e.id == id::CUES {
                        j.cues_pos.get_or_insert(pos);
                    } else if e.id == id::SEEK_HEAD && j.cues_pos.is_none() && fits {
                        let mut seeks = Vec::new();
                        match r.read_vec(e.size as usize) {
                            Ok(b) => _ = parse_seek_head(&b, &mut seeks),
                            Err(Error::Eof) => {}
                            Err(e) => return Err(e),
                        }
                        let cues = seeks.iter().find(|s| s.0 == id::CUES);
                        j.cues_pos = cues.and_then(|s| j.data.checked_add(s.1));
                    }
                    e.end()
                }
                _ => None,
            };
            // Damage: the next Cluster after the last one.
            j.hop = match next.filter(|&n| size.is_none_or(|s| n <= s)) {
                Some(n) => Some(n),
                None => find_cluster_id(r, j.anchor, j.end)?,
            };
            if next != j.hop {
                j.anchor = j.hop.map_or(j.anchor, |at| at + 1);
            }
        }
        Ok(None)
    }
}

impl Mkv {
    /// Starts the walk at a landing; which packets wait for what is the caller's.
    fn land(&mut self, ctx: &mut Ctx, target: &Landing) -> Result<()> {
        self.reset_walk(ctx);
        self.skip_pos = target.key_pos;
        self.skip_cue = target.cue.map(|t| (target.cluster, t));
        self.lead_in = target.lead_in;
        self.skip_ts = None;
        self.mlp_wait = self
            .tracks
            .iter()
            .map(|t| matches!(t.codec_id.as_str(), "A_TRUEHD" | "A_MLP").then(MlpWait::default))
            .collect();
        ctx.reader.seek(target.cluster)?;
        self.last_good = target.cluster;
        self.anchor = target.cluster;
        Ok(())
    }

    /// The cue of the last seek was wrong: lands the seek again, on a keyframe found in the file itself.
    fn reland(&mut self, ctx: &mut Ctx) -> Result<()> {
        let Some(c) = self.cue_check else {
            return Ok(());
        };
        let (ti, req) = (c.ti, &c.req);
        let found = match self.search_cues(ctx, ti, req)? {
            Search::Found(l) => Some(l),
            // None of the Cues points at a Cluster: as if there were none.
            Search::NoCluster => {
                self.cues = Some(Vec::new());
                match self.seek_target(ctx, ti, req) {
                    Ok(l) => Some(l),
                    Err(Error::Io) => return Err(Error::Io),
                    Err(Error::Aborted) => return Err(Error::Aborted),
                    Err(_) => None,
                }
            }
            Search::NoKey => None,
        };
        match found {
            Some(l) => {
                self.land(ctx, &l)?;
                self.skip_to_key = Some(ti);
            }
            // Nothing around the target is marked as a keyframe: play from the cue, as FFmpeg does.
            None => {
                let l = Landing {
                    cluster: c.cluster,
                    key_pos: 0,
                    cue: None,
                    lead_in: None,
                };
                self.land(ctx, &l)?;
                self.skip_to_key = None;
                self.skip_ts = Some(c.time.saturating_sub(self.tracks[ti].delay_ticks));
            }
        }
        Ok(())
    }

    /// The keyframe for a seek of track `ti`, read from the Clusters its cues at or before the target point at,
    /// nearest first.
    fn search_cues(&mut self, ctx: &mut Ctx, ti: usize, req: &SeekRequest) -> Result<Search> {
        let (index, scanned) = self.key_index(ctx, ti)?;
        if scanned {
            return Ok(Search::NoCluster);
        }
        let back = backward(req);
        let ts = req.ts.max(index.first().map_or(req.ts, |e| e.0));
        let mut clusters: Vec<u64> = index.iter().filter(|e| e.0 <= ts).map(|e| e.1).collect();
        clusters.dedup();
        let mut any_cluster = false;
        let mut seen = u64::MAX;
        let mut later = None;
        let at_key = |(_, cluster, key_pos)| Landing {
            cluster,
            key_pos,
            cue: None,
            lead_in: None,
        };
        let cap = ctx.limits.max_key_walk_bytes;
        for &cluster in clusters.iter().rev().take(CUE_PROBES) {
            ctx.reader.seek(cluster)?;
            match ebml::read_header(&mut ctx.reader) {
                Ok(Some(h)) if h.id == id::CLUSTER => any_cluster = true,
                Ok(_) | Err(Error::Data) => continue,
                Err(e) => return Err(e),
            }
            // The last keyframe at or before the target, and the first one after (or at) it.
            let (mut last, mut next) = (None, None);
            let r = self.walk_keys(ctx, cluster, cap, !back, |t, kts, cpos, at| {
                if cpos >= seen {
                    return false;
                }
                if t != ti {
                    return true;
                }
                let here = (kts, cpos, at);
                if kts > ts || kts == ts && !back {
                    next = Some(here);
                    return false;
                }
                last = Some(here);
                true
            });
            match r {
                Ok(_) | Err(Error::Data | Error::Eof) => {}
                Err(e) => return Err(e),
            }
            seen = cluster;
            let hit = if back {
                last
            } else {
                next.or(last.filter(|l| l.0 >= req.min_ts))
            };
            if let Some(k) = hit {
                return Ok(Search::Found(at_key(k)));
            }
            later = later.or(next);
            if !back {
                break;
            }
        }
        Ok(if let Some(k) = later {
            // None at or before the target: the first one after it.
            Search::Found(at_key(k))
        } else if any_cluster {
            Search::NoKey
        } else {
            Search::NoCluster
        })
    }
}

impl Demuxer for Mkv {
    fn format(&self) -> &FormatInfo {
        &self.format
    }

    fn tracks(&self) -> &[TrackInfo] {
        &self.infos
    }

    fn chapters(&self) -> &[ChapterInfo] {
        &self.chapters
    }

    fn read_packet(&mut self, ctx: &mut Ctx) -> Result<Option<Packet>> {
        if self.dead {
            return Err(Error::Seek);
        }
        loop {
            if self.cue_check.is_some_and(|c| c.failed)
                && let Err(e) = self.reland(ctx)
            {
                return self.fail(ctx, e);
            }
            if let Some(p) = self.out.pop_front() {
                if let Some(p) = self.deliver(ctx, p) {
                    return Ok(Some(p));
                }
                continue;
            }
            if self.lace.is_some() {
                match self.next_lace(ctx) {
                    Ok(Some(p)) => {
                        if let Some(p) = self.deliver(ctx, p) {
                            return Ok(Some(p));
                        }
                    }
                    Ok(None) => {}
                    Err(e) => return self.fail(ctx, e),
                }
                continue;
            }
            if self.resync {
                match self.do_resync(ctx) {
                    Ok(true) => {}
                    Ok(false) => return Ok(None),
                    Err(e) => return self.fail(ctx, e),
                }
            }
            let r = self.step(ctx);
            // Nothing that can be read where the cue points, or no keyframe up to the end.
            if let Some(c) = &mut self.cue_check
                && (r == Ok(false) || r == Err(Error::Data) && self.elem_start == c.cluster)
            {
                c.failed = true;
                continue;
            }
            match r {
                Ok(true) => {}
                Ok(false) => return Ok(None),
                Err(e) => return self.fail(ctx, e),
            }
        }
    }

    fn seek(&mut self, ctx: &mut Ctx, req: &SeekRequest) -> Result<()> {
        if !ctx.reader.seekable() {
            return Err(Error::Seek);
        }
        if self.tracks.is_empty() {
            return Err(Error::Arg);
        }
        // The keyframe wait needs a track that delivers: a discarded one never would (FFmpeg skips
        // AVDISCARD_ALL streams the same way). With every track discarded, track 0 places the seek, no wait.
        let live = |t: usize| !self.discard[t];
        let wait = match req.track {
            Some(t) if t < self.tracks.len() => {
                if !live(t) {
                    return Err(Error::Arg);
                }
                Some(t)
            }
            Some(_) => return Err(Error::Arg),
            None => (0..self.tracks.len())
                .find(|&t| live(t) && self.tracks[t].kind == Kind::Video)
                .or_else(|| (0..self.tracks.len()).find(|&t| live(t))),
        };
        let ti = wait.unwrap_or(0);
        // Loading the index moves the reader; on failure it goes back, so the walk (which the index code does
        // not touch) continues where it was and queued packets stay valid. EOF here is a cut-off index.
        let saved = ctx.reader.pos();
        let target = match self.seek_target(ctx, ti, req) {
            Ok(t) => t,
            Err(e) => {
                if ctx.reader.seek(saved).is_err() {
                    self.reset_walk(ctx);
                    self.resync = true;
                    self.resync_from = self.last_good;
                }
                return Err(if e == Error::Eof { Error::Data } else { e });
            }
        };
        self.land(ctx, &target)?;
        self.skip_to_key = if req.any { None } else { wait };
        self.skip_ts = req.any.then_some(req.ts);
        self.cue_check = target
            .cue
            .filter(|_| self.skip_to_key.is_some())
            .map(|time| CueCheck {
                req: *req,
                ti,
                cluster: target.cluster,
                time,
                failed: false,
            });
        Ok(())
    }

    fn set_discard(&mut self, track: usize, discard: bool) {
        if let Some(d) = self.discard.get_mut(track) {
            *d = discard;
        }
        // A pending keyframe wait on a track that now delivers nothing would drop everything else.
        if discard && self.skip_to_key == Some(track) {
            self.skip_to_key = None;
            self.cue_check = None;
        }
    }

    fn reset(&mut self, ctx: &mut Ctx) {
        self.drop_pending(ctx);
        if ctx.reader.seekable() {
            self.resync = true;
            self.resync_from = self.last_good;
            self.dead = false;
        } else {
            self.dead = true;
        }
    }

    fn close(&mut self, ctx: &mut Ctx) {
        self.drop_pending(ctx);
    }

    fn container_video(&self, track: usize) -> Option<(BaleContainerVideo, &[u8])> {
        let t = self.tracks.get(track)?;
        let v = t.video.as_ref()?;
        let info = &self.infos[track];
        let mut c = BaleContainerVideo {
            codec: info.codec,
            ..BaleContainerVideo::default()
        };
        c.width = v.width.min(u32::MAX as u64) as u32;
        c.height = v.height.min(u32::MAX as u64) as u32;
        if let Some(sar) = sample_aspect(v) {
            (c.sar_num, c.sar_den) = sar;
        }
        if let Some(dd) = t.default_duration_ns.filter(|&d| d > 0) {
            // Whole nanoseconds blur the rate (41708333 is 24000/1001): terms up to 30000 restore it, as in FFmpeg.
            let (n, d) = nearest_ratio(1_000_000_000, dd, 30000);
            if n > 0 {
                (c.frame_rate_num, c.frame_rate_den) = (n as u32, d as u32);
            }
        }
        c.primaries = opt_u8(v.primaries);
        c.transfer = opt_u8(v.transfer);
        c.matrix = opt_u8(v.matrix);
        // Matroska Range: 1 broadcast, 2 full; 0 and 3 (derived) count as not stated.
        c.range = match v.range {
            Some(1) => 1,
            Some(2) => 2,
            _ => UNSET,
        };
        c.chroma_siting_h = opt_u8(v.siting_h);
        c.chroma_siting_v = opt_u8(v.siting_v);
        c.flag_interlaced = opt_u8(v.interlaced);
        c.field_order = opt_u8(v.field_order);
        let m = &v.mastering;
        if m[..8].iter().all(Option::is_some) {
            for (i, x) in m[..8].iter().enumerate() {
                c.mastering_primaries[i] =
                    (x.unwrap_or(0.0) * 50000.0).round().clamp(0.0, 65535.0) as u16;
            }
            c.mastering_max = (m[8].unwrap_or(0.0) * 10000.0)
                .round()
                .clamp(0.0, u32::MAX as f64) as u32;
            c.mastering_min = (m[9].unwrap_or(0.0) * 10000.0)
                .round()
                .clamp(0.0, u32::MAX as f64) as u32;
            c.has_mastering = 1;
        }
        if v.max_cll.is_some() || v.max_fall.is_some() {
            c.max_cll = v.max_cll.unwrap_or(0).min(65535) as u16;
            c.max_fall = v.max_fall.unwrap_or(0).min(65535) as u16;
            c.has_cll = 1;
        }
        Some((c, &t.dovi))
    }

    fn read_attachment(
        &mut self,
        ctx: &mut Ctx,
        track: usize,
        offset: u64,
        buf: &mut [u8],
    ) -> Result<usize> {
        let a = track
            .checked_sub(self.tracks.len())
            .and_then(|i| self.attachments.get(i))
            .ok_or(Error::Arg)?;
        if offset >= a.data_len {
            return Ok(0);
        }
        let n = (a.data_len - offset).min(buf.len() as u64) as usize;
        let got = ctx
            .reader
            .read_detached(a.data_pos + offset, &mut buf[..n])?;
        Ok(got)
    }
}

// ---- Header parsing helpers ----

/// The next Cluster ID from `from` on, the reader left there; None at the end of the source or past `stop`. Reads
/// straight through, a buffer at a time, as far as that Cluster.
fn find_cluster_id(r: &mut Reader, from: u64, stop: Option<u64>) -> Result<Option<u64>> {
    // Forward-only: a point behind what was read is gone; scan on from the nearest byte still reachable.
    let from = r.nearest_reachable(from);
    r.seek(from)?;
    loop {
        if stop.is_some_and(|e| r.pos() >= e) {
            return Ok(None);
        }
        // What is buffered first: Clusters close together each cost no read.
        let b = r.peek_buffered(CLUSTER_ID.len())?;
        if b.len() < CLUSTER_ID.len() {
            let left = b.len() as u64;
            r.skip(left)?;
            return Ok(None);
        }
        if let Some(i) = b.windows(4).position(|w| w == CLUSTER_ID) {
            r.skip(i as u64)?;
            return Ok(Some(r.pos()));
        }
        let step = (b.len() - 3) as u64;
        r.skip(step)?;
    }
}

/// The Timestamp of a Cluster, the reader at its data: one of the first elements, or it counts as missing.
fn cluster_time(r: &mut Reader, cluster: &Header) -> Result<Option<i64>> {
    for _ in 0..4 {
        if cluster.end().is_some_and(|end| r.pos() >= end) {
            break;
        }
        let e = match ebml::read_header(r) {
            Ok(Some(e)) => e,
            Ok(None) | Err(Error::Data) => break,
            Err(e) => return Err(e),
        };
        if e.id == id::TIMESTAMP {
            if e.size > 8 {
                break;
            }
            return match r.read_vec(e.size as usize) {
                Ok(b) => Ok(Some(ebml::uint(&b).min(1 << 53) as i64)),
                Err(Error::Eof) => Ok(None),
                Err(e) => Err(e),
            };
        }
        match e.end() {
            Some(end) if !is_level1(e.id) => r.seek(end)?,
            _ => break,
        }
    }
    Ok(None)
}

fn eof_is_data(e: Error) -> Error {
    if e == Error::Eof { Error::Data } else { e }
}

fn gcd_u128(a: u128, b: u128) -> u128 {
    if b == 0 { a } else { gcd_u128(b, a % b) }
}

fn ns_to_samples(ns: u64, rate: f64) -> u32 {
    (ns as f64 * rate / 1e9).round().clamp(0.0, u32::MAX as f64) as u32
}

/// The BlockAddIDType of ITU-T T.35 metadata, and the BlockAddID of HDR10+ in files without a mapping.
const T35: u64 = 4;

/// The one BlockMore a packet carries (bale_demux.h): the HDR10+ one (a T.35 ID, the SMPTE ST 2094-40 header of
/// codec draft 6.2.3), else the first. An ID mapped to T.35 becomes 4.
fn pick_addition(mut list: Vec<(u64, Vec<u8>)>, t35_ids: &[u64]) -> Option<(u64, Vec<u8>)> {
    const HDR10_PLUS: [u8; 6] = [0xB5, 0x00, 0x3C, 0x00, 0x01, 0x04];
    for (id, _) in &mut list {
        if t35_ids.contains(id) {
            *id = T35;
        }
    }
    let i = list
        .iter()
        .position(|(id, data)| *id == T35 && data.starts_with(&HDR10_PLUS))
        .unwrap_or(0);
    (i < list.len()).then(|| list.swap_remove(i))
}

fn inflate(data: &[u8], max: usize) -> Result<Vec<u8>> {
    use miniz_oxide::inflate::{TINFLStatus, decompress_to_vec_zlib_with_limit};
    decompress_to_vec_zlib_with_limit(data, max).map_err(|e| {
        if e.status == TINFLStatus::HasMoreOutput {
            Error::Limit
        } else {
            Error::Data
        }
    })
}

fn parse_seek_head(b: &[u8], out: &mut Vec<(u32, u64)>) -> Result<()> {
    for s in ebml::children(b) {
        let (sid, sv) = s?;
        if sid != id::SEEK {
            continue;
        }
        let (mut target, mut pos) = (0u32, None);
        for f in ebml::children(sv) {
            let (fid, v) = f?;
            match fid {
                id::SEEK_ID => target = ebml::uint(v) as u32,
                id::SEEK_POSITION => pos = Some(ebml::uint(v)),
                _ => {}
            }
        }
        if let Some(p) = pos
            && out.len() < 4096
        {
            out.push((target, p));
        }
    }
    Ok(())
}

/// The kind of stream FFmpeg 9.1 makes of a track, None when it makes none (measured with ffprobe): only the
/// types video, audio, subtitle and metadata (33), whose CodecID starts with the type's letter.
fn stream_kind(track_type: u64, codec_id: &str) -> Option<Kind> {
    let letter = codec_id.bytes().next()?;
    match track_type {
        1 => (letter == b'V').then_some(Kind::Video),
        2 => (letter == b'A').then_some(Kind::Audio),
        17 => matches!(letter, b'S' | b'D').then_some(Kind::Subtitle),
        // A metadata stream is what its codec is.
        33 => matches!(letter, b'S' | b'D').then(|| match codec::identify(codec_id, &[], 0).0 {
            0 => Kind::Data,
            _ => Kind::Subtitle,
        }),
        _ => None,
    }
}

/// ProjectionPoseRoll as av_display_rotation_get reports FFmpeg's display matrix (bale_demux.h): both count
/// counter-clockwise, in -180..=180. Only a plain rectangular picture turned about its own axis has one.
fn rotation(v: &VideoHdr) -> i32 {
    let Some(roll) = v.roll.filter(|r| r.is_finite() && r.abs() <= 360.0) else {
        return 0;
    };
    if v.projection != 0 || v.yaw_or_pitch {
        return 0;
    }
    match roll.round() as i32 {
        r if r > 180 => r - 360,
        r if r < -180 => r + 360,
        r => r,
    }
}

/// The sample aspect ratio of DisplayWidth, DisplayHeight and DisplayUnit, None = not stated. Pixels (unit 0)
/// default to the picture's own size; centimetres, inches and an aspect ratio (1 to 3) need both values; another
/// unit (4 = unknown) states nothing (RFC 9559 5.1.4.1.28.12 to .14, and FFmpeg 9.1 by ffprobe).
fn sample_aspect(v: &VideoHdr) -> Option<(u32, u32)> {
    let (dw, dh) = match v.display_unit {
        0 => (
            v.display_width.unwrap_or(v.width),
            v.display_height.unwrap_or(v.height),
        ),
        1..=3 => (v.display_width?, v.display_height?),
        _ => return None,
    };
    let n = dw as u128 * v.height as u128;
    let d = dh as u128 * v.width as u128;
    if n == 0 || d == 0 {
        return None;
    }
    let g = gcd_u128(n, d);
    Some((u32::try_from(n / g).ok()?, u32::try_from(d / g).ok()?))
}

/// One TrackEntry, None for a track that is no stream (see [`stream_kind`]): its blocks are skipped as an unknown
/// track's.
///
/// [`Error::Unsupported`] = the file has something only libavformat handles: the whole open is left to it.
fn parse_track(b: &[u8]) -> Result<Option<MkvTrack>> {
    let (mut track_type, mut codec_id) = (0, String::new());
    for c in ebml::children(b) {
        let (cid, v) = c?;
        match cid {
            id::TRACK_TYPE => track_type = ebml::uint(v),
            id::CODEC_ID => codec_id = ebml::string(v),
            _ => {}
        }
    }
    let Some(kind) = stream_kind(track_type, &codec_id) else {
        return Ok(None);
    };
    // Frames stored without their header (the ProRes frame atom) or in a shape of their own (WebVTT in WebM).
    if codec_id == "V_PRORES" || codec_id.starts_with("D_WEBVTT") {
        return Err(Error::Unsupported);
    }
    let mut t = MkvTrack {
        number: 0,
        kind,
        codec_id,
        codec_private: Vec::new(),
        default_duration_ns: None,
        codec_delay_ns: 0,
        seek_preroll_ns: 0,
        sample_rate: 8000.0,
        out_sample_rate: 0.0,
        channels: 1,
        bit_depth: None,
        video: None,
        encodings: Vec::new(),
        dovi: Vec::new(),
        t35_ids: Vec::new(),
        vorbis: None,
        delay_ticks: 0,
        delay_samples: 0,
        flags: (true, false, false, false, false, false),
        name: None,
        language: None,
    };
    // (order, scope, encoding)
    let mut encs: Vec<(u64, u64, Encoding)> = Vec::new();
    for c in ebml::children(b) {
        let (cid, v) = c?;
        match cid {
            id::TRACK_NUMBER => t.number = ebml::uint(v),
            id::FLAG_DEFAULT => t.flags.0 = v.is_empty() || ebml::uint(v) != 0,
            id::FLAG_FORCED => t.flags.1 = ebml::uint(v) != 0,
            id::FLAG_HEARING_IMPAIRED => t.flags.2 = ebml::uint(v) != 0,
            id::FLAG_VISUAL_IMPAIRED => t.flags.3 = ebml::uint(v) != 0,
            id::FLAG_ORIGINAL => t.flags.4 = ebml::uint(v) != 0,
            id::FLAG_COMMENTARY => t.flags.5 = ebml::uint(v) != 0,
            id::DEFAULT_DURATION => {
                t.default_duration_ns = Some(ebml::uint(v)).filter(|&d| d > 0 && d < 1 << 50)
            }
            id::NAME => t.name = Some(ebml::string(v)),
            id::LANGUAGE if !v.is_empty() => t.language = Some(ebml::string(v)),
            id::CODEC_PRIVATE => t.codec_private = v.to_vec(),
            id::CODEC_DELAY => t.codec_delay_ns = ebml::uint(v).min(1 << 50),
            id::TRACK_TIMESTAMP_SCALE if !v.is_empty() && ebml::float(v) != 1.0 => {
                return Err(Error::Unsupported);
            }
            id::SEEK_PRE_ROLL => t.seek_preroll_ns = ebml::uint(v).min(1 << 50),
            id::VIDEO => t.video = Some(parse_video(v)?),
            id::AUDIO => {
                for g in ebml::children(v) {
                    let (gid, gv) = g?;
                    match gid {
                        id::SAMPLING_FREQUENCY => t.sample_rate = ebml::float(gv),
                        id::OUTPUT_SAMPLING_FREQUENCY => t.out_sample_rate = ebml::float(gv),
                        id::CHANNELS if !gv.is_empty() => t.channels = ebml::uint(gv),
                        id::BIT_DEPTH => t.bit_depth = Some(ebml::uint(gv)),
                        _ => {}
                    }
                }
                if !(t.sample_rate.is_finite() && t.sample_rate > 0.0 && t.sample_rate < 1e7) {
                    t.sample_rate = 8000.0;
                }
            }
            id::CONTENT_ENCODINGS => {
                for ce in ebml::children(v) {
                    let (ceid, cev) = ce?;
                    if ceid != id::CONTENT_ENCODING {
                        continue;
                    }
                    let (mut order, mut scope, mut kind, mut algo, mut settings) =
                        (0u64, 1u64, 0u64, 0u64, Vec::new());
                    for g in ebml::children(cev) {
                        let (gid, gv) = g?;
                        match gid {
                            id::CONTENT_ENCODING_ORDER => order = ebml::uint(gv),
                            id::CONTENT_ENCODING_SCOPE if !gv.is_empty() => scope = ebml::uint(gv),
                            id::CONTENT_ENCODING_TYPE => kind = ebml::uint(gv),
                            id::CONTENT_COMPRESSION => {
                                for h in ebml::children(gv) {
                                    let (hid, hv) = h?;
                                    match hid {
                                        id::CONTENT_COMP_ALGO => algo = ebml::uint(hv),
                                        id::CONTENT_COMP_SETTINGS => settings = hv.to_vec(),
                                        _ => {}
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                    let enc = match (kind, algo) {
                        (0, 3) => Encoding::HeaderStrip(settings),
                        (0, 0) => Encoding::Zlib,
                        // Encryption, bzlib, lzo1x.
                        _ => return Err(Error::Unsupported),
                    };
                    encs.push((order, scope, enc));
                }
            }
            id::BLOCK_ADDITION_MAPPING => {
                let (mut ty, mut value, mut extra) = (0u64, None, &[][..]);
                for g in ebml::children(v) {
                    let (gid, gv) = g?;
                    match gid {
                        id::BLOCK_ADD_ID_VALUE => value = Some(ebml::uint(gv)),
                        id::BLOCK_ADD_ID_TYPE => ty = ebml::uint(gv),
                        id::BLOCK_ADD_ID_EXTRA_DATA => extra = gv,
                        _ => {}
                    }
                }
                if let Some(value) = value.filter(|_| ty == T35) {
                    t.t35_ids.push(value);
                }
                // dvcC / dvvC: the Dolby Vision configuration record.
                if (ty == 0x6476_6343 || ty == 0x6476_7643)
                    && t.dovi.is_empty()
                    && extra.len() <= 1024
                {
                    t.dovi = extra.to_vec();
                }
            }
            _ => {}
        }
    }
    // Decoding order: highest ContentEncodingOrder first.
    encs.sort_by_key(|a| std::cmp::Reverse(a.0));
    for (_, scope, enc) in &encs {
        if scope & 2 != 0 {
            t.codec_private = match enc {
                Encoding::HeaderStrip(p) => [p.as_slice(), t.codec_private.as_slice()].concat(),
                Encoding::Zlib => inflate(&t.codec_private, 16 << 20)?,
            };
        }
    }
    t.encodings = encs
        .into_iter()
        .filter(|e| e.1 & 1 != 0)
        .map(|e| e.2)
        .collect();
    if t.kind == Kind::Audio {
        t.delay_samples = ns_to_samples(t.codec_delay_ns, t.output_rate());
        if t.codec_id == "A_VORBIS" {
            t.vorbis = codec::VorbisDur::from_codec_private(&t.codec_private);
        }
    } else {
        t.video = t.video.filter(|_| t.kind == Kind::Video);
        // bale_demux has no cropping to report.
        if t.video.as_ref().is_some_and(|v| v.cropped) {
            return Err(Error::Unsupported);
        }
    }
    Ok(Some(t))
}

fn parse_video(b: &[u8]) -> Result<VideoHdr> {
    let mut v = VideoHdr::default();
    for c in ebml::children(b) {
        let (cid, x) = c?;
        match cid {
            id::PIXEL_WIDTH => v.width = ebml::uint(x),
            id::PIXEL_HEIGHT => v.height = ebml::uint(x),
            id::PIXEL_CROP_BOTTOM
            | id::PIXEL_CROP_TOP
            | id::PIXEL_CROP_LEFT
            | id::PIXEL_CROP_RIGHT => v.cropped |= ebml::uint(x) != 0,
            id::DISPLAY_WIDTH if !x.is_empty() => v.display_width = Some(ebml::uint(x)),
            id::DISPLAY_HEIGHT if !x.is_empty() => v.display_height = Some(ebml::uint(x)),
            id::DISPLAY_UNIT => v.display_unit = ebml::uint(x),
            id::FLAG_INTERLACED => v.interlaced = Some(ebml::uint(x)),
            id::FIELD_ORDER => v.field_order = Some(ebml::uint(x)),
            id::PROJECTION => {
                for p in ebml::children(x) {
                    let (pid, pv) = p?;
                    match pid {
                        id::PROJECTION_TYPE => v.projection = ebml::uint(pv),
                        id::PROJECTION_POSE_YAW | id::PROJECTION_POSE_PITCH => {
                            v.yaw_or_pitch |= ebml::float(pv) != 0.0
                        }
                        id::PROJECTION_POSE_ROLL => v.roll = Some(ebml::float(pv)),
                        _ => {}
                    }
                }
            }
            id::COLOUR => {
                for g in ebml::children(x) {
                    let (gid, gv) = g?;
                    match gid {
                        id::MATRIX_COEFFICIENTS => v.matrix = Some(ebml::uint(gv)),
                        id::CHROMA_SITING_HORZ => v.siting_h = Some(ebml::uint(gv)),
                        id::CHROMA_SITING_VERT => v.siting_v = Some(ebml::uint(gv)),
                        id::RANGE => v.range = Some(ebml::uint(gv)),
                        id::TRANSFER_CHARACTERISTICS => v.transfer = Some(ebml::uint(gv)),
                        id::PRIMARIES => v.primaries = Some(ebml::uint(gv)),
                        id::MAX_CLL => v.max_cll = Some(ebml::uint(gv)),
                        id::MAX_FALL => v.max_fall = Some(ebml::uint(gv)),
                        id::MASTERING_METADATA => {
                            for m in ebml::children(gv) {
                                let (mid, mv) = m?;
                                // PrimaryR/G/B Chromaticity X/Y, WhitePoint X/Y, LuminanceMax, LuminanceMin.
                                if (0x55D1..=0x55DA).contains(&mid) {
                                    let f = ebml::float(mv);
                                    if f.is_finite() && f >= 0.0 {
                                        v.mastering[(mid - 0x55D1) as usize] = Some(f);
                                    }
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    Ok(v)
}

/// After a seek FFmpeg's TrueHD/MLP parser starts out of sync: it outputs nothing until an access unit with a
/// major sync, which then carries the pts, dts and byte position of the first frame read after the seek
/// (measured with 9.1 on Matroska TrueHD). A frame that does not come is not waited for past MLP_WAIT_MAX frames
/// (major syncs are at most 128 access units apart).
#[derive(Clone, Copy, Debug, Default)]
struct MlpWait {
    first: Option<(i64, i64, i64)>,
    dropped: u32,
}

const MLP_WAIT_MAX: u32 = 1024;

/// A block's duration from DefaultDuration (ns per frame) times its frames, in TimestampScale ticks. FFmpeg 9.1
/// rescales to the track time base rounding to the nearest tick, halves away from zero (24000/1001 fps at 1 ms:
/// 42, not the 41 truncating gave in 9.0).
fn default_block_duration(default_ns: u64, frames: i128, timestamp_scale: u64) -> i64 {
    let scale = timestamp_scale.max(1) as i128;
    let ns = default_ns as i128 * frames;
    ((ns + scale / 2) / scale).min(i64::MAX as i128) as i64
}
