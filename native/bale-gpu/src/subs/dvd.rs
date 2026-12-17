//! DVD subtitle (SPU / VobSub) decoder (`bale_sub_dvd_*` ABI 1): an alternative to FFmpeg's
//! `dvdsub` decoder.
//!
//! Written clean-room from the DVD SPU format specification (control sequence table, 2-bit
//! interlaced RLE, SET_COLOR / SET_CONTR / SET_DAREA / SET_DSPXA / CHG_COLCON) and observed
//! output behaviour, not from FFmpeg's LGPL `dvdsubdec` source.
//!
//! Output matches the shape Bale's wrapper pushes to `bale_gpu`: PAL8 [`BaleSubBitmapRect`]s
//! with a 4-entry `0xAARRGGBB` straight-alpha palette, times `(date << 10) / 90` ms relative to
//! the packet, last stop command winning, state frozen at display start, and rects cropped to
//! visible pixels unless forced (`0x00`).

use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};

use super::bitmap::BaleSubBitmapRect;

/// Returned by [`bale_sub_dvd_abi_version`]; bumped whenever a `bale_sub_dvd_*` export or
/// [`BaleSubDvdEvent`] changes.
pub const ABI_VERSION: u32 = 1;

/// `bale_sub_dvd_decode` result: `*event` was filled.
pub const EVENT: i32 = 1;
/// `bale_sub_dvd_decode` result: nothing to show yet (partial SPU, no start, or nothing visible).
pub const NONE: i32 = 0;
/// `bale_sub_dvd_decode` error: null handle or pointer.
pub const E_ARG: i32 = -1;
/// `bale_sub_dvd_decode` error: malformed SPU (dropped; handle stays usable).
pub const E_DATA: i32 = -2;
/// `bale_sub_dvd_decode` error: SPU over 64 KiB, or area over 1920x1080 (sequences past
/// the 64th are ignored, not an error).
pub const E_SIZE: i32 = -3;

/// Maximum SPU packet or reassembly buffer size (the SPU size field is a u16).
pub const MAX_PACKET: usize = 64 * 1024;
/// Maximum decoded rectangle width.
pub const MAX_W: usize = 1920;
/// Maximum decoded rectangle height.
pub const MAX_H: usize = 1080;
/// Maximum control sequences per SPU.
pub const MAX_SEQUENCES: usize = 64;

/// Decoded DVD subtitle event returned by [`bale_sub_dvd_decode`].
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct BaleSubDvdEvent {
    /// Relative to the packet's pts (`AVSubtitle.start_display_time`).
    pub start_ms: u32,
    /// Relative; 0 = no stop command (the caller uses the packet duration).
    pub end_ms: u32,
    /// The CodecPrivate `size:` line, else the size given to create.
    pub canvas_w: i32,
    pub canvas_h: i32,
    /// Owned by the handle, valid until the next decode, reset or destroy; palettes have 4 entries.
    pub rects: *const BaleSubBitmapRect,
    /// Always 1 when `EVENT` is returned.
    pub count: i32,
    /// 1 = forced display (SPU command `0x00`, `AV_SUBTITLE_FLAG_FORCED`).
    pub forced: u32,
    /// Must be zero.
    pub reserved: [u32; 2],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    Truncated,
    Invalid,
    TooLarge,
}

type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Clone, Default)]
pub struct Config {
    pub canvas_w: u32,
    pub canvas_h: u32,
    /// 16 entries `0x00RRGGBB` from the CodecPrivate `palette:` line (RGB in .idx and Matroska).
    pub palette: Option<[u32; 16]>,
}

/// Parses the Matroska CodecPrivate / `.idx` header text. Unknown lines are ignored; a malformed
/// `palette:` line is treated as absent, and a malformed `size:` leaves the stream's own size.
pub fn parse_codec_private(data: &[u8], stream_w: u32, stream_h: u32) -> Config {
    let mut cfg = Config {
        canvas_w: stream_w,
        canvas_h: stream_h,
        palette: None,
    };
    let text = String::from_utf8_lossy(&data[..data.len().min(MAX_PACKET)]);
    for line in text.lines() {
        let line = line.trim();
        if let Some(v) = line.strip_prefix("size:") {
            if let Some((w, h)) = v.trim().split_once('x')
                && let (Ok(w), Ok(h)) = (w.trim().parse::<u32>(), h.trim().parse::<u32>())
                && (1..=MAX_W as u32).contains(&w)
                && (1..=MAX_H as u32).contains(&h)
            {
                cfg.canvas_w = w;
                cfg.canvas_h = h;
            }
        } else if let Some(v) = line.strip_prefix("palette:") {
            let mut pal = [0u32; 16];
            let mut n = 0;
            for item in v.split(',') {
                if n == 16 {
                    break;
                }
                match u32::from_str_radix(item.trim(), 16) {
                    Ok(c) => {
                        pal[n] = c & 0xff_ffff;
                        n += 1;
                    }
                    Err(_) => break,
                }
            }
            cfg.palette = if n == 16 { Some(pal) } else { None };
        }
    }
    cfg
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
    /// `w * h` palette indices (`linesize == w`), values `0..4`.
    pub indices: Vec<u8>,
    pub palette: [u32; 4],
    pub forced: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub start_ms: u32,
    /// 0 when the packet has no stop command (open-ended).
    pub end_ms: u32,
    pub rects: Vec<Rect>,
}

fn be16(d: &[u8], at: usize) -> Result<usize> {
    d.get(at..at + 2)
        .map(|b| usize::from(u16::from_be_bytes([b[0], b[1]])))
        .ok_or(Error::Truncated)
}

fn ticks_to_ms(date: usize) -> u32 {
    ((date << 10) / 90) as u32
}

struct Nibbles<'a> {
    d: &'a [u8],
    pos: usize, // in nibbles
    end: usize, // in nibbles
}

impl Nibbles<'_> {
    fn get(&mut self) -> Result<u32> {
        if self.pos >= self.end {
            return Err(Error::Truncated);
        }
        let b = self.d[self.pos / 2];
        let v = if self.pos.is_multiple_of(2) {
            b >> 4
        } else {
            b & 0xf
        };
        self.pos += 1;
        Ok(u32::from(v))
    }

    fn align(&mut self) {
        self.pos = (self.pos + 1) & !1;
    }
}

/// Decodes one interlaced field (every other row) into `out`, starting at row `first`.
fn decode_field(
    d: &[u8],
    start: usize,
    end: usize,
    w: usize,
    h: usize,
    first: usize,
    out: &mut [u8],
) -> Result<()> {
    let mut nib = Nibbles {
        d,
        pos: start * 2,
        end: end * 2,
    };
    let mut y = first;
    while y < h {
        let row = &mut out[y * w..(y + 1) * w];
        let mut x = 0;
        while x < w {
            let mut v = nib.get()?;
            if v < 0x4 {
                v = (v << 4) | nib.get()?;
                if v < 0x10 {
                    v = (v << 4) | nib.get()?;
                    if v < 0x40 {
                        v = (v << 4) | nib.get()?;
                    }
                }
            }
            let color = (v & 3) as u8;
            let run = (v >> 2) as usize;
            let n = if run == 0 { w - x } else { run.min(w - x) };
            row[x..x + n].fill(color);
            x += n;
        }
        nib.align();
        y += 2;
    }
    Ok(())
}

/// Grey-level palette guess when the stream has no `palette:` line: visible entries get evenly
/// spread grey levels in order of first appearance of their colour index; an entry whose colour
/// index already appeared in a visible entry shares that level.
fn guess_palette(colors: [u8; 4], alpha: [u8; 4]) -> [u32; 4] {
    let mut seen: Vec<u8> = Vec::with_capacity(4);
    for k in 0..4 {
        if alpha[k] != 0 && !seen.contains(&colors[k]) {
            seen.push(colors[k]);
        }
    }
    let levels = seen.len() as u32;
    let mut out = [0u32; 4];
    for k in 0..4 {
        if alpha[k] != 0 {
            let i = seen.iter().position(|&c| c == colors[k]).unwrap() as u32;
            let level = if levels > 1 {
                254 * i / (levels - 1)
            } else {
                254
            };
            out[k] = ((u32::from(alpha[k]) * 17) << 24) | (level * 0x01_0101);
        }
    }
    out
}

/// Reassembles SPUs split over several demuxed packets (a copy-muxed `.sub` keeps the 2048-byte
/// PS fragments as separate Matroska blocks), then decodes. Holds at most [`MAX_PACKET`] bytes.
#[derive(Default)]
pub struct Decoder {
    pending: Vec<u8>,
}

impl Decoder {
    pub fn reset(&mut self) {
        self.pending.clear();
    }

    pub fn decode(&mut self, cfg: &Config, pkt: &[u8]) -> Result<Option<Event>> {
        let whole: &[u8] = if self.pending.is_empty() {
            match be16(pkt, 0) {
                Ok(size) if size > pkt.len() && pkt.len() < MAX_PACKET => {
                    self.pending.extend_from_slice(pkt);
                    return Ok(None);
                }
                _ => pkt,
            }
        } else {
            if self.pending.len().saturating_add(pkt.len()) > MAX_PACKET {
                self.pending.clear();
                return Err(Error::TooLarge);
            }
            self.pending.extend_from_slice(pkt);
            let size = be16(&self.pending, 0)?;
            if size > self.pending.len() {
                return Ok(None);
            }
            &self.pending
        };
        let result = decode(cfg, whole);
        self.pending.clear();
        result
    }
}

pub fn decode(cfg: &Config, pkt: &[u8]) -> Result<Option<Event>> {
    if pkt.len() > MAX_PACKET {
        return Err(Error::TooLarge);
    }
    let size = be16(pkt, 0)?;
    let ctrl = be16(pkt, 2)?;
    if size > pkt.len() || ctrl < 4 || ctrl >= size {
        return Err(Error::Invalid);
    }
    let d = &pkt[..size];
    let (mut colors, mut alpha) = ([0u8; 4], [0u8; 4]);
    let mut area: Option<(usize, usize, usize, usize)> = None;
    let mut offsets: Option<(usize, usize)> = None;
    let (mut start, mut stop, mut forced): (Option<u32>, Option<u32>, bool) = (None, None, false);
    let mut seq = ctrl;
    // At most MAX_SEQUENCES are read; any later ones are ignored (the prototype's cap).
    for _ in 0..MAX_SEQUENCES {
        let date = be16(d, seq)?;
        let next = be16(d, seq + 2)?;
        let mut p = seq + 4;
        let started_before = start.is_some();
        loop {
            let cmd = *d.get(p).ok_or(Error::Truncated)?;
            p += 1;
            // Once displayed, later colour/area changes are ignored (state at display start).
            let apply = !started_before;
            match cmd {
                0x00 | 0x01 => {
                    if start.is_none() {
                        start = Some(ticks_to_ms(date));
                        forced |= cmd == 0x00;
                    }
                }
                0x02 => {
                    stop = Some(ticks_to_ms(date)); // the last stop wins
                }
                0x03 | 0x04 => {
                    let b = d.get(p..p + 2).ok_or(Error::Truncated)?;
                    p += 2;
                    if apply {
                        let v = [b[1] & 0xf, b[1] >> 4, b[0] & 0xf, b[0] >> 4];
                        if cmd == 0x03 {
                            colors = v;
                        } else {
                            alpha = v;
                        }
                    }
                }
                0x05 => {
                    let b = d.get(p..p + 6).ok_or(Error::Truncated)?;
                    p += 6;
                    let x1 = (usize::from(b[0]) << 4) | usize::from(b[1] >> 4);
                    let x2 = (usize::from(b[1] & 0xf) << 8) | usize::from(b[2]);
                    let y1 = (usize::from(b[3]) << 4) | usize::from(b[4] >> 4);
                    let y2 = (usize::from(b[4] & 0xf) << 8) | usize::from(b[5]);
                    if apply {
                        area = (x2 >= x1 && y2 >= y1).then(|| (x1, y1, x2 - x1 + 1, y2 - y1 + 1));
                    }
                }
                0x06 => {
                    let top = be16(d, p)?;
                    let bottom = be16(d, p + 2)?;
                    p += 4;
                    if apply {
                        offsets = Some((top, bottom));
                    }
                }
                0x07 => {
                    // CHG_COLCON: per-region colour/contrast overrides. Skipped.
                    let len = be16(d, p)?;
                    if len < 2 {
                        return Err(Error::Invalid);
                    }
                    p = p.checked_add(len).ok_or(Error::Invalid)?;
                }
                0xff => break,
                _ => return Err(Error::Invalid),
            }
        }
        if next <= seq {
            break;
        }
        seq = next;
    }
    let Some(start_ms) = start else {
        return Ok(None);
    };
    let end_ms = stop.unwrap_or(0);
    let (Some((x, y, w, h)), Some((top, bottom))) = (area, offsets) else {
        return Ok(None);
    };
    if w > MAX_W || h > MAX_H {
        return Err(Error::TooLarge);
    }
    if top >= ctrl || bottom >= ctrl {
        return Err(Error::Invalid);
    }
    let mut img = vec![0u8; w * h];
    let bottom_end = if top < bottom { ctrl } else { top };
    decode_field(d, top, ctrl, w, h, 0, &mut img)?;
    decode_field(
        d,
        bottom,
        if bottom_end > bottom {
            bottom_end
        } else {
            ctrl
        },
        w,
        h,
        1,
        &mut img,
    )?;

    let palette = match &cfg.palette {
        Some(pal) => {
            let mut out = [0u32; 4];
            for k in 0..4 {
                out[k] = ((u32::from(alpha[k]) * 17) << 24) | pal[usize::from(colors[k])];
            }
            out
        }
        None => guess_palette(colors, alpha),
    };
    let mut rect = Rect {
        x: x as u32,
        y: y as u32,
        w: w as u32,
        h: h as u32,
        indices: img,
        palette,
        forced,
    };
    if !forced {
        match crop(&rect) {
            Some(r) => rect = r,
            None => return Ok(None),
        }
    }
    Ok(Some(Event {
        start_ms,
        end_ms,
        rects: vec![rect],
    }))
}

/// Crops to the box of pixels with non-zero alpha; `None` when nothing is visible.
pub fn crop(r: &Rect) -> Option<Rect> {
    let (w, h) = (r.w as usize, r.h as usize);
    let vis = |i: usize| r.palette[usize::from(r.indices[i])] >> 24 != 0;
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
    for y in 0..h {
        for x in 0..w {
            if vis(y * w + x) {
                x0 = x0.min(x);
                x1 = x1.max(x);
                y0 = y0.min(y);
                y1 = y1.max(y);
            }
        }
    }
    if x0 > x1 || y0 > y1 {
        return None;
    }
    let (nw, nh) = (x1 - x0 + 1, y1 - y0 + 1);
    let mut indices = Vec::with_capacity(nw * nh);
    for y in y0..=y1 {
        indices.extend_from_slice(&r.indices[y * w + x0..y * w + x1 + 1]);
    }
    Some(Rect {
        x: r.x + x0 as u32,
        y: r.y + y0 as u32,
        w: nw as u32,
        h: nh as u32,
        indices,
        palette: r.palette,
        forced: r.forced,
    })
}

struct DvdHandle {
    cfg: Config,
    decoder: Decoder,
    indices: Vec<u8>,
    palette: [u32; 4],
    rect: BaleSubBitmapRect,
}

impl DvdHandle {
    fn new(codec_private: &[u8], width: i32, height: i32) -> Self {
        let stream_w = u32::try_from(width).unwrap_or(0);
        let stream_h = u32::try_from(height).unwrap_or(0);
        let cfg = parse_codec_private(codec_private, stream_w, stream_h);
        Self {
            cfg,
            decoder: Decoder::default(),
            indices: Vec::new(),
            palette: [0; 4],
            rect: BaleSubBitmapRect {
                x: 0,
                y: 0,
                w: 0,
                h: 0,
                linesize: 0,
                nb_colors: 0,
                indices: core::ptr::null(),
                palette: core::ptr::null(),
            },
        }
    }

    fn decode(&mut self, data: &[u8], event_out: &mut BaleSubDvdEvent) -> i32 {
        match self.decoder.decode(&self.cfg, data) {
            Ok(Some(ev)) => {
                let Some(r) = ev.rects.into_iter().next() else {
                    return NONE;
                };
                self.indices = r.indices;
                self.palette = r.palette;
                self.rect = BaleSubBitmapRect {
                    x: r.x as i32,
                    y: r.y as i32,
                    w: r.w as i32,
                    h: r.h as i32,
                    linesize: r.w as i32,
                    nb_colors: 4,
                    indices: self.indices.as_ptr(),
                    palette: self.palette.as_ptr(),
                };
                *event_out = BaleSubDvdEvent {
                    start_ms: ev.start_ms,
                    end_ms: ev.end_ms,
                    canvas_w: self.cfg.canvas_w as i32,
                    canvas_h: self.cfg.canvas_h as i32,
                    rects: &raw const self.rect,
                    count: 1,
                    forced: u32::from(r.forced),
                    reserved: [0; 2],
                };
                EVENT
            }
            Ok(None) => NONE,
            Err(Error::TooLarge) => E_SIZE,
            Err(Error::Truncated | Error::Invalid) => E_DATA,
        }
    }

    fn reset(&mut self) {
        self.decoder.reset();
        self.indices.clear();
    }
}

/// Returns the DVD subtitle decoder ABI version (1).
#[unsafe(no_mangle)]
pub extern "C" fn bale_sub_dvd_abi_version() -> u32 {
    ABI_VERSION
}

/// Creates a DVD subtitle decoder from Matroska `CodecPrivate` (`.idx` header text; may be null
/// with `size == 0`) and stream dimensions. Returns null on invalid arguments or failure.
///
/// # Safety
/// When `size > 0`, `codec_private` must point to `size` readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_sub_dvd_create(
    codec_private: *const u8,
    size: usize,
    width: i32,
    height: i32,
) -> *mut c_void {
    if codec_private.is_null() && size > 0 {
        return core::ptr::null_mut();
    }
    let bytes = if size == 0 {
        &[]
    } else {
        // SAFETY: caller guarantees `codec_private` points to `size` readable bytes (`size > 0`).
        unsafe { core::slice::from_raw_parts(codec_private, size) }
    };
    match catch_unwind(AssertUnwindSafe(|| DvdHandle::new(bytes, width, height))) {
        Ok(handle) => Box::into_raw(Box::new(handle)).cast(),
        Err(_) => core::ptr::null_mut(),
    }
}

/// Decodes one DVD subtitle packet (a whole SPU or part of one) into `*event`.
///
/// # Safety
/// `handle` must be null or a live handle from [`bale_sub_dvd_create`]. When `size > 0`, `data`
/// must point to `size` readable bytes. `event` must be null or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_sub_dvd_decode(
    handle: *mut c_void,
    data: *const u8,
    size: usize,
    event: *mut BaleSubDvdEvent,
) -> i32 {
    if handle.is_null() || event.is_null() || (data.is_null() && size > 0) {
        return E_ARG;
    }
    // SAFETY: caller guarantees `handle` is a live `DvdHandle` used from one thread at a time.
    let decoder = unsafe { &mut *handle.cast::<DvdHandle>() };
    let bytes = if size == 0 {
        &[]
    } else {
        // SAFETY: caller guarantees `data` points to `size` readable bytes (`size > 0`).
        unsafe { core::slice::from_raw_parts(data, size) }
    };
    // SAFETY: caller guarantees `event` is writable.
    let event_out = unsafe { &mut *event };
    catch_unwind(AssertUnwindSafe(|| decoder.decode(bytes, event_out))).unwrap_or(E_DATA)
}

/// Drops any partly assembled SPU (seek or flush). Null is a no-op.
///
/// # Safety
/// `handle` must be null or a live handle from [`bale_sub_dvd_create`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_sub_dvd_reset(handle: *mut c_void) {
    if !handle.is_null() {
        // SAFETY: caller guarantees `handle` is a live `DvdHandle` used from one thread at a time.
        let decoder = unsafe { &mut *handle.cast::<DvdHandle>() };
        let _ = catch_unwind(AssertUnwindSafe(|| decoder.reset()));
    }
}

/// Destroys a handle created by [`bale_sub_dvd_create`]. Null is a no-op.
///
/// # Safety
/// `handle` must be null or a live handle from [`bale_sub_dvd_create`], never used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_sub_dvd_destroy(handle: *mut c_void) {
    if !handle.is_null() {
        // SAFETY: caller hands back the handle from `bale_sub_dvd_create`.
        let _ = catch_unwind(AssertUnwindSafe(|| {
            // SAFETY: non-null (checked above), and the caller hands back a handle from bale_sub_dvd_create exactly
            // once (# Safety).
            drop(unsafe { Box::from_raw(handle.cast::<DvdHandle>()) });
        }));
    }
}

#[cfg(test)]
#[path = "dvd_tests.rs"]
mod tests;
