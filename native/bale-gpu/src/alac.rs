//! ALAC (Apple Lossless) decoder C ABI (`bale_alac_*`, ABI 1, `include/bale_alac.h`), backed by the `alac`
//! crate (vendored from Bale's fork in `vendor/alac`: bounded `StreamInfo`, rice overflow fixes).
//!
//! Output is interleaved, right-justified `i32` in WAVE channel order (FFmpeg's ALAC channel layouts).
//! Buffers are sized once at create; a packet never allocates. Every export catches panics as a backstop.

use core::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};

/// Returned by [`bale_alac_abi_version`]; bumped whenever a `bale_alac_*` export changes.
pub const ABI_VERSION: u32 = 1;

/// `bale_alac_decode` result: `*block` was filled.
pub const BLOCK: i32 = 1;
/// `bale_alac_decode` result: null handle/pointer or empty packet.
pub const E_ARG: i32 = -1;
/// `bale_alac_decode` result: the frame failed to decode; the handle stays usable.
pub const E_DATA: i32 = -2;

/// Size of the ALACSpecificConfig `bale_alac_create` takes.
pub const CONFIG_SIZE: usize = 24;

/// Largest frame length `bale_alac_create` accepts.
pub const MAX_FRAME_LENGTH: u32 = 65536;

/// Decoded PCM block returned by [`bale_alac_decode`]. Layout matches `include/bale_alac.h`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct BaleAlacBlock {
    pub pcm: *const i32,
    pub channel_mask: u64,
    pub channels: u32,
    pub bits_per_sample: u32,
    pub sample_rate: u32,
    pub samples: u32,
    pub reserved: [u32; 2],
}

#[cfg(target_pointer_width = "64")]
const _: () = assert!(core::mem::size_of::<BaleAlacBlock>() == 40);

/// FFmpeg's `ff_alac_channel_layout_offsets`: `out[MAP[n-1][i]] = alac[i]`.
const CHANNEL_MAP: [[u8; 8]; 8] = [
    [0, 0, 0, 0, 0, 0, 0, 0],
    [0, 1, 0, 0, 0, 0, 0, 0],
    [2, 0, 1, 0, 0, 0, 0, 0],
    [2, 0, 1, 3, 0, 0, 0, 0],
    [2, 0, 1, 3, 4, 0, 0, 0],
    [2, 0, 1, 4, 5, 3, 0, 0],
    [2, 0, 1, 4, 5, 6, 3, 0],
    [2, 6, 7, 0, 1, 4, 5, 3],
];

/// FFmpeg's ALAC channel layouts as WAVE channel masks, by channel count.
const CHANNEL_MASK: [u64; 8] = [0x4, 0x3, 0x7, 0x107, 0x37, 0x3F, 0x13F, 0xFF];

/// The ALACSpecificConfig fields Bale checks before handing the config to the crate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Config {
    frame_length: u32,
    bit_depth: u8,
    kb: u8,
    channels: u8,
    sample_rate: u32,
}

fn be_u32(bytes: &[u8]) -> u32 {
    u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

/// Parses and bounds the 24-byte config (frameLength 1..=65536, channels 1..=8, depth 16/20/24/32,
/// kb 1..=31, sampleRate > 0). Returns `None` for anything else.
fn parse_config(config: &[u8]) -> Option<Config> {
    if config.len() != CONFIG_SIZE {
        return None;
    }
    let parsed = Config {
        frame_length: be_u32(&config[0..4]),
        bit_depth: config[5],
        kb: config[8],
        channels: config[9],
        sample_rate: be_u32(&config[20..24]),
    };
    let valid = (1..=MAX_FRAME_LENGTH).contains(&parsed.frame_length)
        && (1..=8).contains(&parsed.channels)
        && matches!(parsed.bit_depth, 16 | 20 | 24 | 32)
        && (1..=31).contains(&parsed.kb)
        && parsed.sample_rate > 0;
    valid.then_some(parsed)
}

struct AlacDecoder {
    decoder: alac::Decoder,
    config: Config,
    /// Crate output (ALAC channel order, top-aligned), `frame_length * channels`.
    raw: Box<[i32]>,
    /// Handle-owned output (WAVE order, right-justified), `frame_length * channels`.
    pcm: Box<[i32]>,
}

impl AlacDecoder {
    fn new(bytes: &[u8]) -> Option<Self> {
        let config = parse_config(bytes)?;
        let info = alac::StreamInfo::from_cookie(bytes).ok()?;
        if info.channels() != config.channels
            || info.bit_depth() != config.bit_depth
            || info.max_frames_per_packet() != config.frame_length
        {
            return None;
        }
        let total = config.frame_length as usize * config.channels as usize;
        Some(Self {
            decoder: alac::Decoder::new(info),
            config,
            raw: vec![0; total].into_boxed_slice(),
            pcm: vec![0; total].into_boxed_slice(),
        })
    }

    fn decode(&mut self, data: &[u8], block_out: &mut BaleAlacBlock) -> i32 {
        let channels = self.config.channels as usize;
        let decoded_len = match self.decoder.decode_packet::<i32>(data, &mut self.raw) {
            Ok(out) => out.len(),
            Err(_) => return E_DATA,
        };
        let samples = decoded_len / channels;
        if samples == 0
            || decoded_len % channels != 0
            || samples > self.config.frame_length as usize
        {
            return E_DATA;
        }
        let shift = 32 - u32::from(self.config.bit_depth);
        let map = &CHANNEL_MAP[channels - 1][..channels];
        for (src, dst) in self.raw[..decoded_len]
            .chunks_exact(channels)
            .zip(self.pcm.chunks_exact_mut(channels))
        {
            for (&sample, &to) in src.iter().zip(map) {
                dst[to as usize] = sample >> shift;
            }
        }
        *block_out = BaleAlacBlock {
            pcm: self.pcm.as_ptr(),
            channel_mask: CHANNEL_MASK[channels - 1],
            channels: channels as u32,
            bits_per_sample: u32::from(self.config.bit_depth),
            sample_rate: self.config.sample_rate,
            samples: samples as u32,
            reserved: [0; 2],
        };
        BLOCK
    }
}

/// Returns the ALAC decoder ABI version (1).
#[unsafe(no_mangle)]
pub extern "C" fn bale_alac_abi_version() -> u32 {
    ABI_VERSION
}

/// Creates an ALAC decoder from the 24-byte ALACSpecificConfig. Returns null for an out-of-range config
/// (see `include/bale_alac.h`) or on failure.
///
/// # Safety
/// When `config_size > 0`, `config` must be null or point to `config_size` readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_alac_create(config: *const u8, config_size: usize) -> *mut c_void {
    if config.is_null() || config_size != CONFIG_SIZE {
        return core::ptr::null_mut();
    }
    // SAFETY: caller guarantees `config` points to `config_size` readable bytes.
    let bytes = unsafe { core::slice::from_raw_parts(config, config_size) };
    catch_unwind(|| AlacDecoder::new(bytes))
        .ok()
        .flatten()
        .map_or(core::ptr::null_mut(), |decoder| {
            Box::into_raw(Box::new(decoder)).cast()
        })
}

/// Decodes one packet holding one whole ALAC frame. Returns [`BLOCK`] or a negative error.
///
/// # Safety
/// `handle` must be null or a live handle from [`bale_alac_create`], used by one thread at a time. When
/// `size > 0`, `data` must point to `size` readable bytes. `block` must be null or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_alac_decode(
    handle: *mut c_void,
    data: *const u8,
    size: usize,
    block: *mut BaleAlacBlock,
) -> i32 {
    if handle.is_null() || data.is_null() || block.is_null() || size == 0 {
        return E_ARG;
    }
    // SAFETY: caller guarantees `handle` is a live `AlacDecoder` used from one thread at a time.
    let decoder = unsafe { &mut *handle.cast::<AlacDecoder>() };
    // SAFETY: caller guarantees `data` points to `size` readable bytes.
    let bytes = unsafe { core::slice::from_raw_parts(data, size) };
    // SAFETY: caller guarantees `block` is writable.
    let block_out = unsafe { &mut *block };
    // A panic leaves only scratch buffers half-written; the next packet overwrites them.
    catch_unwind(AssertUnwindSafe(|| decoder.decode(bytes, block_out))).unwrap_or(E_DATA)
}

/// Destroys a handle created by [`bale_alac_create`]. Null is a no-op.
///
/// # Safety
/// `handle` must be null or a live handle from [`bale_alac_create`], never used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_alac_destroy(handle: *mut c_void) {
    if !handle.is_null() {
        let _ = catch_unwind(|| {
            // SAFETY: caller hands back the handle from `bale_alac_create`.
            drop(unsafe { Box::from_raw(handle.cast::<AlacDecoder>()) });
        });
    }
}

#[cfg(test)]
mod tests;
