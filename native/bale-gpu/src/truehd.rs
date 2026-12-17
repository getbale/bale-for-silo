//! Dolby TrueHD decoder C ABI (`bale_truehd_*`, ABI 1), backed by the `truehd` crate.
//!
//! Channel-based presentations only (2.0, 5.1, 7.1): the Atmos object presentation is never
//! requested or exposed.

use core::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use truehd::process::MAX_PRESENTATIONS;
use truehd::process::decode::{DecodedAccessUnit, Decoder};
use truehd::process::extract::Extractor;
use truehd::process::parse::Parser;
use truehd::structs::channel::ChannelLabel;
use truehd::utils::errors::ExtractError;

/// Returned by [`bale_truehd_abi_version`]; bumped whenever a `bale_truehd_*` export changes.
pub const ABI_VERSION: u32 = 1;

/// `bale_truehd_pull` result: `*block` was filled.
pub const BLOCK: i32 = 1;
/// `bale_truehd_pull` result: no complete access unit left; push the next packet.
pub const NEED_INPUT: i32 = 0;
/// `bale_truehd_push` / `bale_truehd_pull` result: null handle or pointer.
pub const E_ARG: i32 = -1;
/// `bale_truehd_pull` result: an access unit failed to parse or decode; decoder reset to next major sync.
pub const E_DATA: i32 = -2;
/// `bale_truehd_pull` result: channel count or sample rate changed mid-stream; `*block` is still filled.
pub const E_LAYOUT: i32 = -3;

// WAVEFORMATEXTENSIBLE / FFmpeg AV_CH_* channel mask bits.
const CH_FRONT_LEFT: u64 = 1 << 0;
const CH_FRONT_RIGHT: u64 = 1 << 1;
const CH_FRONT_CENTER: u64 = 1 << 2;
const CH_LOW_FREQUENCY: u64 = 1 << 3;
const CH_BACK_LEFT: u64 = 1 << 4;
const CH_BACK_RIGHT: u64 = 1 << 5;
const CH_FRONT_LEFT_OF_CENTER: u64 = 1 << 6;
const CH_FRONT_RIGHT_OF_CENTER: u64 = 1 << 7;
const CH_BACK_CENTER: u64 = 1 << 8;
const CH_SIDE_LEFT: u64 = 1 << 9;
const CH_SIDE_RIGHT: u64 = 1 << 10;
const CH_TOP_CENTER: u64 = 1 << 11;
const CH_TOP_FRONT_LEFT: u64 = 1 << 12;
const CH_TOP_FRONT_CENTER: u64 = 1 << 13;
const CH_TOP_FRONT_RIGHT: u64 = 1 << 14;
const CH_TOP_BACK_LEFT: u64 = 1 << 15;
const CH_TOP_BACK_RIGHT: u64 = 1 << 17;
const CH_LOW_FREQUENCY_2: u64 = 1 << 35;
const CH_TOP_SIDE_LEFT: u64 = 1 << 37;
const CH_TOP_SIDE_RIGHT: u64 = 1 << 38;

/// Maximum channel count supported by channel-based presentations in ABI 1.
const MAX_CHANNELS: usize = 8;

/// Decoded PCM block returned by [`bale_truehd_pull`]. Layout matches `include/bale_truehd.h`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct BaleTrueHdBlock {
    pub pcm: *const i32,
    pub channel_mask: u64,
    pub channels: u32,
    pub sample_rate: u32,
    pub samples: u32,
    pub skipped_units: u32,
    pub samples_per_unit: u32,
    pub reserved: [u32; 3],
}

/// Maps `max_channels` (2, 6, or 8) to the `truehd` crate's channel-based presentation index
/// (0 = 2.0, 1 = 5.1, 2 = 7.1). Presentation 3 (Atmos objects) is never selected.
fn presentation_for_max_channels(max_channels: u32) -> Option<usize> {
    match max_channels {
        2 => Some(0),
        6 => Some(1),
        8 => Some(2),
        _ => None,
    }
}

/// Maps a `truehd` [`ChannelLabel`] to its WAVEFORMATEXTENSIBLE / FFmpeg `AV_CH_*` bit.
fn label_to_wave_bit(label: ChannelLabel) -> u64 {
    match label {
        ChannelLabel::L => CH_FRONT_LEFT,
        ChannelLabel::R => CH_FRONT_RIGHT,
        ChannelLabel::C => CH_FRONT_CENTER,
        ChannelLabel::LFE => CH_LOW_FREQUENCY,
        ChannelLabel::Ls | ChannelLabel::Lsd => CH_SIDE_LEFT,
        ChannelLabel::Rs | ChannelLabel::Rsd => CH_SIDE_RIGHT,
        ChannelLabel::Lb => CH_BACK_LEFT,
        ChannelLabel::Rb => CH_BACK_RIGHT,
        ChannelLabel::Cb => CH_BACK_CENTER,
        ChannelLabel::Lsc | ChannelLabel::Lw => CH_FRONT_LEFT_OF_CENTER,
        ChannelLabel::Rsc | ChannelLabel::Rw => CH_FRONT_RIGHT_OF_CENTER,
        ChannelLabel::Tc => CH_TOP_CENTER,
        ChannelLabel::Tfl => CH_TOP_FRONT_LEFT,
        ChannelLabel::Tfc => CH_TOP_FRONT_CENTER,
        ChannelLabel::Tfr => CH_TOP_FRONT_RIGHT,
        ChannelLabel::Tbl => CH_TOP_BACK_LEFT,
        ChannelLabel::Tbr => CH_TOP_BACK_RIGHT,
        ChannelLabel::Tsl => CH_TOP_SIDE_LEFT,
        ChannelLabel::Tsr => CH_TOP_SIDE_RIGHT,
        ChannelLabel::LFE2 => CH_LOW_FREQUENCY_2,
    }
}

/// Computes the WAVE/FFmpeg `channel_mask` and source-channel reorder table (output slot -> crate
/// channel index, sorted by ascending bit of `channel_mask`) for `labels`.
///
/// Returns `None` if `labels` is empty, exceeds [`MAX_CHANNELS`], or maps two channels to the same bit.
pub(crate) fn channel_layout_from_labels(
    labels: &[ChannelLabel],
) -> Option<(u64, [usize; MAX_CHANNELS], usize)> {
    let count = labels.len();
    if count == 0 || count > MAX_CHANNELS {
        return None;
    }
    let mut mask = 0u64;
    let mut pairs = [(0u64, 0usize); MAX_CHANNELS];
    for (idx, &label) in labels.iter().enumerate() {
        let bit = label_to_wave_bit(label);
        if (mask & bit) != 0 {
            return None;
        }
        mask |= bit;
        pairs[idx] = (bit, idx);
    }
    pairs[..count].sort_unstable_by_key(|&(bit, _)| bit);
    let mut order = [0usize; MAX_CHANNELS];
    for i in 0..count {
        order[i] = pairs[i].1;
    }
    Some((mask, order, count))
}

/// Access unit sample count for the given TrueHD sampling rate.
fn samples_per_unit(sample_rate: u32, fallback: u32) -> u32 {
    match sample_rate {
        44_100 | 48_000 => 40,
        88_200 | 96_000 => 80,
        176_400 | 192_000 => 160,
        _ => fallback,
    }
}

struct TrueHdDecoder {
    presentation: usize,
    extractor: Extractor,
    parser: Parser,
    decoder: Decoder,
    decoded: DecodedAccessUnit,
    pcm: Vec<i32>,
    skipped_units: u32,
    last_layout: Option<(u32, u32, u64)>,
}

impl TrueHdDecoder {
    fn new(presentation: usize) -> Self {
        let mut parser = Parser::default();
        let mut required = [false; MAX_PRESENTATIONS];
        required[presentation] = true;
        parser.set_required_presentations(&required);
        Self {
            presentation,
            extractor: Extractor::default(),
            parser,
            decoder: Decoder::default(),
            decoded: DecodedAccessUnit::default(),
            pcm: Vec::new(),
            skipped_units: 0,
            last_layout: None,
        }
    }

    fn reset(&mut self) {
        self.extractor = Extractor::default();
        self.parser.reset_for_next_major_sync();
        self.decoder.reset_for_next_major_sync();
        self.skipped_units = 0;
    }

    /// After a caught panic the crate state may be half-updated: replace every part with a fresh
    /// one (output resumes at the next major sync). Plain constructors, so this cannot panic again.
    fn reset_after_panic(&mut self) {
        let last_layout = self.last_layout;
        *self = Self::new(self.presentation);
        self.last_layout = last_layout;
    }

    fn push(&mut self, data: &[u8]) {
        if !data.is_empty() {
            self.extractor.push_bytes(data);
        }
    }

    fn pull(&mut self, block: &mut BaleTrueHdBlock) -> i32 {
        loop {
            let frame = match self.extractor.next() {
                Some(Ok(frame)) => frame,
                Some(Err(ExtractError::InsufficientData)) | None => return NEED_INPUT,
                Some(Err(_)) => {
                    self.skipped_units = self.skipped_units.saturating_add(1);
                    self.parser.reset_for_next_major_sync();
                    self.decoder.reset_for_next_major_sync();
                    return E_DATA;
                }
            };

            let au = match self.parser.parse(&frame) {
                Ok(au) => au,
                Err(_) => {
                    self.skipped_units = self.skipped_units.saturating_add(1);
                    self.parser.reset_for_next_major_sync();
                    self.decoder.reset_for_next_major_sync();
                    return E_DATA;
                }
            };

            if self
                .decoder
                .decode_presentation_into(&au, self.presentation, &mut self.decoded)
                .is_err()
            {
                self.skipped_units = self.skipped_units.saturating_add(1);
                self.parser.reset_for_next_major_sync();
                self.decoder.reset_for_next_major_sync();
                return E_DATA;
            }

            let samples = self.decoded.sample_length;
            let channels = self.decoded.channel_count;
            if samples == 0 || channels == 0 {
                self.skipped_units = self.skipped_units.saturating_add(1);
                continue;
            }

            let labels =
                &self.decoded.channel_labels[..channels.min(self.decoded.channel_labels.len())];
            let Some((channel_mask, order, mapped_channels)) = channel_layout_from_labels(labels)
            else {
                self.skipped_units = self.skipped_units.saturating_add(1);
                self.parser.reset_for_next_major_sync();
                self.decoder.reset_for_next_major_sync();
                return E_DATA;
            };
            if mapped_channels != channels {
                self.skipped_units = self.skipped_units.saturating_add(1);
                self.parser.reset_for_next_major_sync();
                self.decoder.reset_for_next_major_sync();
                return E_DATA;
            }

            let total = samples * channels;
            self.pcm.clear();
            self.pcm.reserve(total);
            for row in &self.decoded.pcm_data[..samples] {
                for &src in &order[..channels] {
                    // Signed 24-bit in the top 24 bits of each i32 (FFmpeg AV_SAMPLE_FMT_S32).
                    self.pcm.push(row[src].wrapping_shl(8));
                }
            }

            let sample_rate = self.decoded.sampling_frequency;
            let channels_u32 = channels as u32;
            let samples_u32 = samples as u32;
            let current_layout = (channels_u32, sample_rate, channel_mask);
            let layout_changed = self.last_layout.is_some_and(|prev| prev != current_layout);
            self.last_layout = Some(current_layout);

            *block = BaleTrueHdBlock {
                pcm: self.pcm.as_ptr(),
                channel_mask,
                channels: channels_u32,
                sample_rate,
                samples: samples_u32,
                skipped_units: core::mem::take(&mut self.skipped_units),
                samples_per_unit: samples_per_unit(sample_rate, samples_u32),
                reserved: [0; 3],
            };
            return if layout_changed { E_LAYOUT } else { BLOCK };
        }
    }
}

/// Returns the TrueHD decoder ABI version (1).
#[unsafe(no_mangle)]
pub extern "C" fn bale_truehd_abi_version() -> u32 {
    ABI_VERSION
}

/// Creates a TrueHD decoder for the highest channel-based presentation with at most `max_channels`
/// (2, 6, or 8). Returns null for any other value.
#[unsafe(no_mangle)]
pub extern "C" fn bale_truehd_create(max_channels: u32) -> *mut c_void {
    let Some(presentation) = presentation_for_max_channels(max_channels) else {
        return core::ptr::null_mut();
    };
    Box::into_raw(Box::new(TrueHdDecoder::new(presentation))).cast()
}

/// Appends one demuxed TrueHD packet to the decoder's input buffer.
///
/// # Safety
/// `handle` must be null or a live handle from [`bale_truehd_create`]. When `size > 0`, `data`
/// must point to `size` readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_truehd_push(
    handle: *mut c_void,
    data: *const u8,
    size: usize,
) -> i32 {
    if handle.is_null() || (size > 0 && data.is_null()) {
        return E_ARG;
    }
    // SAFETY: caller guarantees `handle` is a live `TrueHdDecoder` used from one thread at a time.
    let decoder = unsafe { &mut *handle.cast::<TrueHdDecoder>() };
    if size > 0 {
        // SAFETY: caller guarantees `data` points to `size` readable bytes.
        let bytes = unsafe { core::slice::from_raw_parts(data, size) };
        if catch_unwind(AssertUnwindSafe(|| decoder.push(bytes))).is_err() {
            decoder.reset_after_panic();
            return E_DATA;
        }
    }
    0
}

/// Decodes the next buffered access unit into `*block`.
///
/// # Safety
/// `handle` must be null or a live handle from [`bale_truehd_create`]. `block` must be null or
/// point to a writable [`BaleTrueHdBlock`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_truehd_pull(handle: *mut c_void, block: *mut BaleTrueHdBlock) -> i32 {
    if handle.is_null() || block.is_null() {
        return E_ARG;
    }
    // SAFETY: caller guarantees `handle` is a live `TrueHdDecoder` and `block` is writable.
    let decoder = unsafe { &mut *handle.cast::<TrueHdDecoder>() };
    // SAFETY: `block` is non-null (checked at the top), and the caller guarantees it is writable and not aliased during
    // the call (# Safety).
    let block = unsafe { &mut *block };
    catch_unwind(AssertUnwindSafe(|| decoder.pull(block))).unwrap_or_else(|_| {
        decoder.reset_after_panic();
        E_DATA
    })
}

/// Drops buffered input and decoder state; output resumes at the next major sync.
///
/// # Safety
/// `handle` must be null or a live handle from [`bale_truehd_create`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_truehd_reset(handle: *mut c_void) {
    if handle.is_null() {
        return;
    }
    // SAFETY: caller guarantees `handle` is a live `TrueHdDecoder`.
    let decoder = unsafe { &mut *handle.cast::<TrueHdDecoder>() };
    if catch_unwind(AssertUnwindSafe(|| decoder.reset())).is_err() {
        decoder.reset_after_panic();
    }
}

/// Destroys a handle created by [`bale_truehd_create`]. Null is a no-op.
///
/// # Safety
/// `handle` must be null or a live handle from [`bale_truehd_create`], never used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_truehd_destroy(handle: *mut c_void) {
    if handle.is_null() {
        return;
    }
    // SAFETY: caller transfers ownership of the handle from `bale_truehd_create`.
    drop(unsafe { Box::from_raw(handle.cast::<TrueHdDecoder>()) });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn abi_version_is_one() {
        assert_eq!(bale_truehd_abi_version(), 1);
    }

    #[test]
    fn create_validates_max_channels() {
        for invalid in [0, 1, 3, 4, 5, 7, 9, 12, 16, u32::MAX] {
            assert!(
                bale_truehd_create(invalid).is_null(),
                "expected null for max_channels={invalid}"
            );
        }
        for valid in [2, 6, 8] {
            let h = bale_truehd_create(valid);
            assert!(!h.is_null(), "expected handle for max_channels={valid}");
            // SAFETY: `h` was just created by `bale_truehd_create`.
            unsafe { bale_truehd_destroy(h) };
        }
    }

    #[test]
    fn null_args_return_e_arg_and_are_safe() {
        let mut block = BaleTrueHdBlock {
            pcm: core::ptr::null(),
            channel_mask: 0,
            channels: 0,
            sample_rate: 0,
            samples: 0,
            skipped_units: 0,
            samples_per_unit: 0,
            reserved: [0; 3],
        };
        let dummy = [0u8; 4];
        // SAFETY: null pointers are explicitly handled by the C ABI.
        unsafe {
            assert_eq!(
                bale_truehd_push(core::ptr::null_mut(), dummy.as_ptr(), dummy.len()),
                E_ARG
            );
            assert_eq!(bale_truehd_pull(core::ptr::null_mut(), &mut block), E_ARG);
            bale_truehd_reset(core::ptr::null_mut());
            bale_truehd_destroy(core::ptr::null_mut());
        }

        let h = bale_truehd_create(8);
        assert!(!h.is_null());
        // SAFETY: `h` is a live handle; null data with size > 0 and null block are tested.
        unsafe {
            assert_eq!(bale_truehd_push(h, core::ptr::null(), 4), E_ARG);
            assert_eq!(bale_truehd_push(h, core::ptr::null(), 0), 0);
            assert_eq!(bale_truehd_pull(h, core::ptr::null_mut()), E_ARG);
            assert_eq!(bale_truehd_pull(h, &mut block), NEED_INPUT);
            bale_truehd_destroy(h);
        }
    }

    #[test]
    fn channel_masks_and_reorder_match_wave_order() {
        // 2.0 stereo: FL FR (0x3)
        let (mask, order, count) =
            channel_layout_from_labels(&[ChannelLabel::L, ChannelLabel::R]).unwrap();
        assert_eq!(count, 2);
        assert_eq!(mask, 0x3);
        assert_eq!(mask.count_ones(), 2);
        assert_eq!(&order[..2], &[0, 1]);

        // 5.1(side): FL FR FC LFE SL SR (0x60f)
        let (mask, order, count) = channel_layout_from_labels(&[
            ChannelLabel::L,
            ChannelLabel::R,
            ChannelLabel::C,
            ChannelLabel::LFE,
            ChannelLabel::Ls,
            ChannelLabel::Rs,
        ])
        .unwrap();
        assert_eq!(count, 6);
        assert_eq!(mask, 0x60f);
        assert_eq!(mask.count_ones(), 6);
        assert_eq!(&order[..6], &[0, 1, 2, 3, 4, 5]);

        // 7.1: crate emits L R C LFE Ls Rs Lb Rb; WAVE ascending order is FL FR FC LFE BL BR SL SR (0x63f).
        let (mask, order, count) = channel_layout_from_labels(&[
            ChannelLabel::L,
            ChannelLabel::R,
            ChannelLabel::C,
            ChannelLabel::LFE,
            ChannelLabel::Ls,
            ChannelLabel::Rs,
            ChannelLabel::Lb,
            ChannelLabel::Rb,
        ])
        .unwrap();
        assert_eq!(count, 8);
        assert_eq!(mask, 0x63f);
        assert_eq!(mask.count_ones(), 8);
        assert_eq!(&order[..8], &[0, 1, 2, 3, 6, 7, 4, 5]);
    }
}
