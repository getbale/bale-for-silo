//! MPEG-1/2 audio Layer I/II decoder C ABI (`bale_mpa_*`, ABI 1, `include/bale_mpa.h`), backed by the
//! `nanomp3-core` crate (a pure-Rust port of minimp3, feature `layer12`).
//!
//! Output is interleaved `f32`. The decoder state and the PCM buffer are allocated once at create; a packet
//! never allocates. Every export catches panics as a backstop.

use core::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};

/// Returned by [`bale_mpa_abi_version`]; bumped whenever a `bale_mpa_*` export changes.
pub const ABI_VERSION: u32 = 1;

/// `bale_mpa_decode` result: `*block` was filled.
pub const BLOCK: i32 = 1;
/// `bale_mpa_decode` result: null handle/pointer or empty packet.
pub const E_ARG: i32 = -1;
/// `bale_mpa_decode` result: no valid frame in the packet; the handle stays usable.
pub const E_DATA: i32 = -2;
/// `bale_mpa_decode` result: the frame's rate, channels or layer differ from create; `*block` not filled.
pub const E_FORMAT: i32 = -3;

/// `bale_mpa_create` layers bit for Layer I.
pub const LAYER_1: u32 = 1;
/// `bale_mpa_create` layers bit for Layer II.
pub const LAYER_2: u32 = 2;

/// Samples per channel of the longest frame (Layer II).
pub const MAX_SAMPLES: u32 = 1152;

/// MPEG-1 and MPEG-2 LSF sample rates (MPEG-2.5 is Layer III only).
const SAMPLE_RATES: [u32; 6] = [16000, 22050, 24000, 32000, 44100, 48000];

/// Decoded PCM block returned by [`bale_mpa_decode`]. Layout matches `include/bale_mpa.h`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct BaleMpaBlock {
    pub pcm: *const f32,
    pub channels: u32,
    pub sample_rate: u32,
    pub samples: u32,
    pub layer: u32,
    pub reserved: [u32; 2],
}

#[cfg(target_pointer_width = "64")]
const _: () = assert!(core::mem::size_of::<BaleMpaBlock>() == 32);

// The handle's buffer is exactly what the crate requires.
const _: () = assert!(nanomp3_core::MAX_SAMPLES_PER_FRAME == MAX_SAMPLES as usize * 2);

struct MpaDecoder {
    decoder: nanomp3_core::Decoder,
    channels: u32,
    sample_rate: u32,
    layers: u32,
    pcm: [f32; nanomp3_core::MAX_SAMPLES_PER_FRAME],
}

impl MpaDecoder {
    fn new(channels: u32, sample_rate: u32, layers: u32) -> Self {
        Self {
            decoder: nanomp3_core::Decoder::new(),
            channels,
            sample_rate,
            layers,
            pcm: [0.0; nanomp3_core::MAX_SAMPLES_PER_FRAME],
        }
    }

    /// Clears the filterbank state and the PCM buffer (a seek or flush).
    fn reset(&mut self) {
        self.decoder = nanomp3_core::Decoder::new();
        self.pcm.fill(0.0);
    }

    /// Rebuilds the decoder fresh after a caught panic, keeping the create arguments.
    fn reset_after_panic(&mut self) {
        *self = Self::new(self.channels, self.sample_rate, self.layers);
    }

    fn valid(channels: u32, sample_rate: u32, layers: u32) -> bool {
        matches!(channels, 1 | 2)
            && SAMPLE_RATES.contains(&sample_rate)
            && layers != 0
            && layers & !(LAYER_1 | LAYER_2) == 0
    }

    fn decode(&mut self, data: &[u8], block_out: &mut BaleMpaBlock) -> i32 {
        let info = match self.decoder.decode(data, &mut self.pcm) {
            (_, Ok(info)) => info,
            (_, Err(_)) => return E_DATA,
        };
        let layer = u32::from(info.layer);
        let layer_allowed = matches!(layer, 1 | 2) && self.layers & (1 << (layer - 1)) != 0;
        if !layer_allowed
            || u32::from(info.channels.num()) != self.channels
            || info.sample_rate != self.sample_rate
        {
            return E_FORMAT;
        }
        let expected = if layer == 1 {
            384
        } else {
            MAX_SAMPLES as usize
        };
        if info.samples_produced != expected {
            return E_DATA;
        }
        *block_out = BaleMpaBlock {
            pcm: self.pcm.as_ptr(),
            channels: self.channels,
            sample_rate: self.sample_rate,
            samples: expected as u32,
            layer,
            reserved: [0; 2],
        };
        BLOCK
    }
}

/// Returns the MPEG audio decoder ABI version (1).
#[unsafe(no_mangle)]
pub extern "C" fn bale_mpa_abi_version() -> u32 {
    ABI_VERSION
}

/// Creates a Layer I/II decoder. Returns null for out-of-range arguments (see `include/bale_mpa.h`) or on
/// failure.
#[unsafe(no_mangle)]
pub extern "C" fn bale_mpa_create(channels: u32, sample_rate: u32, layers: u32) -> *mut c_void {
    if !MpaDecoder::valid(channels, sample_rate, layers) {
        return core::ptr::null_mut();
    }
    catch_unwind(|| Box::new(MpaDecoder::new(channels, sample_rate, layers)))
        .map_or(core::ptr::null_mut(), |decoder| {
            Box::into_raw(decoder).cast()
        })
}

/// Decodes one packet holding one whole frame. Returns [`BLOCK`] or a negative error.
///
/// # Safety
/// `handle` must be null or a live handle from [`bale_mpa_create`], used by one thread at a time. When
/// `size > 0`, `data` must point to `size` readable bytes. `block` must be null or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_mpa_decode(
    handle: *mut c_void,
    data: *const u8,
    size: usize,
    block: *mut BaleMpaBlock,
) -> i32 {
    if handle.is_null() || data.is_null() || block.is_null() || size == 0 {
        return E_ARG;
    }
    // SAFETY: caller guarantees `handle` is a live `MpaDecoder` used from one thread at a time.
    let decoder = unsafe { &mut *handle.cast::<MpaDecoder>() };
    // SAFETY: caller guarantees `data` points to `size` readable bytes.
    let bytes = unsafe { core::slice::from_raw_parts(data, size) };
    // SAFETY: caller guarantees `block` is writable.
    let block_out = unsafe { &mut *block };
    // A panic leaves only the PCM buffer and filterbank state half-written; the next frame overwrites them.
    catch_unwind(AssertUnwindSafe(|| decoder.decode(bytes, block_out))).unwrap_or(E_DATA)
}

/// Clears the decoder state carried between frames (a seek or flush). Null is a no-op.
///
/// # Safety
/// `handle` must be null or a live handle from [`bale_mpa_create`], used by one thread at a time.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_mpa_reset(handle: *mut c_void) {
    if !handle.is_null() {
        // SAFETY: caller guarantees `handle` is a live `MpaDecoder` used from one thread at a time.
        let decoder = unsafe { &mut *handle.cast::<MpaDecoder>() };
        if catch_unwind(AssertUnwindSafe(|| decoder.reset())).is_err() {
            decoder.reset_after_panic();
        }
    }
}

/// Destroys a handle created by [`bale_mpa_create`]. Null is a no-op.
///
/// # Safety
/// `handle` must be null or a live handle from [`bale_mpa_create`], never used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_mpa_destroy(handle: *mut c_void) {
    if !handle.is_null() {
        let _ = catch_unwind(|| {
            // SAFETY: caller hands back the handle from `bale_mpa_create`.
            drop(unsafe { Box::from_raw(handle.cast::<MpaDecoder>()) });
        });
    }
}

#[cfg(test)]
mod tests;
