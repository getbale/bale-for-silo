//! DVB subtitle (ETSI EN 300 743) decoder (`bale_sub_dvb_*` ABI 1): an alternative to FFmpeg's
//! `dvbsub` decoder.
//!
//! Written from the standard's segment and pixel-string syntax, not from FFmpeg's LGPL
//! `dvbsubdec` source. Output follows FFmpeg's decoder (default options) where the standard leaves
//! room: one PAL8 [`BaleSubBitmapRect`] per displayed region that has had an object drawn into it,
//! rects in reverse page-composition order, a 4/16/256-entry palette (`0xAARRGGBB`, straight
//! alpha), start 0 and end = page_time_out seconds; an event with no rects clears the screen.
//!
//! Deliberate differences from FFmpeg, where the standard is followed instead: with no CLUT
//! segment the standard's default CLUT is used (FFmpeg's `compute_clut` auto invents one); a
//! 2-bit-coded last CLUT entry is applied; pixels skipped by the non-modifying colour flag still
//! advance the x position; the canvas is the display definition or 720x576 from the first event.
//!
//! Allocations are bounded: a region is at most 4096x2160 and all regions together at most
//! 16 MiB; at most 64 regions, 64 CLUTs, 256 object references per region and 64 rects per event.
//! Packets are parsed in place (no buffering), so their size needs no cap.

use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};

use super::bitmap::BaleSubBitmapRect;

/// Returned by [`bale_sub_dvb_abi_version`]; bumped whenever a `bale_sub_dvb_*` export or
/// [`BaleSubDvbEvent`] changes.
pub const ABI_VERSION: u32 = 1;

/// `bale_sub_dvb_decode` result: `*event` was filled (`count` may be 0: clear the screen).
pub const EVENT: i32 = 1;
/// `bale_sub_dvb_decode` result: the packet only updated state.
pub const NONE: i32 = 0;
/// `bale_sub_dvb_decode` error: null handle or pointer.
pub const E_ARG: i32 = -1;
/// `bale_sub_dvb_decode` error: malformed segment (it and the rest of the packet are dropped,
/// earlier segments stay applied; handle stays usable).
pub const E_DATA: i32 = -2;
/// `bale_sub_dvb_decode` error: a region over the size caps or over 64 regions/CLUTs (that
/// segment and the rest of the packet are dropped).
pub const E_SIZE: i32 = -3;

/// Decoded DVB subtitle event returned by [`bale_sub_dvb_decode`].
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct BaleSubDvbEvent {
    /// Relative to the packet's pts; always 0.
    pub start_ms: u32,
    /// Relative; page_time_out * 1000, 0 = no time-out.
    pub end_ms: u32,
    /// The display definition's size (sticky), else 720x576.
    pub canvas_w: i32,
    pub canvas_h: i32,
    /// Owned by the handle, valid until the next decode, reset or destroy; null when `count` is 0.
    pub rects: *const BaleSubBitmapRect,
    /// 0..=64; 0 = clear.
    pub count: i32,
    /// Must be zero.
    pub reserved: [u32; 3],
}

/// Region size caps: 4096x2160 per region and 16 MiB of region pixels in total (see REPORT.md).
pub const MAX_REGION_W: usize = 4096;
pub const MAX_REGION_H: usize = 2160;
pub const MAX_REGION_BYTES: usize = 16 << 20;
/// At most this many regions, CLUTs and object references are kept per epoch.
pub const MAX_REGIONS: usize = 64;
pub const MAX_CLUTS: usize = 64;
pub const MAX_OBJECT_REFS: usize = 256;
/// Output rects per event (the wrapper's own limit is 64).
pub const MAX_RECTS: usize = 64;

#[derive(Debug, Clone, PartialEq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    /// 4, 16 or 256 entries, 0xAARRGGBB straight alpha.
    pub palette: Vec<u32>,
    /// w*h indices, linesize w.
    pub indices: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    pub start_ms: u32,
    /// page_time_out * 1000; 0 = no time-out given.
    pub end_ms: u32,
    pub canvas_w: i32,
    pub canvas_h: i32,
    /// Empty = clear the screen.
    pub rects: Vec<Rect>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// Malformed segment; the rest of the packet is dropped, state stays usable.
    Data,
    /// A region over the size caps; the segment is dropped.
    Size,
}

#[derive(Clone)]
struct Clut {
    id: u8,
    version: u8,
    c2: [u32; 4],
    c4: [u32; 16],
    c8: [u32; 256],
}

struct Region {
    id: u8,
    version: u8,
    w: usize,
    h: usize,
    depth: u8, // 2, 4 or 8
    clut: u8,
    bg: [u8; 3], // background pixel code for 8, 4, 2 bit
    objects: Vec<(u16, usize, usize)>,
    pixels: Vec<u8>,
    drawn: bool,
}

#[derive(Default)]
struct Page {
    version: Option<u8>,
    time_out: u8,
    regions: Vec<(u8, i32, i32)>,
}

#[derive(Clone, Copy)]
struct Dds {
    w: i32,
    h: i32,
    x: i32,
    y: i32,
}

#[derive(Default)]
pub struct Decoder {
    page: Page,
    regions: Vec<Region>,
    cluts: Vec<Clut>,
    dds: Option<Dds>,
}

// ------------------------------------------------------------------ colours

/// BT.601 limited-range Y'CbCr to R'G'B' in 10-bit fixed point (coefficients 255/219 and 255/224 scaled).
fn ycc_to_argb(y: u8, cr: u8, cb: u8, t: u8) -> u32 {
    const fn fix(v: f64) -> i32 {
        (v * 1024.0 + 0.5) as i32
    }
    const KY: i32 = fix(255.0 / 219.0);
    const KRV: i32 = fix(1.402 * 255.0 / 224.0);
    const KGU: i32 = fix(0.344136 * 255.0 / 224.0);
    const KGV: i32 = fix(0.714136 * 255.0 / 224.0);
    const KBU: i32 = fix(1.772 * 255.0 / 224.0);
    let yy = (i32::from(y) - 16) * KY;
    let u = i32::from(cb) - 128;
    let v = i32::from(cr) - 128;
    let c = |s: i32| ((s + 512) >> 10).clamp(0, 255) as u32;
    let r = c(yy + KRV * v);
    let g = c(yy - KGU * u - KGV * v);
    let b = c(yy + KBU * u);
    // Y = 0 signals full transparency (§7.2.4); the colour itself is kept.
    let a = if y == 0 { 0 } else { 255 - u32::from(t) };
    a << 24 | r << 16 | g << 8 | b
}

fn argb(a: u32, r: u32, g: u32, b: u32) -> u32 {
    a << 24 | r << 16 | g << 8 | b
}

/// The default CLUTs of §10 (expressed there in R, G, B and T).
fn default_clut(id: u8) -> Clut {
    let mut c = Clut {
        id,
        version: 0xFF,
        c2: [0; 4],
        c4: [0; 16],
        c8: [0; 256],
    };
    c.c2 = [
        0,
        argb(255, 255, 255, 255),
        argb(255, 0, 0, 0),
        argb(255, 127, 127, 127),
    ];
    for i in 1..16u32 {
        let v = if i < 8 { 255 } else { 127 };
        let bit = |m: u32| if i & m != 0 { v } else { 0 };
        c.c4[i as usize] = argb(255, bit(1), bit(2), bit(4));
    }
    for i in 1..256u32 {
        let b = |m: u32| u32::from(i & m != 0);
        c.c8[i as usize] = if i < 8 {
            argb(63, 255 * b(1), 255 * b(2), 255 * b(4))
        } else {
            match i & 0x88 {
                0x00 => argb(
                    255,
                    85 * b(1) + 170 * b(0x10),
                    85 * b(2) + 170 * b(0x20),
                    85 * b(4) + 170 * b(0x40),
                ),
                0x08 => argb(
                    127,
                    85 * b(1) + 170 * b(0x10),
                    85 * b(2) + 170 * b(0x20),
                    85 * b(4) + 170 * b(0x40),
                ),
                0x80 => argb(
                    255,
                    127 + 43 * b(1) + 85 * b(0x10),
                    127 + 43 * b(2) + 85 * b(0x20),
                    127 + 43 * b(4) + 85 * b(0x40),
                ),
                _ => argb(
                    255,
                    43 * b(1) + 85 * b(0x10),
                    43 * b(2) + 85 * b(0x20),
                    43 * b(4) + 85 * b(0x40),
                ),
            }
        };
    }
    c
}

// ------------------------------------------------------------------ bit reader

struct Bits<'a> {
    d: &'a [u8],
    pos: usize, // in bits
}

impl<'a> Bits<'a> {
    fn new(d: &'a [u8]) -> Self {
        Bits { d, pos: 0 }
    }
    fn get(&mut self, n: usize) -> Option<u32> {
        let mut v = 0u32;
        for _ in 0..n {
            let byte = *self.d.get(self.pos >> 3)?;
            v = (v << 1) | u32::from((byte >> (7 - (self.pos & 7))) & 1);
            self.pos += 1;
        }
        Some(v)
    }
    fn byte_pos(&self) -> usize {
        self.pos.div_ceil(8)
    }
}

// ------------------------------------------------------------------ pixel data (§7.2.5.1, §7.2.5.2)

const MAP24: [u8; 4] = [0x0, 0x7, 0x8, 0xF];
const MAP28: [u8; 4] = [0x00, 0x77, 0x88, 0xFF];

fn map48_default() -> [u8; 16] {
    core::array::from_fn(|i| (i as u8) * 0x11)
}

/// Runs of (pixel code, count) from one pixel-code string; returns the bytes consumed.
fn string2(d: &[u8], out: &mut Vec<(u8, usize)>) -> usize {
    let mut b = Bits::new(d);
    while let Some(c) = b.get(2) {
        if c != 0 {
            out.push((c as u8, 1));
            continue;
        }
        match b.get(1) {
            Some(1) => {
                let (Some(l), Some(c)) = (b.get(3), b.get(2)) else {
                    break;
                };
                out.push((c as u8, l as usize + 3));
            }
            Some(0) => match b.get(1) {
                Some(1) => out.push((0, 1)),
                Some(0) => match b.get(2) {
                    Some(0) => break,
                    Some(1) => out.push((0, 2)),
                    Some(2) => {
                        let (Some(l), Some(c)) = (b.get(4), b.get(2)) else {
                            break;
                        };
                        out.push((c as u8, l as usize + 12));
                    }
                    Some(3) => {
                        let (Some(l), Some(c)) = (b.get(8), b.get(2)) else {
                            break;
                        };
                        out.push((c as u8, l as usize + 29));
                    }
                    _ => break,
                },
                _ => break,
            },
            _ => break,
        }
    }
    b.byte_pos()
}

fn string4(d: &[u8], out: &mut Vec<(u8, usize)>) -> usize {
    let mut b = Bits::new(d);
    while let Some(c) = b.get(4) {
        if c != 0 {
            out.push((c as u8, 1));
            continue;
        }
        match b.get(1) {
            Some(0) => match b.get(3) {
                Some(0) => break,
                Some(l) => out.push((0, l as usize + 2)),
                None => break,
            },
            Some(1) => match b.get(1) {
                Some(0) => {
                    let (Some(l), Some(c)) = (b.get(2), b.get(4)) else {
                        break;
                    };
                    out.push((c as u8, l as usize + 4));
                }
                Some(1) => match b.get(2) {
                    Some(0) => out.push((0, 1)),
                    Some(1) => out.push((0, 2)),
                    Some(2) => {
                        let (Some(l), Some(c)) = (b.get(4), b.get(4)) else {
                            break;
                        };
                        out.push((c as u8, l as usize + 9));
                    }
                    Some(3) => {
                        let (Some(l), Some(c)) = (b.get(8), b.get(4)) else {
                            break;
                        };
                        out.push((c as u8, l as usize + 25));
                    }
                    _ => break,
                },
                _ => break,
            },
            _ => break,
        }
    }
    b.byte_pos()
}

fn string8(d: &[u8], out: &mut Vec<(u8, usize)>) -> usize {
    let mut b = Bits::new(d);
    while let Some(c) = b.get(8) {
        if c != 0 {
            out.push((c as u8, 1));
            continue;
        }
        match b.get(1) {
            Some(0) => match b.get(7) {
                Some(0) | None => break,
                Some(l) => out.push((0, l as usize)),
            },
            Some(1) => {
                let (Some(l), Some(c)) = (b.get(7), b.get(8)) else {
                    break;
                };
                if l >= 3 {
                    out.push((c as u8, l as usize));
                }
            }
            _ => break,
        }
    }
    b.byte_pos()
}

/// Draws one field of pixel data into a region at (x0, y0), field 0 = top (even lines), 1 = bottom.
fn draw_field(r: &mut Region, d: &[u8], x0: usize, y0: usize, field: usize, non_mod: bool) {
    let (w, h, depth) = (r.w, r.h, r.depth);
    let mut map24 = MAP24;
    let mut map28 = MAP28;
    let mut map48 = map48_default();
    let mut x = x0;
    let mut y = y0 + field;
    let mut i = 0;
    let mut runs = Vec::new();
    while i < d.len() {
        let t = d[i];
        i += 1;
        runs.clear();
        let bits = match t {
            0x10 => {
                i += string2(&d[i..], &mut runs);
                2
            }
            0x11 => {
                i += string4(&d[i..], &mut runs);
                4
            }
            0x12 => {
                i += string8(&d[i..], &mut runs);
                8
            }
            0x20 => {
                let Some(m) = d.get(i..i + 2) else { return };
                map24 = [m[0] >> 4, m[0] & 15, m[1] >> 4, m[1] & 15];
                i += 2;
                continue;
            }
            0x21 => {
                let Some(m) = d.get(i..i + 4) else { return };
                map28.copy_from_slice(m);
                i += 4;
                continue;
            }
            0x22 => {
                let Some(m) = d.get(i..i + 16) else { return };
                map48.copy_from_slice(m);
                i += 16;
                continue;
            }
            0xF0 => {
                x = x0;
                y += 2;
                continue;
            }
            _ => continue, // reserved data_type: skip the byte
        };
        for &(code, n) in &runs {
            let v = match (bits, depth) {
                (2, 2) | (4, 4) | (8, 8) => code,
                (2, 4) => map24[code as usize & 3],
                (2, 8) => map28[code as usize & 3],
                (4, 8) => map48[code as usize & 15],
                _ => {
                    // A deeper string than the region (not allowed by §7.2.5): skipped.
                    x = x.saturating_add(n);
                    continue;
                }
            };
            if y < h && x < w && !(non_mod && code == 1) {
                let end = (x + n).min(w);
                r.pixels[y * w + x..y * w + end].fill(v);
            }
            x = x.saturating_add(n);
        }
    }
}

// ------------------------------------------------------------------ segments

fn be16(d: &[u8], i: usize) -> usize {
    usize::from(d[i]) << 8 | usize::from(d[i + 1])
}

impl Decoder {
    pub fn new() -> Self {
        Self::default()
    }

    /// Drops every page, region, CLUT and display definition (seek or flush).
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    fn clear_epoch(&mut self) {
        self.regions.clear();
        self.cluts.clear();
        self.page.regions.clear();
    }

    /// Decodes one packet: a PES data field (optionally still starting with 0x20 0x00) holding segments.
    pub fn decode(&mut self, pkt: &[u8]) -> Result<Option<Event>, Error> {
        let mut d = pkt;
        if d.len() >= 2 && d[0] == 0x20 && d[1] == 0x00 {
            d = &d[2..];
        }
        let mut seen = 0u8;
        let mut event = None;
        let mut err = None;
        let mut i = 0;
        while i + 6 <= d.len() && d[i] == 0x0F {
            let t = d[i + 1];
            let len = be16(d, i + 4);
            let Some(body) = d.get(i + 6..i + 6 + len) else {
                err = Some(Error::Data);
                break;
            };
            i += 6 + len;
            let r = match t {
                0x10 => {
                    seen |= 1;
                    self.page_composition(body)
                }
                0x11 => {
                    seen |= 2;
                    self.region_composition(body)
                }
                0x12 => {
                    seen |= 4;
                    self.clut_definition(body)
                }
                0x13 => {
                    seen |= 8;
                    self.object_data(body)
                }
                0x14 => self.display_definition(body),
                0x80 => {
                    event = Some(self.display());
                    Ok(())
                }
                _ => Ok(()), // disparity signalling, alternative CLUT, stuffing: ignored
            };
            if let Err(e) = r {
                err = Some(e);
                break;
            }
        }
        // A packet with all four composition segments but no end-of-display-set segment is shown anyway.
        if event.is_none() && seen == 15 {
            event = Some(self.display());
        }
        match (event, err) {
            (Some(e), _) => Ok(Some(e)),
            (None, Some(e)) => Err(e),
            (None, None) => Ok(None),
        }
    }

    fn page_composition(&mut self, b: &[u8]) -> Result<(), Error> {
        if b.len() < 2 {
            return Err(Error::Data);
        }
        let version = b[1] >> 4;
        if self.page.version == Some(version) {
            return Ok(());
        }
        let state = (b[1] >> 2) & 3;
        if state == 1 || state == 2 {
            self.clear_epoch();
        }
        self.page.version = Some(version);
        self.page.time_out = b[0];
        self.page.regions.clear();
        for e in b[2..].as_chunks::<6>().0.iter().take(MAX_REGIONS) {
            self.page
                .regions
                .push((e[0], be16(e, 2) as i32, be16(e, 4) as i32));
        }
        Ok(())
    }

    fn region_composition(&mut self, b: &[u8]) -> Result<(), Error> {
        if b.len() < 10 {
            return Err(Error::Data);
        }
        let id = b[0];
        let version = b[1] >> 4;
        let fill = b[1] & 8 != 0;
        let (w, h) = (be16(b, 2), be16(b, 4));
        let depth = match (b[6] >> 2) & 7 {
            1 => 2,
            2 => 4,
            3 => 8,
            _ => return Err(Error::Data),
        };
        if w == 0 || h == 0 {
            return Err(Error::Data);
        }
        if w > MAX_REGION_W || h > MAX_REGION_H {
            return Err(Error::Size);
        }
        let idx = match self.regions.iter().position(|r| r.id == id) {
            // FFmpeg re-applies a region composition even when its version repeats (a page or CLUT with a
            // repeated version is skipped); the standard lets a decoder do either.
            Some(k) => k,
            None => {
                if self.regions.len() >= MAX_REGIONS {
                    return Err(Error::Size);
                }
                self.regions.push(Region {
                    id,
                    version,
                    w: 0,
                    h: 0,
                    depth,
                    clut: 0,
                    bg: [0; 3],
                    objects: Vec::new(),
                    pixels: Vec::new(),
                    drawn: false,
                });
                self.regions.len() - 1
            }
        };
        let others: usize = self
            .regions
            .iter()
            .enumerate()
            .filter(|(k, _)| *k != idx)
            .map(|(_, r)| r.pixels.len())
            .sum();
        if others + w * h > MAX_REGION_BYTES {
            return Err(Error::Size);
        }
        let r = &mut self.regions[idx];
        r.version = version;
        r.clut = b[7];
        r.bg = [b[8], b[9] >> 4, (b[9] >> 2) & 3];
        let fresh = r.w != w || r.h != h || r.depth != depth || r.pixels.is_empty();
        r.depth = depth;
        if fresh {
            r.w = w;
            r.h = h;
            r.pixels = vec![0; w * h];
            r.drawn = false;
        }
        if fill || fresh {
            let code = match depth {
                8 => r.bg[0],
                4 => r.bg[1],
                _ => r.bg[2],
            };
            r.pixels.fill(code);
        }
        r.objects.clear();
        let mut k = 10;
        while k + 6 <= b.len() {
            let oid = be16(b, k) as u16;
            let ty = b[k + 2] >> 6;
            let x = be16(b, k + 2) & 0x0FFF;
            let y = be16(b, k + 4) & 0x0FFF;
            k += if ty == 1 || ty == 2 { 8 } else { 6 };
            if r.objects.len() < MAX_OBJECT_REFS {
                r.objects.push((oid, x, y));
            }
        }
        Ok(())
    }

    fn clut_definition(&mut self, b: &[u8]) -> Result<(), Error> {
        if b.len() < 2 {
            return Err(Error::Data);
        }
        let id = b[0];
        let version = b[1] >> 4;
        let idx = match self.cluts.iter().position(|c| c.id == id) {
            Some(k) => {
                if self.cluts[k].version == version {
                    return Ok(());
                }
                k
            }
            None => {
                if self.cluts.len() >= MAX_CLUTS {
                    return Err(Error::Size);
                }
                self.cluts.push(default_clut(id));
                self.cluts.len() - 1
            }
        };
        let c = &mut self.cluts[idx];
        c.version = version;
        let mut k = 2;
        while k + 2 <= b.len() {
            let entry = b[k];
            let flags = b[k + 1];
            let (y, cr, cb, t) = if flags & 1 != 0 {
                let Some(v) = b.get(k + 2..k + 6) else {
                    return Err(Error::Data);
                };
                k += 6;
                (v[0], v[1], v[2], v[3])
            } else {
                let Some(v) = b.get(k + 2..k + 4) else {
                    return Err(Error::Data);
                };
                k += 4;
                let v = u16::from_be_bytes([v[0], v[1]]);
                (
                    ((v >> 10) as u8) << 2,
                    (((v >> 6) & 15) as u8) << 4,
                    (((v >> 2) & 15) as u8) << 4,
                    ((v & 3) as u8) << 6,
                )
            };
            let col = ycc_to_argb(y, cr, cb, t);
            if flags & 0x80 != 0 && entry < 4 {
                c.c2[entry as usize] = col;
            }
            if flags & 0x40 != 0 && entry < 16 {
                c.c4[entry as usize] = col;
            }
            if flags & 0x20 != 0 {
                c.c8[entry as usize] = col;
            }
        }
        Ok(())
    }

    fn object_data(&mut self, b: &[u8]) -> Result<(), Error> {
        if b.len() < 3 {
            return Err(Error::Data);
        }
        let oid = be16(b, 0) as u16;
        let coding = (b[2] >> 2) & 3;
        let non_mod = b[2] & 2 != 0;
        if coding != 0 {
            return Ok(()); // character-coded objects need a font the stream does not carry
        }
        if b.len() < 7 {
            return Err(Error::Data);
        }
        let (tl, bl) = (be16(b, 3), be16(b, 5));
        let Some(top) = b.get(7..7 + tl) else {
            return Err(Error::Data);
        };
        let bottom = if bl == 0 {
            top
        } else {
            let Some(bot) = b.get(7 + tl..7 + tl + bl) else {
                return Err(Error::Data);
            };
            bot
        };
        for r in self.regions.iter_mut() {
            let refs: Vec<(usize, usize)> = r
                .objects
                .iter()
                .filter(|o| o.0 == oid)
                .map(|o| (o.1, o.2))
                .collect();
            for (x, y) in refs {
                draw_field(r, top, x, y, 0, non_mod);
                draw_field(r, bottom, x, y, 1, non_mod);
                r.drawn = true;
            }
        }
        Ok(())
    }

    fn display_definition(&mut self, b: &[u8]) -> Result<(), Error> {
        if b.len() < 5 {
            return Err(Error::Data);
        }
        let window = b[0] & 8 != 0;
        let mut dds = Dds {
            w: be16(b, 1) as i32 + 1,
            h: be16(b, 3) as i32 + 1,
            x: 0,
            y: 0,
        };
        if window {
            if b.len() < 13 {
                return Err(Error::Data);
            }
            dds.x = be16(b, 5) as i32;
            dds.y = be16(b, 9) as i32;
        }
        self.dds = Some(dds);
        Ok(())
    }

    fn display(&self) -> Event {
        let (cw, ch, ox, oy) = match self.dds {
            Some(d) => (d.w, d.h, d.x, d.y),
            None => (720, 576, 0, 0),
        };
        let mut rects = Vec::new();
        for &(id, x, y) in self.page.regions.iter().rev() {
            let Some(r) = self.regions.iter().find(|r| r.id == id) else {
                continue;
            };
            if !r.drawn || rects.len() >= MAX_RECTS {
                continue;
            }
            let clut = self
                .cluts
                .iter()
                .find(|c| c.id == r.clut)
                .cloned()
                .unwrap_or_else(|| default_clut(r.clut));
            let palette = match r.depth {
                2 => clut.c2.to_vec(),
                4 => clut.c4.to_vec(),
                _ => clut.c8.to_vec(),
            };
            rects.push(Rect {
                x: x + ox,
                y: y + oy,
                w: r.w as i32,
                h: r.h as i32,
                palette,
                indices: r.pixels.clone(),
            });
        }
        Event {
            start_ms: 0,
            end_ms: u32::from(self.page.time_out) * 1000,
            canvas_w: cw,
            canvas_h: ch,
            rects,
        }
    }
}

// ------------------------------------------------------------------ C ABI

struct DvbHandle {
    /// Kept for a later page filter; ABI 1 uses segments of every page (FFmpeg's default).
    #[allow(dead_code)]
    codec_private: Vec<u8>,
    decoder: Decoder,
    /// Rect storage behind `rects` (indices and palettes the C rects point into).
    out: Vec<Rect>,
    rects: Vec<BaleSubBitmapRect>,
}

impl DvbHandle {
    fn new(codec_private: &[u8]) -> Self {
        Self {
            codec_private: codec_private.to_vec(),
            decoder: Decoder::new(),
            out: Vec::new(),
            rects: Vec::new(),
        }
    }

    fn decode(&mut self, data: &[u8], event_out: &mut BaleSubDvbEvent) -> i32 {
        match self.decoder.decode(data) {
            Ok(Some(ev)) => {
                self.out = ev.rects;
                self.rects = self
                    .out
                    .iter()
                    .map(|r| BaleSubBitmapRect {
                        x: r.x,
                        y: r.y,
                        w: r.w,
                        h: r.h,
                        linesize: r.w,
                        nb_colors: r.palette.len() as i32,
                        indices: r.indices.as_ptr(),
                        palette: r.palette.as_ptr(),
                    })
                    .collect();
                *event_out = BaleSubDvbEvent {
                    start_ms: ev.start_ms,
                    end_ms: ev.end_ms,
                    canvas_w: ev.canvas_w,
                    canvas_h: ev.canvas_h,
                    rects: if self.rects.is_empty() {
                        core::ptr::null()
                    } else {
                        self.rects.as_ptr()
                    },
                    count: self.rects.len() as i32,
                    reserved: [0; 3],
                };
                EVENT
            }
            Ok(None) => NONE,
            Err(Error::Data) => E_DATA,
            Err(Error::Size) => E_SIZE,
        }
    }

    fn reset(&mut self) {
        self.decoder.reset();
        self.rects = Vec::new();
        self.out = Vec::new();
    }

    /// After a caught panic the state may be half updated: start a fresh epoch.
    fn reset_after_panic(&mut self) {
        let codec_private = core::mem::take(&mut self.codec_private);
        *self = Self::new(&[]);
        self.codec_private = codec_private;
    }
}

/// Returns the DVB subtitle decoder ABI version (1).
#[unsafe(no_mangle)]
pub extern "C" fn bale_sub_dvb_abi_version() -> u32 {
    ABI_VERSION
}

/// Creates a DVB subtitle decoder. `codec_private` is the Matroska `CodecPrivate` / FFmpeg
/// extradata (may be null with `size == 0`); it does not change the output in ABI 1. Returns null
/// on invalid arguments or failure.
///
/// # Safety
/// When `size > 0`, `codec_private` must point to `size` readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_sub_dvb_create(codec_private: *const u8, size: usize) -> *mut c_void {
    if codec_private.is_null() && size > 0 {
        return core::ptr::null_mut();
    }
    let bytes = if size == 0 {
        &[]
    } else {
        // SAFETY: caller guarantees `codec_private` points to `size` readable bytes (`size > 0`).
        unsafe { core::slice::from_raw_parts(codec_private, size) }
    };
    match catch_unwind(AssertUnwindSafe(|| DvbHandle::new(bytes))) {
        Ok(handle) => Box::into_raw(Box::new(handle)).cast(),
        Err(_) => core::ptr::null_mut(),
    }
}

/// Decodes one packet (a PES data field, with or without its leading `0x20 0x00`) into `*event`.
///
/// # Safety
/// `handle` must be null or a live handle from [`bale_sub_dvb_create`]. When `size > 0`, `data`
/// must point to `size` readable bytes. `event` must be null or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_sub_dvb_decode(
    handle: *mut c_void,
    data: *const u8,
    size: usize,
    event: *mut BaleSubDvbEvent,
) -> i32 {
    if handle.is_null() || event.is_null() || (data.is_null() && size > 0) {
        return E_ARG;
    }
    // SAFETY: caller guarantees `handle` is a live `DvbHandle` used from one thread at a time.
    let decoder = unsafe { &mut *handle.cast::<DvbHandle>() };
    let bytes = if size == 0 {
        &[]
    } else {
        // SAFETY: caller guarantees `data` points to `size` readable bytes (`size > 0`).
        unsafe { core::slice::from_raw_parts(data, size) }
    };
    // SAFETY: caller guarantees `event` is writable.
    let event_out = unsafe { &mut *event };
    match catch_unwind(AssertUnwindSafe(|| decoder.decode(bytes, event_out))) {
        Ok(result) => result,
        Err(_) => {
            decoder.reset_after_panic();
            E_DATA
        }
    }
}

/// Drops all page, region, CLUT and display-definition state (seek or flush). Null is a no-op.
///
/// # Safety
/// `handle` must be null or a live handle from [`bale_sub_dvb_create`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_sub_dvb_reset(handle: *mut c_void) {
    if !handle.is_null() {
        // SAFETY: caller guarantees `handle` is a live `DvbHandle` used from one thread at a time.
        let decoder = unsafe { &mut *handle.cast::<DvbHandle>() };
        if catch_unwind(AssertUnwindSafe(|| decoder.reset())).is_err() {
            decoder.reset_after_panic();
        }
    }
}

/// Destroys a handle created by [`bale_sub_dvb_create`]. Null is a no-op.
///
/// # Safety
/// `handle` must be null or a live handle from [`bale_sub_dvb_create`], never used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_sub_dvb_destroy(handle: *mut c_void) {
    if !handle.is_null() {
        // SAFETY: caller hands back the handle from `bale_sub_dvb_create`.
        let _ = catch_unwind(AssertUnwindSafe(|| {
            // SAFETY: non-null (checked above), and the caller hands back a handle from bale_sub_dvb_create exactly
            // once (# Safety).
            drop(unsafe { Box::from_raw(handle.cast::<DvbHandle>()) });
        }));
    }
}

#[cfg(test)]
#[path = "dvb_tests.rs"]
mod tests;
