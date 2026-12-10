//! Debug audio tap (include/bale_audio_tap.h, ABI 1): records decoded PCM at two points of Bale's playback so an
//! agent can check the audio on the console without anyone listening.
//!
//! - [`PRE`]: the FFmpegInteropX fork's wrapper calls [`bale_audio_tap_write`] with the PCM it hands to Media
//!   Foundation.
//! - [`POST`]: `effect` (debug-probes only) is an audio effect MFT that bale_gpu inserts into its media engine; it
//!   passes every sample through unchanged and copies it here, after Media Foundation's own decoders (Dolby).
//!
//! The writer side (`bale_audio_tap_abi_version`, `_armed`, `_write`, `_event`) is exported by every build: the fork
//! resolves it with `GetProcAddress` and tests [`bale_audio_tap_armed`] per block, one atomic load. Only debug-probes
//! builds export the app side (`_arm`, `_state`, `_stop`, `_take_wav`, `_take_log`, `_disarm`, `_effect`), so a
//! release build can never arm a capture and every write returns [`E_NOT_ARMED`] after that load.
//!
//! A capture is a stop-when-full buffer (the first N seconds after arm, not the last N): it is preallocated at arm
//! for `seconds` of 8 channels at 48 kHz (the console's 7.1 mix; 30 s is ~46 MB, debug only, inside the 3328 MiB app
//! pool), the first block fixes its format and so how many frames fit, and it ends when full. The event list is
//! preallocated too ([`MAX_EVENTS`]), so no write allocates after arm; each write copies its block once, O(frames),
//! under the point's lock (held only for that copy). Disarm frees everything.

use std::fmt::Write as _;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

#[cfg(all(windows, feature = "debug-probes"))]
pub(crate) mod effect;

pub const ABI_VERSION: u32 = 1;

/// Point 1: the PCM the wrapper hands to Media Foundation.
pub const PRE: u32 = 1;
/// Point 2: bale_gpu's effect inside the media engine, right before the audio renderer.
pub const POST: u32 = 2;

/// Seek or flush: the next block's pts restarts (no gap is reported across it).
pub const EVENT_DISCONTINUITY: u32 = 1;
/// Audio track switch (a feed or a Media Foundation switch).
pub const EVENT_SWITCH: u32 = 2;

/// A block without a timestamp: no gap check, the expected pts carries on from the frames.
pub const PTS_NONE: i64 = i64::MIN;
/// A writer that doesn't know the container stream (the POST effect).
pub const STREAM_UNKNOWN: u32 = u32::MAX;

/// Results (0 is success).
pub const E_NOT_ARMED: i32 = -1;
pub const E_ARG: i32 = -2;
/// The block's format differs from the capture's: the capture ended (logged).
pub const E_FORMAT: i32 = -3;
/// The capture is full: the block was cut (or dropped) and the capture ended.
pub const E_FULL: i32 = -4;
/// Nothing was captured, so there is no WAV.
pub const E_EMPTY: i32 = -5;
/// The caller's buffer is too small; `*size` holds the bytes needed.
pub const E_SPACE: i32 = -6;
/// Arm couldn't reserve the buffer.
pub const E_MEMORY: i32 = -7;

/// Capture status ([`State::status`]).
pub const STATUS_IDLE: u32 = 0;
pub const STATUS_ARMED: u32 = 1;
pub const STATUS_FULL: u32 = 2;
pub const STATUS_STOPPED: u32 = 3;
pub const STATUS_FORMAT_CHANGED: u32 = 4;

pub const MAX_SECONDS: u32 = 30;
/// The preallocation's shape: 8 channels at 48 kHz per requested second.
pub const PREALLOC_CHANNELS: u32 = 8;
pub const PREALLOC_RATE: u32 = 48_000;
/// Formats a write accepts (WAVEFORMATEXTENSIBLE carries up to 18 speaker bits; 32 bounds odd layouts).
pub const MAX_CHANNELS: u32 = 32;
pub const MAX_RATE: u32 = 768_000;
/// Events kept per capture (blocks aren't events: gaps, discontinuities, switches, errors); later ones are only counted.
pub const MAX_EVENTS: usize = 16_384;

/// Capture state for the app, filled by [`bale_audio_tap_state`]. Plain C layout (`BaleAudioTapState`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BaleAudioTapState {
    /// 1 while a capture records.
    pub armed: u32,
    /// `STATUS_*`.
    pub status: u32,
    /// The capture's format, 0 until the first block.
    pub channels: u32,
    pub sample_rate: u32,
    pub channel_mask: u64,
    pub frames: u64,
    /// Frames that fit, 0 until the first block fixes the format.
    pub capacity_frames: u64,
    pub requested_seconds: u32,
    pub blocks: u32,
    pub gaps: u32,
    pub discontinuities: u32,
    pub switches: u32,
    pub errors: u32,
    pub events: u32,
    pub events_lost: u32,
    /// [`PTS_NONE`] until a block with a pts.
    pub first_pts_100ns: i64,
    pub last_pts_100ns: i64,
}

/// What a write is about to copy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Format {
    channels: u32,
    sample_rate: u32,
    channel_mask: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Gap,
    Discontinuity,
    Switch,
    /// Bad arguments while armed (a = frames, b = channels, c = sample rate).
    BadArgs,
    /// a = channels, b = sample rate, c = channel mask of the refused block.
    FormatChanged,
    /// a = frames dropped from the block that didn't fit.
    Full,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Kind::Gap => "gap",
            Kind::Discontinuity => "discontinuity",
            Kind::Switch => "switch",
            Kind::BadArgs => "bad_args",
            Kind::FormatChanged => "format_changed",
            Kind::Full => "full",
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Event {
    kind: Kind,
    pts: i64,
    /// Frame offset into the capture (the WAV) where it happened.
    offset: u64,
    frames: u32,
    stream: u32,
    a: i64,
    b: i64,
    c: u64,
}

struct Capture {
    requested_seconds: u32,
    status: u32,
    samples: Vec<f32>,
    format: Option<Format>,
    capacity_frames: u64,
    events: Vec<Event>,
    events_lost: u32,
    blocks: u32,
    gaps: u32,
    discontinuities: u32,
    switches: u32,
    errors: u32,
    /// The pts the next block should carry, from the last block's pts and frames.
    expected_pts: Option<i64>,
    first_pts: i64,
    /// The capture frame where the block carrying `first_pts` started.
    first_pts_offset: u64,
    last_pts: i64,
}

impl Capture {
    fn new(seconds: u32) -> Option<Self> {
        let length = seconds as usize * PREALLOC_CHANNELS as usize * PREALLOC_RATE as usize;
        let mut samples = Vec::new();
        samples.try_reserve_exact(length).ok()?;
        let mut events = Vec::new();
        events.try_reserve_exact(MAX_EVENTS).ok()?;
        Some(Self {
            requested_seconds: seconds,
            status: STATUS_ARMED,
            samples,
            format: None,
            capacity_frames: 0,
            events,
            events_lost: 0,
            blocks: 0,
            gaps: 0,
            discontinuities: 0,
            switches: 0,
            errors: 0,
            expected_pts: None,
            first_pts: PTS_NONE,
            first_pts_offset: 0,
            last_pts: PTS_NONE,
        })
    }

    fn frames(&self) -> u64 {
        self.format
            .map_or(0, |f| (self.samples.len() / f.channels as usize) as u64)
    }

    #[allow(clippy::too_many_arguments)]
    fn push(&mut self, kind: Kind, pts: i64, frames: u32, stream: u32, a: i64, b: i64, c: u64) {
        let offset = self.frames();
        if self.events.len() < self.events.capacity() {
            self.events.push(Event {
                kind,
                pts,
                offset,
                frames,
                stream,
                a,
                b,
                c,
            });
        } else {
            self.events_lost = self.events_lost.saturating_add(1);
        }
    }

    fn state(&self, armed: bool) -> BaleAudioTapState {
        let format = self.format.unwrap_or(Format {
            channels: 0,
            sample_rate: 0,
            channel_mask: 0,
        });
        BaleAudioTapState {
            armed: u32::from(armed),
            status: self.status,
            channels: format.channels,
            sample_rate: format.sample_rate,
            channel_mask: format.channel_mask,
            frames: self.frames(),
            capacity_frames: self.capacity_frames,
            requested_seconds: self.requested_seconds,
            blocks: self.blocks,
            gaps: self.gaps,
            discontinuities: self.discontinuities,
            switches: self.switches,
            errors: self.errors,
            events: self.events.len() as u32,
            events_lost: self.events_lost,
            first_pts_100ns: self.first_pts,
            last_pts_100ns: self.last_pts,
        }
    }
}

struct Point {
    armed: AtomicBool,
    capture: Mutex<Option<Capture>>,
}

impl Point {
    const fn new() -> Self {
        Self {
            armed: AtomicBool::new(false),
            capture: Mutex::new(None),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Option<Capture>> {
        self.capture.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

static POINTS: [Point; 2] = [Point::new(), Point::new()];

fn point(index: u32) -> Option<&'static Point> {
    match index {
        PRE => Some(&POINTS[0]),
        POST => Some(&POINTS[1]),
        _ => None,
    }
}

/// Whether a capture records at `index`: one atomic load.
pub fn armed(index: u32) -> bool {
    point(index).is_some_and(|p| p.armed.load(Ordering::Acquire))
}

/// 100 ns units of `frames` at `rate`, rounded.
/// Gap tolerance on top of one sample: container timestamps rounded to 1 ms.
pub const GAP_TOLERANCE_100NS: i64 = 10_000;

fn sample_100ns_ceil(rate: u32) -> i64 {
    i64::from(10_000_000u32.div_ceil(rate))
}

fn duration_100ns(frames: u64, rate: u32) -> i64 {
    ((u128::from(frames) * 10_000_000 + u128::from(rate) / 2) / u128::from(rate)) as i64
}

/// Writes one block: `fill` gets the destination for the first `n` frames (`n * channels` samples, `n` <= `frames`)
/// and must fill all of it. Used by [`bale_audio_tap_write`] (a float copy) and the POST effect (a copy or a
/// conversion from integer PCM), so neither needs a scratch buffer.
#[allow(clippy::too_many_arguments)]
pub(crate) fn write_with(
    index: u32,
    frames: u32,
    channels: u32,
    sample_rate: u32,
    channel_mask: u64,
    pts: i64,
    stream: u32,
    fill: impl FnOnce(&mut [f32], usize),
) -> i32 {
    let Some(point) = point(index) else {
        return E_ARG;
    };
    if !point.armed.load(Ordering::Acquire) {
        return E_NOT_ARMED;
    }
    let mut guard = point.lock();
    let Some(capture) = guard.as_mut() else {
        return E_NOT_ARMED;
    };
    if capture.status != STATUS_ARMED {
        return E_NOT_ARMED;
    }
    if channels == 0 || channels > MAX_CHANNELS || sample_rate == 0 || sample_rate > MAX_RATE {
        capture.errors = capture.errors.saturating_add(1);
        capture.push(
            Kind::BadArgs,
            pts,
            frames,
            stream,
            i64::from(frames),
            i64::from(channels),
            u64::from(sample_rate),
        );
        return E_ARG;
    }
    if frames == 0 {
        return 0;
    }
    let format = Format {
        channels,
        sample_rate,
        channel_mask,
    };
    match capture.format {
        None => {
            capture.format = Some(format);
            let fit = (capture.samples.capacity() / channels as usize) as u64;
            let wanted = u64::from(capture.requested_seconds) * u64::from(sample_rate);
            capture.capacity_frames = fit.min(wanted);
        }
        Some(current) if current != format => {
            capture.errors = capture.errors.saturating_add(1);
            capture.push(
                Kind::FormatChanged,
                pts,
                frames,
                stream,
                i64::from(channels),
                i64::from(sample_rate),
                channel_mask,
            );
            capture.status = STATUS_FORMAT_CHANGED;
            point.armed.store(false, Ordering::Release);
            return E_FORMAT;
        }
        Some(_) => {}
    }
    let duration = duration_100ns(u64::from(frames), sample_rate);
    if pts != PTS_NONE {
        // Containers round timestamps (MKV to 1 ms), so a block may start up to 1 ms off its exact time. The chain
        // restarts from each block's own pts, so that rounding never accumulates.
        let tolerance = GAP_TOLERANCE_100NS + sample_100ns_ceil(sample_rate);
        if let Some(expected) = capture.expected_pts
            && (pts - expected).abs() > tolerance
        {
            capture.gaps = capture.gaps.saturating_add(1);
            capture.push(Kind::Gap, pts, frames, stream, expected, pts - expected, 0);
        }
        if capture.first_pts == PTS_NONE {
            capture.first_pts = pts;
            capture.first_pts_offset = capture.frames();
        }
        capture.last_pts = pts;
        capture.expected_pts = Some(pts + duration);
    } else if let Some(expected) = capture.expected_pts {
        capture.expected_pts = Some(expected + duration);
    }
    // Blocks are only counted: one event per write would fill the list within seconds (TrueHD writes 40 frames).
    capture.blocks = capture.blocks.saturating_add(1);

    let captured = capture.frames();
    let room = capture.capacity_frames.saturating_sub(captured);
    let copy = u64::from(frames).min(room) as usize;
    if copy > 0 {
        let start = capture.samples.len();
        // Within the capacity reserved at arm: no allocation.
        capture
            .samples
            .resize(start + copy * channels as usize, 0.0);
        fill(&mut capture.samples[start..], copy);
    }
    if capture.frames() >= capture.capacity_frames {
        let dropped = u64::from(frames) - copy as u64;
        capture.push(Kind::Full, pts, frames, stream, dropped as i64, 0, 0);
        capture.status = STATUS_FULL;
        point.armed.store(false, Ordering::Release);
        if dropped > 0 {
            return E_FULL;
        }
    }
    0
}

/// [`bale_audio_tap_event`] without the C ABI.
pub(crate) fn event(index: u32, kind: u32, pts: i64, stream: u32) -> i32 {
    let Some(point) = point(index) else {
        return E_ARG;
    };
    if !point.armed.load(Ordering::Acquire) {
        return E_NOT_ARMED;
    }
    let mut guard = point.lock();
    let Some(capture) = guard.as_mut() else {
        return E_NOT_ARMED;
    };
    if capture.status != STATUS_ARMED {
        return E_NOT_ARMED;
    }
    let kind = match kind {
        EVENT_DISCONTINUITY => {
            capture.discontinuities = capture.discontinuities.saturating_add(1);
            Kind::Discontinuity
        }
        EVENT_SWITCH => {
            capture.switches = capture.switches.saturating_add(1);
            Kind::Switch
        }
        _ => return E_ARG,
    };
    capture.push(kind, pts, 0, stream, 0, 0, 0);
    // The next block's pts restarts: no gap across the event.
    capture.expected_pts = None;
    0
}

/// Arms `index` for `seconds` (1..=30), replacing (and freeing) any earlier capture there.
#[cfg_attr(not(any(test, feature = "debug-probes")), allow(dead_code))]
pub(crate) fn arm(index: u32, seconds: u32) -> i32 {
    let Some(point) = point(index) else {
        return E_ARG;
    };
    if !(1..=MAX_SECONDS).contains(&seconds) {
        return E_ARG;
    }
    point.armed.store(false, Ordering::Release);
    let mut guard = point.lock();
    // The old capture goes first, so the two never coexist in the app's memory.
    *guard = None;
    let Some(capture) = Capture::new(seconds) else {
        return E_MEMORY;
    };
    *guard = Some(capture);
    point.armed.store(true, Ordering::Release);
    0
}

#[cfg_attr(not(any(test, feature = "debug-probes")), allow(dead_code))]
pub(crate) fn state(index: u32) -> Option<BaleAudioTapState> {
    let point = point(index)?;
    let guard = point.lock();
    Some(guard.as_ref().map_or_else(BaleAudioTapState::default, |c| {
        c.state(point.armed.load(Ordering::Acquire))
    }))
}

/// Ends recording at `index` and keeps the data (a capture that already ended keeps its status).
#[cfg_attr(not(any(test, feature = "debug-probes")), allow(dead_code))]
pub(crate) fn stop(index: u32) -> i32 {
    let Some(point) = point(index) else {
        return E_ARG;
    };
    point.armed.store(false, Ordering::Release);
    if let Some(capture) = point.lock().as_mut()
        && capture.status == STATUS_ARMED
    {
        capture.status = STATUS_STOPPED;
    }
    0
}

/// Frees the capture at `index`.
#[cfg_attr(not(any(test, feature = "debug-probes")), allow(dead_code))]
pub(crate) fn disarm(index: u32) -> i32 {
    let Some(point) = point(index) else {
        return E_ARG;
    };
    point.armed.store(false, Ordering::Release);
    *point.lock() = None;
    0
}

/// KSDATAFORMAT_SUBTYPE_IEEE_FLOAT in WAVEFORMATEXTENSIBLE byte order.
const SUBTYPE_IEEE_FLOAT: [u8; 16] = [
    0x03, 0x00, 0x00, 0x00, 0x00, 0x00, 0x10, 0x00, 0x80, 0x00, 0x00, 0xaa, 0x00, 0x38, 0x9b, 0x71,
];
/// RIFF + fmt (WAVEFORMATEXTENSIBLE, 40 bytes) + fact + data headers.
pub const WAV_HEADER_BYTES: usize = 12 + 8 + 40 + 12 + 8;

/// The WAV the capture at `index` makes (WAVE_FORMAT_EXTENSIBLE, float32, the stream's channel mask), written into
/// `out` when it is big enough. Stops the capture first. Returns the size, or `E_EMPTY`.
#[cfg_attr(not(any(test, feature = "debug-probes")), allow(dead_code))]
pub(crate) fn take_wav(index: u32, out: Option<&mut [u8]>) -> Result<usize, i32> {
    let point = point(index).ok_or(E_ARG)?;
    stop(index);
    let guard = point.lock();
    let capture = guard.as_ref().ok_or(E_EMPTY)?;
    let format = capture.format.ok_or(E_EMPTY)?;
    if capture.samples.is_empty() {
        return Err(E_EMPTY);
    }
    let data_bytes = capture.samples.len() * 4;
    let size = WAV_HEADER_BYTES + data_bytes;
    let Some(out) = out else {
        return Ok(size);
    };
    if out.len() < size {
        return Ok(size);
    }
    let block_align = format.channels * 4;
    let mut header = Vec::with_capacity(WAV_HEADER_BYTES);
    header.extend_from_slice(b"RIFF");
    header.extend_from_slice(&((size - 8) as u32).to_le_bytes());
    header.extend_from_slice(b"WAVEfmt ");
    header.extend_from_slice(&40u32.to_le_bytes());
    header.extend_from_slice(&0xFFFEu16.to_le_bytes());
    header.extend_from_slice(&(format.channels as u16).to_le_bytes());
    header.extend_from_slice(&format.sample_rate.to_le_bytes());
    header.extend_from_slice(&(format.sample_rate * block_align).to_le_bytes());
    header.extend_from_slice(&(block_align as u16).to_le_bytes());
    header.extend_from_slice(&32u16.to_le_bytes());
    header.extend_from_slice(&22u16.to_le_bytes());
    header.extend_from_slice(&32u16.to_le_bytes());
    // dwChannelMask is 32 bits; FFmpeg's wider AV_CH bits have no WAVE speaker.
    header.extend_from_slice(&(format.channel_mask as u32).to_le_bytes());
    header.extend_from_slice(&SUBTYPE_IEEE_FLOAT);
    header.extend_from_slice(b"fact");
    header.extend_from_slice(&4u32.to_le_bytes());
    header.extend_from_slice(&(capture.frames() as u32).to_le_bytes());
    header.extend_from_slice(b"data");
    header.extend_from_slice(&(data_bytes as u32).to_le_bytes());
    debug_assert_eq!(header.len(), WAV_HEADER_BYTES);
    out[..WAV_HEADER_BYTES].copy_from_slice(&header);
    for (chunk, sample) in out[WAV_HEADER_BYTES..size]
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(&capture.samples)
    {
        chunk.copy_from_slice(&sample.to_le_bytes());
    }
    Ok(size)
}

fn status_name(status: u32) -> &'static str {
    match status {
        STATUS_ARMED => "armed",
        STATUS_FULL => "full",
        STATUS_STOPPED => "stopped",
        STATUS_FORMAT_CHANGED => "format_changed",
        _ => "idle",
    }
}

fn point_name(index: u32) -> &'static str {
    if index == PRE { "pre" } else { "post" }
}

fn json_pts(text: &mut String, pts: i64) {
    if pts == PTS_NONE {
        text.push_str("null");
    } else {
        let _ = write!(text, "{pts}");
    }
}

/// The capture's JSON event log (schema in include/bale_audio_tap.h). Stops the capture first. Numbers and fixed
/// names only: no titles, URLs or paths.
#[cfg_attr(not(any(test, feature = "debug-probes")), allow(dead_code))]
pub(crate) fn take_log(index: u32) -> Result<String, i32> {
    let point = point(index).ok_or(E_ARG)?;
    stop(index);
    let guard = point.lock();
    let mut text = String::new();
    let _ = write!(
        text,
        "{{\"abi\":{ABI_VERSION},\"point\":\"{}\",",
        point_name(index)
    );
    let Some(capture) = guard.as_ref() else {
        text.push_str("\"status\":\"idle\",\"format\":null,\"start_pts_100ns\":0,\"events\":[]}\n");
        return Ok(text);
    };
    let state = capture.state(false);
    let rate = capture.format.map_or(0, |f| f.sample_rate);
    let at = |offset: u64| {
        if rate == 0 {
            0
        } else {
            duration_100ns(offset, rate)
        }
    };
    // The pts of capture sample 0: from the first block with a pts, back by the frames before it; 0 (a timeline from
    // the capture's start) when no block had one. Events without a pts get start + their offset, marked estimated.
    let start = if capture.first_pts == PTS_NONE {
        0
    } else {
        capture.first_pts - at(capture.first_pts_offset)
    };
    let _ = write!(
        text,
        "\"status\":\"{}\",\"requested_seconds\":{},",
        status_name(capture.status),
        capture.requested_seconds
    );
    match capture.format {
        Some(f) => {
            let _ = write!(
                text,
                "\"format\":{{\"channels\":{},\"sample_rate\":{},\"channel_mask\":{},\"sample_format\":\"float32\"}},",
                f.channels, f.sample_rate, f.channel_mask
            );
        }
        None => text.push_str("\"format\":null,"),
    }
    let _ = write!(
        text,
        "\"frames\":{},\"capacity_frames\":{},\"first_pts_100ns\":",
        state.frames, state.capacity_frames
    );
    json_pts(&mut text, capture.first_pts);
    text.push_str(",\"last_pts_100ns\":");
    json_pts(&mut text, capture.last_pts);
    let _ = write!(
        text,
        ",\"start_pts_100ns\":{start},\"start_pts_estimated\":{}",
        capture.first_pts == PTS_NONE
    );
    let _ = write!(
        text,
        ",\"counts\":{{\"blocks\":{},\"gaps\":{},\"discontinuities\":{},\"switches\":{},\"errors\":{},\"events\":{},\"events_lost\":{}}},\"events\":[",
        capture.blocks,
        capture.gaps,
        capture.discontinuities,
        capture.switches,
        capture.errors,
        capture.events.len(),
        capture.events_lost
    );
    for (i, e) in capture.events.iter().enumerate() {
        if i > 0 {
            text.push(',');
        }
        let _ = write!(
            text,
            "\n{{\"kind\":\"{}\",\"offset\":{},\"pts_100ns\":",
            e.kind.name(),
            e.offset
        );
        if e.pts == PTS_NONE {
            let _ = write!(text, "{},\"pts_estimated\":true", start + at(e.offset));
        } else {
            let _ = write!(text, "{}", e.pts);
        }
        if e.stream == STREAM_UNKNOWN {
            text.push_str(",\"stream\":null");
        } else {
            let _ = write!(text, ",\"stream\":{}", e.stream);
        }
        match e.kind {
            Kind::Gap => {
                let _ = write!(
                    text,
                    ",\"frames\":{},\"expected_pts_100ns\":{},\"delta_100ns\":{}",
                    e.frames, e.a, e.b
                );
            }
            Kind::Discontinuity | Kind::Switch => {}
            Kind::BadArgs => {
                let _ = write!(
                    text,
                    ",\"frames\":{},\"channels\":{},\"sample_rate\":{}",
                    e.a, e.b, e.c
                );
            }
            Kind::FormatChanged => {
                let _ = write!(
                    text,
                    ",\"frames\":{},\"channels\":{},\"sample_rate\":{},\"channel_mask\":{}",
                    e.frames, e.a, e.b, e.c
                );
            }
            Kind::Full => {
                let _ = write!(text, ",\"frames\":{},\"dropped_frames\":{}", e.frames, e.a);
            }
        }
        text.push('}');
    }
    text.push_str("\n]}\n");
    Ok(text)
}

// ---- C ABI: the writer side, every build ----

/// Returns the audio tap ABI version (1).
#[unsafe(no_mangle)]
pub extern "C" fn bale_audio_tap_abi_version() -> u32 {
    ABI_VERSION
}

/// Nonzero while a capture is armed on `point`: one atomic load.
#[unsafe(no_mangle)]
pub extern "C" fn bale_audio_tap_armed(point: u32) -> i32 {
    i32::from(armed(point))
}

/// Copies `frames` interleaved float32 frames into `point`'s capture.
///
/// # Safety
/// `pcm` must point to `frames * channels` readable floats when `frames > 0` and the call isn't refused first.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_audio_tap_write(
    point: u32,
    pcm: *const f32,
    frames: u32,
    channels: u32,
    sample_rate: u32,
    channel_mask: u64,
    pts_100ns: i64,
    stream_index: u32,
) -> i32 {
    if !armed(point) {
        return if self::point(point).is_some() {
            E_NOT_ARMED
        } else {
            E_ARG
        };
    }
    if pcm.is_null() && frames > 0 {
        return E_ARG;
    }
    catch_unwind(AssertUnwindSafe(|| {
        write_with(
            point,
            frames,
            channels,
            sample_rate,
            channel_mask,
            pts_100ns,
            stream_index,
            |dst, copy| {
                let length = copy * channels as usize;
                // SAFETY: the caller guarantees `frames * channels` readable floats; `copy <= frames`.
                let src = unsafe { std::slice::from_raw_parts(pcm, length) };
                dst.copy_from_slice(src);
            },
        )
    }))
    .unwrap_or(E_ARG)
}

/// Records a discontinuity or switch event (`kind`) on `point`.
#[unsafe(no_mangle)]
pub extern "C" fn bale_audio_tap_event(
    point: u32,
    kind: u32,
    pts_100ns: i64,
    stream_index: u32,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        event(point, kind, pts_100ns, stream_index)
    }))
    .unwrap_or(E_ARG)
}

// ---- C ABI: the app side, debug-probes builds only ----

/// Arms `point` for `seconds` (1..=30); replaces and frees an earlier capture there.
#[cfg(feature = "debug-probes")]
#[unsafe(no_mangle)]
pub extern "C" fn bale_audio_tap_arm(point: u32, seconds: u32) -> i32 {
    catch_unwind(AssertUnwindSafe(|| arm(point, seconds))).unwrap_or(E_MEMORY)
}

/// Fills `*out` with `point`'s capture state (zeros when there is none).
///
/// # Safety
/// `out` must be null or writable.
#[cfg(feature = "debug-probes")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_audio_tap_state(point: u32, out: *mut BaleAudioTapState) -> i32 {
    if out.is_null() {
        return E_ARG;
    }
    match catch_unwind(AssertUnwindSafe(|| state(point))) {
        Ok(Some(value)) => {
            // SAFETY: the caller guarantees `out` is writable.
            unsafe { out.write(value) };
            0
        }
        _ => E_ARG,
    }
}

/// Ends recording on `point`, keeping the data.
#[cfg(feature = "debug-probes")]
#[unsafe(no_mangle)]
pub extern "C" fn bale_audio_tap_stop(point: u32) -> i32 {
    catch_unwind(AssertUnwindSafe(|| stop(point))).unwrap_or(E_ARG)
}

/// Writes `point`'s capture as a WAV into `out` (stopping it first). `*size` gets the WAV's size; with a null or
/// smaller `out` nothing is written and the result is `E_SPACE` (call again with that many bytes).
///
/// # Safety
/// `size` must be writable; `out` must be null or point to `capacity` writable bytes.
#[cfg(feature = "debug-probes")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_audio_tap_take_wav(
    point: u32,
    out: *mut u8,
    capacity: u64,
    size: *mut u64,
) -> i32 {
    if size.is_null() {
        return E_ARG;
    }
    let buffer = if out.is_null() {
        None
    } else {
        // SAFETY: the caller guarantees `capacity` writable bytes at `out`.
        Some(unsafe { std::slice::from_raw_parts_mut(out, capacity as usize) })
    };
    let fits = buffer.is_some();
    let result = catch_unwind(AssertUnwindSafe(|| take_wav(point, buffer))).unwrap_or(Err(E_ARG));
    match result {
        Ok(needed) => {
            // SAFETY: checked non-null above; the caller guarantees it is writable.
            unsafe { size.write(needed as u64) };
            if fits && needed as u64 <= capacity {
                0
            } else {
                E_SPACE
            }
        }
        Err(code) => {
            // SAFETY: as above.
            unsafe { size.write(0) };
            code
        }
    }
}

/// Writes `point`'s JSON event log (UTF-8, schema in the header) into `out` (stopping the capture first), with
/// the same size protocol as [`bale_audio_tap_take_wav`].
///
/// # Safety
/// As [`bale_audio_tap_take_wav`].
#[cfg(feature = "debug-probes")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_audio_tap_take_log(
    point: u32,
    out: *mut u8,
    capacity: u64,
    size: *mut u64,
) -> i32 {
    if size.is_null() {
        return E_ARG;
    }
    let Ok(Ok(text)) = catch_unwind(AssertUnwindSafe(|| take_log(point))) else {
        // SAFETY: checked non-null above; the caller guarantees it is writable.
        unsafe { size.write(0) };
        return E_ARG;
    };
    // SAFETY: as above.
    unsafe { size.write(text.len() as u64) };
    if out.is_null() || (text.len() as u64) > capacity {
        return E_SPACE;
    }
    // SAFETY: the caller guarantees `capacity` writable bytes; `text.len() <= capacity`.
    unsafe { std::ptr::copy_nonoverlapping(text.as_ptr(), out, text.len()) };
    0
}

/// Ends and frees `point`'s capture.
#[cfg(feature = "debug-probes")]
#[unsafe(no_mangle)]
pub extern "C" fn bale_audio_tap_disarm(point: u32) -> i32 {
    catch_unwind(AssertUnwindSafe(|| disarm(point))).unwrap_or(E_ARG)
}

/// The POST effect's switch and readout (`BaleAudioTapEffectInfo`), platform independent so the header test sees it.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BaleAudioTapEffectInfo {
    /// 1: every engine open inserts the effect before it loads the source.
    pub requested: i32,
    /// The last InsertAudioEffect HRESULT, or [`EFFECT_NOT_TRIED`].
    pub insert_hr: i32,
    /// Engine opens that tried to insert it.
    pub attempts: u32,
    /// `EFFECT_FORMAT_*` of the input type Media Foundation set.
    pub input_format: u32,
    pub channels: u32,
    pub sample_rate: u32,
    /// Samples and frames that passed through.
    pub samples: u64,
    pub frames: u64,
    /// The last failure inside the effect (0 none); playback is never stopped by it.
    pub last_error_hr: i32,
    /// SetInputType/SetOutputType calls refused (an unsupported type).
    pub type_refusals: u32,
}

/// [`BaleAudioTapEffectInfo::insert_hr`] before any open tried.
pub const EFFECT_NOT_TRIED: i32 = 1;
pub const EFFECT_FORMAT_NONE: u32 = 0;
pub const EFFECT_FORMAT_FLOAT32: u32 = 1;
pub const EFFECT_FORMAT_PCM16: u32 = 2;
pub const EFFECT_FORMAT_PCM24: u32 = 3;
pub const EFFECT_FORMAT_PCM32: u32 = 4;

/// Converts `copy` frames of interleaved PCM `bytes` (container `container` bytes per sample, `float` for IEEE)
/// into `dst`. Integer PCM is little-endian and left-aligned in its container, as in WAVEFORMATEXTENSIBLE.
#[cfg_attr(
    not(any(test, all(windows, feature = "debug-probes"))),
    allow(dead_code)
)]
pub(crate) fn convert(bytes: &[u8], container: usize, float: bool, dst: &mut [f32]) {
    match (container, float) {
        (4, true) => {
            for (d, s) in dst.iter_mut().zip(bytes.as_chunks::<4>().0) {
                *d = f32::from_le_bytes([s[0], s[1], s[2], s[3]]);
            }
        }
        (2, false) => {
            for (d, s) in dst.iter_mut().zip(bytes.as_chunks::<2>().0) {
                *d = f32::from(i16::from_le_bytes([s[0], s[1]])) / 32_768.0;
            }
        }
        (3, false) => {
            for (d, s) in dst.iter_mut().zip(bytes.as_chunks::<3>().0) {
                let value = i32::from_le_bytes([0, s[0], s[1], s[2]]);
                *d = (value as f64 / 2_147_483_648.0) as f32;
            }
        }
        (4, false) => {
            for (d, s) in dst.iter_mut().zip(bytes.as_chunks::<4>().0) {
                let value = i32::from_le_bytes([s[0], s[1], s[2], s[3]]);
                *d = (value as f64 / 2_147_483_648.0) as f32;
            }
        }
        _ => dst.fill(0.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The points are process globals: tests that arm one hold this lock.
    static SERIAL: Mutex<()> = Mutex::new(());

    fn serial() -> MutexGuard<'static, ()> {
        SERIAL.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn write(point: u32, pcm: &[f32], channels: u32, rate: u32, mask: u64, pts: i64) -> i32 {
        // SAFETY: `pcm` holds whole frames.
        unsafe {
            bale_audio_tap_write(
                point,
                pcm.as_ptr(),
                (pcm.len() / channels as usize) as u32,
                channels,
                rate,
                mask,
                pts,
                1,
            )
        }
    }

    fn take(point: u32) -> Vec<u8> {
        let size = take_wav(point, None).unwrap();
        let mut out = vec![0u8; size];
        assert_eq!(take_wav(point, Some(&mut out)), Ok(size));
        out
    }

    #[test]
    fn disarmed_points_refuse_writes_and_events() {
        let _serial = serial();
        disarm(PRE);
        disarm(POST);
        assert_eq!(bale_audio_tap_armed(PRE), 0);
        assert_eq!(write(PRE, &[0.0; 4], 2, 48_000, 3, 0), E_NOT_ARMED);
        assert_eq!(bale_audio_tap_event(POST, EVENT_SWITCH, 0, 1), E_NOT_ARMED);
        assert_eq!(write(3, &[0.0; 4], 2, 48_000, 3, 0), E_ARG);
        assert_eq!(bale_audio_tap_armed(0), 0);
        assert_eq!(arm(PRE, 0), E_ARG);
        assert_eq!(arm(PRE, MAX_SECONDS + 1), E_ARG);
        assert_eq!(state(PRE), Some(BaleAudioTapState::default()));
        assert_eq!(take_wav(PRE, None), Err(E_EMPTY));
    }

    #[test]
    fn arm_write_event_take_round_trip() {
        let _serial = serial();
        assert_eq!(arm(PRE, 2), 0);
        assert_eq!(bale_audio_tap_armed(PRE), 1);
        assert_eq!(bale_audio_tap_armed(POST), 0);
        let block: Vec<f32> = (0..2048).map(|i| i as f32 / 4096.0).collect();
        assert_eq!(write(PRE, &block, 2, 48_000, 3, 1_000_000), 0);
        // 1024 frames at 48 kHz = 213333.3 units: the next block follows exactly.
        assert_eq!(write(PRE, &block, 2, 48_000, 3, 1_213_333), 0);
        assert_eq!(
            bale_audio_tap_event(PRE, EVENT_DISCONTINUITY, 5_000_000, 1),
            0
        );
        // After a discontinuity the pts restarts without a gap.
        assert_eq!(write(PRE, &block, 2, 48_000, 3, 5_000_000), 0);
        assert_eq!(bale_audio_tap_event(PRE, EVENT_SWITCH, 5_213_333, 2), 0);
        assert_eq!(bale_audio_tap_event(PRE, 9, 0, 2), E_ARG);
        let s = state(PRE).unwrap();
        assert_eq!(s.armed, 1);
        assert_eq!(s.status, STATUS_ARMED);
        assert_eq!((s.channels, s.sample_rate, s.channel_mask), (2, 48_000, 3));
        assert_eq!(s.frames, 3072);
        // 2 s at 48 kHz fit easily in 2 s of 8 channels.
        assert_eq!(s.capacity_frames, 96_000);
        assert_eq!(
            (s.blocks, s.gaps, s.discontinuities, s.switches),
            (3, 0, 1, 1)
        );
        assert_eq!(
            (s.first_pts_100ns, s.last_pts_100ns),
            (1_000_000, 5_000_000)
        );

        let wav = take(PRE);
        assert_eq!(state(PRE).unwrap().status, STATUS_STOPPED);
        assert_eq!(bale_audio_tap_armed(PRE), 0);
        assert_eq!(wav.len(), WAV_HEADER_BYTES + 3072 * 2 * 4);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(
            u32::from_le_bytes(wav[4..8].try_into().unwrap()) as usize,
            wav.len() - 8
        );
        assert_eq!(&wav[8..16], b"WAVEfmt ");
        assert_eq!(u16::from_le_bytes([wav[20], wav[21]]), 0xFFFE);
        assert_eq!(u16::from_le_bytes([wav[22], wav[23]]), 2);
        assert_eq!(u32::from_le_bytes(wav[24..28].try_into().unwrap()), 48_000);
        assert_eq!(
            u32::from_le_bytes(wav[28..32].try_into().unwrap()),
            48_000 * 8
        );
        assert_eq!(u16::from_le_bytes([wav[32], wav[33]]), 8);
        assert_eq!(u16::from_le_bytes([wav[34], wav[35]]), 32);
        assert_eq!(u32::from_le_bytes(wav[40..44].try_into().unwrap()), 3);
        assert_eq!(&wav[44..60], &SUBTYPE_IEEE_FLOAT);
        assert_eq!(&wav[60..64], b"fact");
        assert_eq!(u32::from_le_bytes(wav[68..72].try_into().unwrap()), 3072);
        assert_eq!(&wav[72..76], b"data");
        let samples: Vec<f32> = wav[WAV_HEADER_BYTES..]
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| f32::from_le_bytes(*c))
            .collect();
        assert_eq!(&samples[..2048], &block[..]);
        assert_eq!(&samples[4096..], &block[..]);

        let log = take_log(PRE).unwrap();
        assert!(log.starts_with(
            "{\"abi\":1,\"point\":\"pre\",\"status\":\"stopped\",\"requested_seconds\":2,"
        ));
        assert!(log.contains("\"format\":{\"channels\":2,\"sample_rate\":48000,\"channel_mask\":3,\"sample_format\":\"float32\"}"));
        assert!(
            log.contains(",\"start_pts_100ns\":1000000,\"start_pts_estimated\":false,\"counts\":")
        );
        assert!(log.contains("\"counts\":{\"blocks\":3,\"gaps\":0,\"discontinuities\":1,\"switches\":1,\"errors\":0,\"events\":2,\"events_lost\":0}"));
        // Writes are counted, not logged.
        assert!(!log.contains("\"kind\":\"block\""));
        assert!(log.contains(
            "{\"kind\":\"discontinuity\",\"offset\":2048,\"pts_100ns\":5000000,\"stream\":1}"
        ));
        assert!(
            log.contains(
                "{\"kind\":\"switch\",\"offset\":3072,\"pts_100ns\":5213333,\"stream\":2}"
            )
        );
        // Writes after take are refused: the capture is frozen.
        assert_eq!(write(PRE, &block, 2, 48_000, 3, 0), E_NOT_ARMED);
        disarm(PRE);
    }

    #[test]
    fn gaps_are_logged_with_their_delta() {
        let _serial = serial();
        assert_eq!(arm(POST, 1), 0);
        let block = [0.25f32; 960]; // 480 frames stereo = 100000 units at 48 kHz
        assert_eq!(write(POST, &block, 2, 48_000, 3, 0), 0);
        assert_eq!(write(POST, &block, 2, 48_000, 3, 100_000), 0);
        // 10 ms missing.
        assert_eq!(write(POST, &block, 2, 48_000, 3, 300_000), 0);
        // Within 1 ms + one sample (10209 units) is no gap.
        assert_eq!(write(POST, &block, 2, 48_000, 3, 400_150), 0);
        // A block without a pts continues the expected time.
        assert_eq!(write(POST, &block, 2, 48_000, 3, PTS_NONE), 0);
        assert_eq!(write(POST, &block, 2, 48_000, 3, 600_150), 0);
        // Going back in time is a gap too (negative delta).
        assert_eq!(write(POST, &block, 2, 48_000, 3, 0), 0);
        let s = state(POST).unwrap();
        assert_eq!((s.blocks, s.gaps), (7, 2));
        let log = take_log(POST).unwrap();
        assert!(log.contains("{\"kind\":\"gap\",\"offset\":960,\"pts_100ns\":300000,\"stream\":1,\"frames\":480,\"expected_pts_100ns\":200000,\"delta_100ns\":100000}"));
        assert!(log.contains("\"expected_pts_100ns\":700150,\"delta_100ns\":-700150}"));
        assert!(log.contains("\"start_pts_100ns\":0,\"start_pts_estimated\":false"));
        disarm(POST);
    }

    #[test]
    fn start_pts_is_sample_zero_of_the_capture() {
        let _serial = serial();
        assert_eq!(arm(POST, 1), 0);
        let block = [0.0f32; 960]; // 480 frames stereo = 100000 units at 48 kHz
        assert_eq!(write(POST, &block, 2, 48_000, 3, PTS_NONE), 0);
        // An event without a pts gets start + its offset, marked estimated.
        assert_eq!(event(POST, EVENT_SWITCH, PTS_NONE, 1), 0);
        assert_eq!(write(POST, &block, 2, 48_000, 3, 1_000_000), 0);
        assert_eq!(event(POST, EVENT_DISCONTINUITY, 1_100_000, 1), 0);
        let log = take_log(POST).unwrap();
        assert!(log.contains("\"start_pts_100ns\":900000,\"start_pts_estimated\":false"));
        assert!(log.contains(
            "{\"kind\":\"switch\",\"offset\":480,\"pts_100ns\":1000000,\"pts_estimated\":true,"
        ));
        assert!(log.contains(
            "{\"kind\":\"discontinuity\",\"offset\":960,\"pts_100ns\":1100000,\"stream\":1}"
        ));
        // No pts at all: a timeline from the capture's start.
        assert_eq!(arm(POST, 1), 0);
        assert_eq!(write(POST, &block, 2, 48_000, 3, PTS_NONE), 0);
        let log = take_log(POST).unwrap();
        assert!(log.contains("\"start_pts_100ns\":0,\"start_pts_estimated\":true"));
        disarm(POST);
    }

    #[test]
    fn many_small_blocks_keep_a_later_discontinuity() {
        let _serial = serial();
        assert_eq!(arm(PRE, 30), 0);
        // TrueHD-sized writes: 40 frames at 48 kHz, more than MAX_EVENTS of them.
        let block = [0.0f32; 2 * 40];
        let n = MAX_EVENTS as i64 + 4_000;
        for i in 0..n {
            assert_eq!(write(PRE, &block, 2, 48_000, 3, i * 8_333), 0);
        }
        assert_eq!(event(PRE, EVENT_DISCONTINUITY, 900_000_000, 1), 0);
        let s = state(PRE).unwrap();
        assert_eq!((s.blocks as i64, s.gaps, s.events_lost), (n, 0, 0));
        let log = take_log(PRE).unwrap();
        assert!(log.contains("{\"kind\":\"discontinuity\","));
        disarm(PRE);
    }

    #[test]
    fn millisecond_rounded_pts_is_no_gap_but_5_ms_is() {
        let _serial = serial();
        assert_eq!(arm(PRE, 30), 0);
        // 4096 frames at 48 kHz = 85.333 ms; MKV stores the pts rounded to whole ms.
        let block = vec![0.0f32; 2 * 4096];
        for i in 0..300i64 {
            let ms = (i * 4096 * 1000 + 24_000) / 48_000;
            assert_eq!(write(PRE, &block, 2, 48_000, 3, ms * 10_000), 0);
        }
        assert_eq!(state(PRE).unwrap().gaps, 0);
        // A real 5 ms jump is still a gap.
        let next = (300 * 4096 * 1000 + 24_000) / 48_000 + 5;
        assert_eq!(write(PRE, &block, 2, 48_000, 3, next * 10_000), 0);
        assert_eq!(state(PRE).unwrap().gaps, 1);
        disarm(PRE);
    }

    #[test]
    fn a_new_format_ends_the_capture() {
        let _serial = serial();
        assert_eq!(arm(PRE, 1), 0);
        assert_eq!(write(PRE, &[0.5; 16], 8, 48_000, 0x63F, 0), 0);
        assert_eq!(write(PRE, &[0.5; 4], 2, 48_000, 3, 4_000), E_FORMAT);
        assert_eq!(bale_audio_tap_armed(PRE), 0);
        let s = state(PRE).unwrap();
        assert_eq!(
            (s.status, s.errors, s.frames, s.channels),
            (STATUS_FORMAT_CHANGED, 1, 2, 8)
        );
        assert_eq!(write(PRE, &[0.5; 16], 8, 48_000, 0x63F, 0), E_NOT_ARMED);
        let log = take_log(PRE).unwrap();
        assert!(log.contains("\"status\":\"format_changed\""));
        assert!(log.contains("{\"kind\":\"format_changed\",\"offset\":2,\"pts_100ns\":4000,\"stream\":1,\"frames\":2,\"channels\":2,\"sample_rate\":48000,\"channel_mask\":3}"));
        // The data before the change is kept, and take keeps the status.
        assert_eq!(take(PRE).len(), WAV_HEADER_BYTES + 16 * 4);
        assert_eq!(state(PRE).unwrap().status, STATUS_FORMAT_CHANGED);
        disarm(PRE);
    }

    #[test]
    fn a_full_capture_cuts_the_block_and_stops() {
        let _serial = serial();
        assert_eq!(arm(PRE, 1), 0);
        // 8 channels at 48 kHz: exactly the preallocation, 48000 frames.
        let block = vec![0.125f32; 8 * 20_000];
        assert_eq!(write(PRE, &block, 8, 48_000, 0x63F, PTS_NONE), 0);
        assert_eq!(write(PRE, &block, 8, 48_000, 0x63F, PTS_NONE), 0);
        assert_eq!(write(PRE, &block, 8, 48_000, 0x63F, PTS_NONE), E_FULL);
        let s = state(PRE).unwrap();
        assert_eq!(
            (s.status, s.armed, s.frames, s.capacity_frames),
            (STATUS_FULL, 0, 48_000, 48_000)
        );
        assert_eq!(write(PRE, &block, 8, 48_000, 0x63F, PTS_NONE), E_NOT_ARMED);
        let log = take_log(PRE).unwrap();
        assert!(log.contains("{\"kind\":\"full\",\"offset\":48000,\"pts_100ns\":10000000,\"pts_estimated\":true,\"stream\":1,\"frames\":20000,\"dropped_frames\":12000}"));
        assert_eq!(state(PRE).unwrap().status, STATUS_FULL);

        // A block that fills it exactly ends it without an error.
        assert_eq!(arm(PRE, 1), 0);
        assert_eq!(write(PRE, &vec![0.0; 2 * 48_000], 2, 48_000, 3, 0), 0);
        assert_eq!(state(PRE).unwrap().status, STATUS_FULL);
        // A higher rate than the preallocation's fits fewer seconds than asked: 1 s of 8 ch at 96 kHz is 0.5 s.
        assert_eq!(arm(PRE, 1), 0);
        assert_eq!(write(PRE, &[0.0; 8], 8, 96_000, 0x63F, 0), 0);
        assert_eq!(state(PRE).unwrap().capacity_frames, 48_000);
        disarm(PRE);
    }

    #[test]
    fn bad_args_are_refused_and_logged_while_armed() {
        let _serial = serial();
        assert_eq!(arm(POST, 1), 0);
        assert_eq!(write(POST, &[0.0; 4], 33, 48_000, 0, 0), E_ARG);
        // SAFETY: a null pointer with frames is refused before any read.
        let null = unsafe { bale_audio_tap_write(POST, std::ptr::null(), 4, 2, 48_000, 3, 0, 0) };
        assert_eq!(null, E_ARG);
        assert_eq!(write(POST, &[0.0; 4], 2, 0, 3, 0), E_ARG);
        // Zero frames is a no-op.
        assert_eq!(write(POST, &[], 2, 48_000, 3, 0), 0);
        let s = state(POST).unwrap();
        assert_eq!((s.errors, s.blocks, s.armed), (2, 0, 1));
        assert!(take_log(POST).unwrap().contains("{\"kind\":\"bad_args\",\"offset\":0,\"pts_100ns\":0,\"stream\":1,\"frames\":2,\"channels\":2,\"sample_rate\":0}"));
        disarm(POST);
    }

    #[test]
    fn events_past_the_limit_are_counted() {
        let _serial = serial();
        assert_eq!(arm(POST, 1), 0);
        for i in 0..MAX_EVENTS + 5 {
            assert_eq!(event(POST, EVENT_DISCONTINUITY, i as i64, 0), 0);
        }
        let s = state(POST).unwrap();
        assert_eq!(
            (s.events as usize, s.events_lost, s.discontinuities),
            (MAX_EVENTS, 5, MAX_EVENTS as u32 + 5)
        );
        disarm(POST);
    }

    #[test]
    fn disarm_frees_and_rearm_replaces() {
        let _serial = serial();
        assert_eq!(arm(PRE, 3), 0);
        let capacity = POINTS[0].lock().as_ref().unwrap().samples.capacity();
        assert_eq!(capacity, 3 * 8 * 48_000);
        assert_eq!(write(PRE, &[1.0; 4], 2, 44_100, 3, 0), 0);
        assert_eq!(arm(PRE, 1), 0);
        assert_eq!(state(PRE).unwrap().frames, 0);
        assert_eq!(
            POINTS[0].lock().as_ref().unwrap().samples.capacity(),
            8 * 48_000
        );
        assert_eq!(disarm(PRE), 0);
        assert!(POINTS[0].lock().is_none());
        assert_eq!(bale_audio_tap_armed(PRE), 0);
        assert_eq!(
            take_log(PRE).unwrap(),
            "{\"abi\":1,\"point\":\"pre\",\"status\":\"idle\",\"format\":null,\"start_pts_100ns\":0,\"events\":[]}\n"
        );
    }

    #[test]
    fn take_wav_reports_its_size_before_writing() {
        let _serial = serial();
        assert_eq!(arm(PRE, 1), 0);
        assert_eq!(write(PRE, &[0.5; 6], 6, 48_000, 0x3F, 0), 0);
        let size = take_wav(PRE, None).unwrap();
        assert_eq!(size, WAV_HEADER_BYTES + 24);
        let mut small = vec![0u8; size - 1];
        assert_eq!(take_wav(PRE, Some(&mut small)), Ok(size));
        assert!(small.iter().all(|&b| b == 0));
        disarm(PRE);
    }

    #[test]
    fn integer_pcm_converts_to_float() {
        let mut out = [0f32; 3];
        convert(&[0x00, 0x80, 0xFF, 0x7F, 0x00, 0x40], 2, false, &mut out);
        assert_eq!(out, [-1.0, 32_767.0 / 32_768.0, 0.5]);
        convert(
            &[0x00, 0x00, 0x80, 0x00, 0x00, 0x40, 0xFF, 0xFF, 0xFF],
            3,
            false,
            &mut out,
        );
        assert_eq!(out[0], -1.0);
        assert_eq!(out[1], 0.5);
        assert!(out[2] < 0.0 && out[2] > -1e-6);
        let mut two = [0f32; 2];
        convert(&[0, 0, 0, 0x80, 0, 0, 0, 0x40], 4, false, &mut two);
        assert_eq!(two, [-1.0, 0.5]);
        convert(&0.75f32.to_le_bytes().repeat(2), 4, true, &mut two);
        assert_eq!(two, [0.75, 0.75]);
        convert(&[0; 16], 8, false, &mut two);
        assert_eq!(two, [0.0, 0.0]);
    }

    #[test]
    fn writes_from_many_threads_keep_whole_blocks() {
        let _serial = serial();
        assert_eq!(arm(PRE, 2), 0);
        std::thread::scope(|scope| {
            for t in 0..4 {
                scope.spawn(move || {
                    let block = [t as f32; 2 * 256];
                    for _ in 0..50 {
                        assert_eq!(write(PRE, &block, 2, 48_000, 3, PTS_NONE), 0);
                    }
                });
            }
        });
        let s = state(PRE).unwrap();
        assert_eq!((s.frames, s.blocks), (4 * 50 * 256, 200));
        let wav = take(PRE);
        for block in wav[WAV_HEADER_BYTES..].as_chunks::<{ 2 * 256 * 4 }>().0 {
            let first = &block[..4];
            assert!(block.as_chunks::<4>().0.iter().all(|s| s[..] == *first));
        }
        disarm(PRE);
    }
}
