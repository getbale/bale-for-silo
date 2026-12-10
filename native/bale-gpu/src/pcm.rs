//! PCM / LPCM decoder C ABI (`bale_pcm_*`, ABI 1, `include/bale_pcm.h`): container PCM (WAV, Matroska
//! `A_PCM/*`, MOV/MP4 `sowt`/`twos`/`in24`/`in32`/`fl32`/`fl64`/`lpcm`/`ipcm`/`fpcm`/`raw `), Blu-ray LPCM
//! (M2TS, 4-byte header per packet) and DVD-Video LPCM (MPEG-PS, 3-byte header, 20/24-bit sample groups).
//!
//! Written from the format descriptions and checked bit-exactly against FFmpeg's `pcm_*`, `pcm_bluray` and
//! `pcm_dvd` decoders; no FFmpeg code is copied. The output is interleaved in exactly the sample format FFmpeg's
//! decoder for the codec outputs (U8, S16, S32 left-justified, FLT or DBL), so a caller that resamples
//! FFmpeg's frames sees no difference.
//!
//! The DVD carry is a fixed array; the output buffer is reserved at create and grows (never shrinks) only
//! when a packet is larger than any before. Every export catches panics as a backstop.

use core::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};

/// Returned by [`bale_pcm_abi_version`]; bumped whenever a `bale_pcm_*` export changes.
pub const ABI_VERSION: u32 = 1;

/// `bale_pcm_decode` result: the packet completed no sample frame (DVD bytes carried to the next packet).
pub const NO_OUTPUT: i32 = 0;
/// `bale_pcm_decode` result: `*block` was filled, same format as the previous block.
pub const BLOCK: i32 = 1;
/// `bale_pcm_decode` result: `*block` was filled, and its rate, channels, mask or sample format differ from
/// the previous block (or it is the first block of a Blu-ray/DVD handle).
pub const FORMAT_CHANGED: i32 = 2;
/// `bale_pcm_decode` result: null handle/pointer or empty packet.
pub const E_ARG: i32 = -1;
/// `bale_pcm_decode` result: packet too short for one sample frame or header, or an internal failure.
pub const E_DATA: i32 = -2;
/// `bale_pcm_decode` result: a Blu-ray/DVD header asks for something unsupported; `*block` not filled.
pub const E_FORMAT: i32 = -3;

/// Codec ids (`bale_pcm_create`).
pub const CODEC_U8: u32 = 1;
pub const CODEC_S8: u32 = 2;
pub const CODEC_S16LE: u32 = 3;
pub const CODEC_S16BE: u32 = 4;
pub const CODEC_S24LE: u32 = 5;
pub const CODEC_S24BE: u32 = 6;
pub const CODEC_S32LE: u32 = 7;
pub const CODEC_S32BE: u32 = 8;
pub const CODEC_F32LE: u32 = 9;
pub const CODEC_F32BE: u32 = 10;
pub const CODEC_F64LE: u32 = 11;
pub const CODEC_F64BE: u32 = 12;
pub const CODEC_BLURAY: u32 = 13;
pub const CODEC_DVD: u32 = 14;

/// Output sample formats (`BalePcmBlock::format`), all interleaved.
pub const FORMAT_U8: u32 = 1;
pub const FORMAT_S16: u32 = 2;
pub const FORMAT_S32: u32 = 3;
pub const FORMAT_FLT: u32 = 4;
pub const FORMAT_DBL: u32 = 5;

/// Highest channel count container PCM accepts.
pub const MAX_CHANNELS: u32 = 32;

/// Output bytes reserved at create.
const INITIAL_OUT_BYTES: usize = 64 * 1024;
/// Largest DVD block: 7 channels x 24-bit = 7 groups of 12 bytes.
const DVD_MAX_BLOCK: usize = 84;

/// Decoded PCM block returned by [`bale_pcm_decode`]. Layout matches `include/bale_pcm.h`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct BalePcmBlock {
    pub data: *const c_void,
    pub channel_mask: u64,
    pub format: u32,
    pub bits_per_raw_sample: u32,
    pub channels: u32,
    pub frames: u32,
    pub sample_rate: u32,
    pub bytes: u32,
    pub reserved: [u32; 2],
}

#[cfg(target_pointer_width = "64")]
const _: () = assert!(core::mem::size_of::<BalePcmBlock>() == 48);

// WAVEFORMATEXTENSIBLE / AV_CH_* bits.
const FL: u64 = 0x1;
const FR: u64 = 0x2;
const FC: u64 = 0x4;
const LFE: u64 = 0x8;
const BL: u64 = 0x10;
const BR: u64 = 0x20;
const BC: u64 = 0x100;
const SL: u64 = 0x200;
const SR: u64 = 0x400;

/// Blu-ray channel-assignment code -> (mask, output slot -> coded slot, coded channels incl. padding).
/// Coded order is L R C Ls Rs LFE / L R C Ls Lb Rb Rs LFE; the output is in mask-bit order.
fn bluray_layout(code: u8) -> Option<(u64, &'static [usize], usize)> {
    Some(match code {
        1 => (FC, &[0], 2),
        3 => (FL | FR, &[0, 1], 2),
        4 => (FL | FR | FC, &[0, 1, 2], 4),
        5 => (FL | FR | BC, &[0, 1, 2], 4),
        6 => (FL | FR | FC | BC, &[0, 1, 2, 3], 4),
        7 => (FL | FR | SL | SR, &[0, 1, 2, 3], 4),
        8 => (FL | FR | FC | SL | SR, &[0, 1, 2, 3, 4], 6),
        9 => (FL | FR | FC | LFE | SL | SR, &[0, 1, 2, 5, 3, 4], 6),
        10 => (FL | FR | FC | BL | BR | SL | SR, &[0, 1, 2, 4, 5, 3, 6], 8),
        11 => (
            FL | FR | FC | LFE | BL | BR | SL | SR,
            &[0, 1, 2, 7, 4, 5, 3, 6],
            8,
        ),
        _ => return None,
    })
}

/// FFmpeg's default layout for a channel count (what it reports for DVD LPCM).
fn default_mask(channels: u32) -> u64 {
    match channels {
        1 => FC,
        2 => FL | FR,
        3 => FL | FR | LFE,
        4 => FL | FR | FC | BC,
        5 => FL | FR | FC | BL | BR,
        6 => FL | FR | FC | LFE | BL | BR,
        7 => FL | FR | FC | LFE | BC | SL | SR,
        8 => FL | FR | FC | LFE | BL | BR | SL | SR,
        _ => 0,
    }
}

/// Bytes per sample of container PCM, 0 for Blu-ray/DVD.
fn width(codec: u32) -> usize {
    match codec {
        CODEC_U8 | CODEC_S8 => 1,
        CODEC_S16LE | CODEC_S16BE => 2,
        CODEC_S24LE | CODEC_S24BE => 3,
        CODEC_S32LE | CODEC_S32BE | CODEC_F32LE | CODEC_F32BE => 4,
        CODEC_F64LE | CODEC_F64BE => 8,
        _ => 0,
    }
}

/// Output format and bytes per sample for integer samples of `bits` significant bits.
fn int_format(bits: u32) -> (u32, usize) {
    match bits {
        8 => (FORMAT_U8, 1),
        16 => (FORMAT_S16, 2),
        _ => (FORMAT_S32, 4),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Format {
    format: u32,
    bits: u32,
    channels: u32,
    rate: u32,
    mask: u64,
}

struct DvdState {
    /// Header bits that matter (frame number masked out); `None` until a valid header.
    header: Option<u32>,
    channels: u32,
    bits: u32,
    rate: u32,
    block_size: usize,
    frames_per_block: usize,
    carry: [u8; DVD_MAX_BLOCK],
    carry_len: usize,
}

impl Default for DvdState {
    fn default() -> Self {
        Self {
            header: None,
            channels: 0,
            bits: 0,
            rate: 0,
            block_size: 0,
            frames_per_block: 0,
            carry: [0; DVD_MAX_BLOCK],
            carry_len: 0,
        }
    }
}

struct PcmDecoder {
    codec: u32,
    channels: u32,
    mask: u64,
    /// Output buffer; `u64` keeps every sample format aligned.
    out: Vec<u64>,
    dvd: DvdState,
    /// Format of the last Blu-ray/DVD block returned.
    last: Option<Format>,
}

/// Writes integer samples (right-justified at `bits`) in FFmpeg's output format.
struct IntWriter<'a> {
    out: &'a mut [u8],
    pos: usize,
    bits: u32,
}

impl IntWriter<'_> {
    #[inline]
    fn push(&mut self, v: i32) {
        match self.bits {
            8 => {
                self.out[self.pos] = (v + 128) as u8;
                self.pos += 1;
            }
            16 => {
                self.out[self.pos..self.pos + 2].copy_from_slice(&(v as i16).to_ne_bytes());
                self.pos += 2;
            }
            bits => {
                let s = ((v as u32) << (32 - bits)) as i32;
                self.out[self.pos..self.pos + 4].copy_from_slice(&s.to_ne_bytes());
                self.pos += 4;
            }
        }
    }
}

impl PcmDecoder {
    fn valid(codec: u32, channels: u32, mask: u64) -> bool {
        match codec {
            CODEC_BLURAY | CODEC_DVD => channels == 0 && mask == 0,
            CODEC_U8..=CODEC_F64BE => {
                (1..=MAX_CHANNELS).contains(&channels)
                    && (mask == 0 || mask.count_ones() == channels)
            }
            _ => false,
        }
    }

    fn new(codec: u32, channels: u32, mask: u64) -> Self {
        Self {
            codec,
            channels,
            mask,
            out: Vec::with_capacity(INITIAL_OUT_BYTES / 8),
            dvd: DvdState::default(),
            last: None,
        }
    }

    /// Drops the DVD bytes carried between packets (a seek or flush). The last reported format is kept.
    fn reset(&mut self) {
        self.dvd.carry_len = 0;
    }

    /// Rebuilds the state fresh after a caught panic, keeping the create arguments.
    fn reset_after_panic(&mut self) {
        *self = Self::new(self.codec, self.channels, self.mask);
    }

    /// Output bytes for `n` bytes, grown if needed.
    fn out_bytes(&mut self, n: usize) -> &mut [u8] {
        let words = n.div_ceil(8);
        if self.out.len() < words {
            self.out.resize(words, 0);
        }
        // SAFETY: `out` holds at least `words * 8` initialised bytes; u8 has no alignment needs.
        unsafe { core::slice::from_raw_parts_mut(self.out.as_mut_ptr().cast::<u8>(), n) }
    }

    fn decode(&mut self, pkt: &[u8], block: &mut BalePcmBlock) -> i32 {
        let result = match self.codec {
            CODEC_BLURAY => self.decode_bluray(pkt),
            CODEC_DVD => self.decode_dvd(pkt),
            _ => self.decode_plain(pkt),
        };
        let (fmt, frames, bytes) = match result {
            Ok(Some((_, 0, _)) | None) => return NO_OUTPUT,
            Ok(Some(r)) => r,
            Err(code) => return code,
        };
        *block = BalePcmBlock {
            data: self.out.as_ptr().cast(),
            channel_mask: fmt.mask,
            format: fmt.format,
            bits_per_raw_sample: fmt.bits,
            channels: fmt.channels,
            frames: frames as u32,
            sample_rate: fmt.rate,
            bytes: bytes as u32,
            reserved: [0; 2],
        };
        if self.codec == CODEC_BLURAY || self.codec == CODEC_DVD {
            let changed = self.last != Some(fmt);
            self.last = Some(fmt);
            if changed {
                return FORMAT_CHANGED;
            }
        }
        BLOCK
    }

    fn decode_plain(&mut self, pkt: &[u8]) -> Result<Option<(Format, usize, usize)>, i32> {
        let codec = self.codec;
        let w = width(codec);
        let frame = w * self.channels as usize;
        if pkt.len() < frame {
            return Err(E_DATA);
        }
        let frames = pkt.len() / frame; // a trailing partial frame is dropped, as FFmpeg does
        let data = &pkt[..frames * frame];
        let (format, out_w, bits) = match codec {
            CODEC_U8 | CODEC_S8 => (FORMAT_U8, 1, 8),
            CODEC_S16LE | CODEC_S16BE => (FORMAT_S16, 2, 16),
            CODEC_S24LE | CODEC_S24BE => (FORMAT_S32, 4, 24),
            CODEC_S32LE | CODEC_S32BE => (FORMAT_S32, 4, 32),
            CODEC_F32LE | CODEC_F32BE => (FORMAT_FLT, 4, 32),
            _ => (FORMAT_DBL, 8, 64),
        };
        let bytes = data.len() / w * out_w;
        let out = self.out_bytes(bytes);
        match codec {
            CODEC_U8 => out.copy_from_slice(data),
            CODEC_S8 => {
                for (o, &b) in out.iter_mut().zip(data) {
                    *o = b ^ 0x80;
                }
            }
            CODEC_S24LE | CODEC_S24BE => {
                for (o, b) in out
                    .as_chunks_mut::<4>()
                    .0
                    .iter_mut()
                    .zip(data.as_chunks::<3>().0)
                {
                    let v = if codec == CODEC_S24LE {
                        i32::from_le_bytes([0, b[0], b[1], b[2]])
                    } else {
                        i32::from_be_bytes([b[0], b[1], b[2], 0])
                    };
                    o.copy_from_slice(&v.to_ne_bytes());
                }
            }
            _ => {
                // Same width in and out: a byte swap into native order when the source endianness differs.
                let big = matches!(codec, CODEC_S16BE | CODEC_S32BE | CODEC_F32BE | CODEC_F64BE);
                if big == cfg!(target_endian = "big") {
                    out.copy_from_slice(data);
                } else {
                    for (o, b) in out.chunks_exact_mut(w).zip(data.chunks_exact(w)) {
                        for (d, s) in o.iter_mut().zip(b.iter().rev()) {
                            *d = *s;
                        }
                    }
                }
            }
        }
        let fmt = Format {
            format,
            bits,
            channels: self.channels,
            rate: 0,
            mask: self.mask,
        };
        Ok(Some((fmt, frames, bytes)))
    }

    fn decode_bluray(&mut self, pkt: &[u8]) -> Result<Option<(Format, usize, usize)>, i32> {
        if pkt.len() < 4 {
            return Err(E_DATA);
        }
        let h = &pkt[..4];
        // 20-bit (code 2) is refused, as FFmpeg does.
        let bits = match h[3] >> 6 {
            1 => 16u32,
            3 => 24,
            _ => return Err(E_FORMAT),
        };
        let rate = match h[2] & 0x0f {
            1 => 48000u32,
            4 => 96000,
            5 => 192000,
            _ => return Err(E_FORMAT),
        };
        let (mask, map, coded) = bluray_layout(h[2] >> 4).ok_or(E_FORMAT)?;
        let in_w = (bits / 8) as usize;
        let frame = coded * in_w;
        let body = &pkt[4..];
        let frames = body.len() / frame;
        let ch = map.len();
        let (format, out_w) = int_format(bits);
        let bytes = frames * ch * out_w;
        let mut wr = IntWriter {
            out: self.out_bytes(bytes),
            pos: 0,
            bits,
        };
        for f in body.chunks_exact(frame) {
            for &src in map {
                let b = &f[src * in_w..];
                wr.push(if bits == 16 {
                    i32::from(i16::from_be_bytes([b[0], b[1]]))
                } else {
                    i32::from_be_bytes([b[0], b[1], b[2], 0]) >> 8
                });
            }
        }
        let fmt = Format {
            format,
            bits,
            channels: ch as u32,
            rate,
            mask,
        };
        Ok(Some((fmt, frames, bytes)))
    }

    fn dvd_header(&mut self, h: &[u8]) -> Result<(), i32> {
        // The frame number (low bits of h[0]) is ignored; any other change re-parses the header and drops
        // the carry (h[2], dynamic range, is part of the key as in the FFmpeg-checked prototype).
        let key = u32::from(h[0] & 0xe0) | u32::from(h[1]) << 8 | u32::from(h[2]) << 16;
        if self.dvd.header == Some(key) {
            return Ok(());
        }
        self.dvd.header = None;
        self.dvd.carry_len = 0;
        let bits = 16 + u32::from((h[1] >> 6) & 3) * 4;
        if bits == 28 {
            return Err(E_FORMAT);
        }
        let ch = 1 + u32::from(h[1] & 7);
        let s = &mut self.dvd;
        s.bits = bits;
        s.channels = ch;
        s.rate = [48000, 96000, 44100, 32000][usize::from((h[1] >> 4) & 3)];
        if bits == 16 {
            s.block_size = ch as usize * 2;
            s.frames_per_block = 1;
        } else {
            // Groups of four sample values: four 16-bit MSB words, then the low bits. A block is the
            // smallest run of groups that ends on a whole sample frame.
            let group_bytes = 4 * bits as usize / 8;
            let groups = match ch {
                1 | 2 | 4 => 1,
                8 => 2,
                n => n as usize,
            };
            s.block_size = groups * group_bytes;
            s.frames_per_block = groups * 4 / ch as usize;
        }
        s.header = Some(key);
        Ok(())
    }

    fn decode_dvd(&mut self, pkt: &[u8]) -> Result<Option<(Format, usize, usize)>, i32> {
        if pkt.len() < 3 {
            return Err(E_DATA);
        }
        self.dvd_header(&pkt[..3])?;
        let mut body = &pkt[3..];
        let (bs, bits, ch) = (self.dvd.block_size, self.dvd.bits, self.dvd.channels);
        let carry_len = self.dvd.carry_len;
        let blocks = (carry_len + body.len()) / bs;
        if blocks == 0 {
            // Fewer bytes than one block: kept for the next packet. (FFmpeg drops them when nothing was
            // carried; real DVD packs never get here.)
            self.dvd.carry[carry_len..carry_len + body.len()].copy_from_slice(body);
            self.dvd.carry_len += body.len();
            return Ok(None);
        }
        let frames = blocks * self.dvd.frames_per_block;
        let (format, out_w) = int_format(bits);
        let bytes = frames * ch as usize * out_w;
        let mut carry = [0u8; DVD_MAX_BLOCK];
        if carry_len > 0 {
            let take = bs - carry_len;
            carry[..carry_len].copy_from_slice(&self.dvd.carry[..carry_len]);
            carry[carry_len..bs].copy_from_slice(&body[..take]);
            body = &body[take..];
        }
        let whole = body.len() / bs * bs;
        let mut wr = IntWriter {
            out: self.out_bytes(bytes),
            pos: 0,
            bits,
        };
        if carry_len > 0 {
            dvd_block(&carry[..bs], bits, ch, &mut wr);
        }
        for blk in body[..whole].chunks_exact(bs) {
            dvd_block(blk, bits, ch, &mut wr);
        }
        debug_assert_eq!(wr.pos, bytes);
        let rest = &body[whole..];
        self.dvd.carry[..rest.len()].copy_from_slice(rest);
        self.dvd.carry_len = rest.len();
        let fmt = Format {
            format,
            bits,
            channels: ch,
            rate: self.dvd.rate,
            mask: default_mask(ch),
        };
        Ok(Some((fmt, frames, bytes)))
    }
}

fn dvd_block(b: &[u8], bits: u32, ch: u32, out: &mut IntWriter<'_>) {
    let word = |x: &[u8], i: usize| i32::from(i16::from_be_bytes([x[2 * i], x[2 * i + 1]]));
    match bits {
        16 => {
            for x in b.as_chunks::<2>().0 {
                out.push(i32::from(i16::from_be_bytes([x[0], x[1]])));
            }
        }
        20 | 24 if ch == 1 => {
            // Mono: pairs of two MSB words and their low bits (5 bytes for 20-bit, 6 for 24-bit).
            let pair = if bits == 20 { 5 } else { 6 };
            for p in b.chunks_exact(pair) {
                if bits == 20 {
                    out.push(word(p, 0) << 4 | i32::from(p[4] >> 4));
                    out.push(word(p, 1) << 4 | i32::from(p[4] & 0x0f));
                } else {
                    out.push(word(p, 0) << 8 | i32::from(p[4]));
                    out.push(word(p, 1) << 8 | i32::from(p[5]));
                }
            }
        }
        20 => {
            for g in b.as_chunks::<10>().0 {
                out.push(word(g, 0) << 4 | i32::from(g[8] >> 4));
                out.push(word(g, 1) << 4 | i32::from(g[8] & 0x0f));
                out.push(word(g, 2) << 4 | i32::from(g[9] >> 4));
                out.push(word(g, 3) << 4 | i32::from(g[9] & 0x0f));
            }
        }
        _ => {
            for g in b.as_chunks::<12>().0 {
                for i in 0..4 {
                    out.push(word(g, i) << 8 | i32::from(g[8 + i]));
                }
            }
        }
    }
}

/// Returns the PCM decoder ABI version (1).
#[unsafe(no_mangle)]
pub extern "C" fn bale_pcm_abi_version() -> u32 {
    ABI_VERSION
}

/// Creates a PCM decoder. Returns null for out-of-range arguments (see `include/bale_pcm.h`) or on failure.
#[unsafe(no_mangle)]
pub extern "C" fn bale_pcm_create(codec: u32, channels: u32, channel_mask: u64) -> *mut c_void {
    if !PcmDecoder::valid(codec, channels, channel_mask) {
        return core::ptr::null_mut();
    }
    catch_unwind(|| Box::new(PcmDecoder::new(codec, channels, channel_mask)))
        .map_or(core::ptr::null_mut(), |decoder| {
            Box::into_raw(decoder).cast()
        })
}

/// Decodes one packet. Returns [`NO_OUTPUT`], [`BLOCK`], [`FORMAT_CHANGED`] or a negative error.
///
/// # Safety
/// `handle` must be null or a live handle from [`bale_pcm_create`], used by one thread at a time. When
/// `size > 0`, `data` must point to `size` readable bytes. `block` must be null or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_pcm_decode(
    handle: *mut c_void,
    data: *const u8,
    size: usize,
    block: *mut BalePcmBlock,
) -> i32 {
    if handle.is_null() || data.is_null() || block.is_null() || size == 0 {
        return E_ARG;
    }
    // SAFETY: caller guarantees `handle` is a live `PcmDecoder` used from one thread at a time.
    let decoder = unsafe { &mut *handle.cast::<PcmDecoder>() };
    // SAFETY: caller guarantees `data` points to `size` readable bytes.
    let bytes = unsafe { core::slice::from_raw_parts(data, size) };
    // SAFETY: caller guarantees `block` is writable.
    let block_out = unsafe { &mut *block };
    match catch_unwind(AssertUnwindSafe(|| decoder.decode(bytes, block_out))) {
        Ok(code) => code,
        Err(_) => {
            decoder.reset_after_panic();
            E_DATA
        }
    }
}

/// Drops the bytes carried between packets (DVD; a seek or flush). Null is a no-op.
///
/// # Safety
/// `handle` must be null or a live handle from [`bale_pcm_create`], used by one thread at a time.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_pcm_reset(handle: *mut c_void) {
    if !handle.is_null() {
        // SAFETY: caller guarantees `handle` is a live `PcmDecoder` used from one thread at a time.
        let decoder = unsafe { &mut *handle.cast::<PcmDecoder>() };
        if catch_unwind(AssertUnwindSafe(|| decoder.reset())).is_err() {
            decoder.reset_after_panic();
        }
    }
}

/// Destroys a handle created by [`bale_pcm_create`]. Null is a no-op.
///
/// # Safety
/// `handle` must be null or a live handle from [`bale_pcm_create`], never used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_pcm_destroy(handle: *mut c_void) {
    if !handle.is_null() {
        let _ = catch_unwind(|| {
            // SAFETY: caller hands back the handle from `bale_pcm_create`.
            drop(unsafe { Box::from_raw(handle.cast::<PcmDecoder>()) });
        });
    }
}

#[cfg(test)]
mod tests;
