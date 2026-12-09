//! Opus decoder C ABI (`bale_opus_*`, ABI 1), backed by the `opus-pure` crate.

use core::ffi::c_void;
use opus_pure::{OpusDecoder, OpusMSDecoder};
use std::panic::{AssertUnwindSafe, catch_unwind};

/// Returned by [`bale_opus_abi_version`]; bumped whenever a `bale_opus_*` export changes.
pub const ABI_VERSION: u32 = 1;

/// `bale_opus_decode` result: `*block` was filled.
pub const BLOCK: i32 = 1;
/// `bale_opus_decode` result: null handle/pointer.
pub const E_ARG: i32 = -1;
/// `bale_opus_decode` result: the packet failed to decode (corrupt or empty); drop it and continue.
pub const E_DATA: i32 = -2;

/// Maximum samples per channel in one Opus packet at 48 kHz (120 ms).
const MAX_FRAME_SAMPLES: usize = 5760;
const SAMPLE_RATE: i32 = 48_000;

/// OpusHead fields passed to [`bale_opus_create`]. Layout matches `include/bale_opus.h`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct BaleOpusHead {
    pub channels: u32,
    pub mapping_family: u32,
    pub stream_count: u32,
    pub coupled_count: u32,
    pub mapping: [u8; 8],
    pub output_gain: i32,
    pub reserved: [u32; 3],
}

/// Decoded PCM block returned by [`bale_opus_decode`]. Layout matches `include/bale_opus.h`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct BaleOpusBlock {
    pub pcm: *const f32,
    pub channel_mask: u64,
    pub channels: u32,
    pub samples: u32,
    pub reserved: [u32; 2],
}

#[cfg(target_pointer_width = "64")]
const _: () = assert!(core::mem::size_of::<BaleOpusHead>() == 40);
#[cfg(target_pointer_width = "64")]
const _: () = assert!(core::mem::size_of::<BaleOpusBlock>() == 32);

/// FFmpeg's `ff_vorbis_ch_layouts` (`libavcodec/vorbis_data.c`) as `AV_CH_*` / WAVEFORMATEXTENSIBLE
/// channel mask bits:
/// - 1 ch: `AV_CH_LAYOUT_MONO`         = `FC` = `0x0004`
/// - 2 ch: `AV_CH_LAYOUT_STEREO`       = `FL | FR` = `0x0003`
/// - 3 ch: `AV_CH_LAYOUT_SURROUND`     = `FL | FR | FC` = `0x0007`
/// - 4 ch: `AV_CH_LAYOUT_QUAD`         = `FL | FR | BL | BR` = `0x0033`
/// - 5 ch: `AV_CH_LAYOUT_5POINT0_BACK` = `FL | FR | FC | BL | BR` = `0x0037`
/// - 6 ch: `AV_CH_LAYOUT_5POINT1_BACK` = `FL | FR | FC | LFE | BL | BR` = `0x003F`
/// - 7 ch: `AV_CH_LAYOUT_6POINT1`      = `FL | FR | FC | LFE | BC | SL | SR` = `0x070F`
/// - 8 ch: `AV_CH_LAYOUT_7POINT1`      = `FL | FR | FC | LFE | BL | BR | SL | SR` = `0x063F`
fn vorbis_channel_mask(channels: u32) -> u64 {
    match channels {
        1 => 0x0004,
        2 => 0x0003,
        3 => 0x0007,
        4 => 0x0033,
        5 => 0x0037,
        6 => 0x003F,
        7 => 0x070F,
        8 => 0x063F,
        _ => 0,
    }
}

/// Vorbis I (§4.3.9) to WAVEFORMATEXTENSIBLE / FFmpeg native channel order permutation:
/// `wave[k] = vorbis[perm[k]]`. Returns `None` for channel counts whose Vorbis order is already
/// WAVE order (1, 2, 4).
fn vorbis_to_wave_perm(channels: u32) -> Option<&'static [usize]> {
    match channels {
        // FL FC FR -> FL FR FC
        3 => Some(&[0, 2, 1]),
        // FL FC FR BL BR -> FL FR FC BL BR
        5 => Some(&[0, 2, 1, 3, 4]),
        // FL FC FR BL BR LFE -> FL FR FC LFE BL BR
        6 => Some(&[0, 2, 1, 5, 3, 4]),
        // FL FC FR SL SR BC LFE -> FL FR FC LFE BC SL SR
        7 => Some(&[0, 2, 1, 6, 5, 3, 4]),
        // FL FC FR SL SR BL BR LFE -> FL FR FC LFE BL BR SL SR
        8 => Some(&[0, 2, 1, 7, 5, 6, 3, 4]),
        _ => None,
    }
}

/// Converts OpusHead Q7.8 dB `output_gain` to a linear float multiplier, matching FFmpeg:
/// `10^(gain / (20 * 256))`.
fn linear_output_gain(gain_q7_8: i32) -> f32 {
    if gain_q7_8 == 0 {
        1.0
    } else {
        10.0_f64.powf(f64::from(gain_q7_8) / (20.0 * 256.0)) as f32
    }
}

enum InnerDecoder {
    Single(Box<OpusDecoder>),
    Multi(Box<OpusMSDecoder>),
}

struct OpusHandle {
    decoder: InnerDecoder,
    channels: u32,
    channel_mask: u64,
    reorder: Option<&'static [usize]>,
    output_gain: i32,
    gain_linear: f32,
    pcm: Vec<f32>,
}

impl OpusHandle {
    fn try_create(head: &BaleOpusHead) -> Option<Self> {
        if head.reserved != [0; 3] {
            return None;
        }
        if !(1..=8).contains(&head.channels) {
            return None;
        }
        let channels = head.channels as usize;
        let decoder = match head.mapping_family {
            0 => {
                if !(1..=2).contains(&head.channels)
                    || head.stream_count != 1
                    || head.coupled_count != head.channels - 1
                {
                    return None;
                }
                let dec = OpusDecoder::new(SAMPLE_RATE, channels).ok()?;
                InnerDecoder::Single(Box::new(dec))
            }
            1 => {
                let dec = OpusMSDecoder::new(SAMPLE_RATE, channels, 1).ok()?;
                let layout = dec.layout();
                if layout.nb_streams != head.stream_count as usize
                    || layout.nb_coupled_streams != head.coupled_count as usize
                    || layout.mapping.as_slice() != &head.mapping[..channels]
                {
                    return None;
                }
                InnerDecoder::Multi(Box::new(dec))
            }
            _ => return None,
        };

        let reorder = if head.mapping_family == 1 {
            vorbis_to_wave_perm(head.channels)
        } else {
            None
        };

        Some(Self {
            decoder,
            channels: head.channels,
            channel_mask: vorbis_channel_mask(head.channels),
            reorder,
            output_gain: head.output_gain,
            gain_linear: linear_output_gain(head.output_gain),
            pcm: vec![0.0; MAX_FRAME_SAMPLES * channels],
        })
    }

    fn decode(&mut self, data: &[u8], block_out: &mut BaleOpusBlock) -> i32 {
        if data.is_empty() {
            return E_DATA;
        }
        let decoded = match &mut self.decoder {
            InnerDecoder::Single(dec) => dec.decode(data, MAX_FRAME_SAMPLES, &mut self.pcm),
            InnerDecoder::Multi(dec) => dec.decode(data, MAX_FRAME_SAMPLES, &mut self.pcm),
        };
        let Ok(samples) = decoded else {
            return E_DATA;
        };
        if samples == 0 || samples > MAX_FRAME_SAMPLES {
            return E_DATA;
        }

        let channels = self.channels as usize;
        let total = samples * channels;
        let out = &mut self.pcm[..total];

        if let Some(perm) = self.reorder {
            let mut tmp = [0.0f32; 8];
            for frame in out.chunks_exact_mut(channels) {
                tmp[..channels].copy_from_slice(frame);
                for (dst, &src_idx) in frame.iter_mut().zip(perm.iter()) {
                    *dst = tmp[src_idx];
                }
            }
        }

        if self.output_gain != 0 {
            let gain = self.gain_linear;
            for sample in out.iter_mut() {
                *sample *= gain;
            }
        }

        *block_out = BaleOpusBlock {
            pcm: self.pcm.as_ptr(),
            channel_mask: self.channel_mask,
            channels: self.channels,
            samples: samples as u32,
            reserved: [0; 2],
        };
        BLOCK
    }

    fn reset(&mut self) {
        let _ = match &mut self.decoder {
            InnerDecoder::Single(dec) => dec.reset_state(),
            InnerDecoder::Multi(dec) => dec.reset_state(),
        };
    }
}

/// Returns the Opus decoder ABI version (1).
#[unsafe(no_mangle)]
pub extern "C" fn bale_opus_abi_version() -> u32 {
    ABI_VERSION
}

/// Creates an Opus decoder from `head` (48 kHz output). Returns null for an unsupported head or on
/// failure.
///
/// # Safety
/// `head` must be null or point to a readable [`BaleOpusHead`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_opus_create(head: *const BaleOpusHead) -> *mut c_void {
    if head.is_null() {
        return core::ptr::null_mut();
    }
    // SAFETY: caller guarantees `head` points to a readable `BaleOpusHead`.
    let head_ref = unsafe { &*head };
    match catch_unwind(AssertUnwindSafe(|| OpusHandle::try_create(head_ref))) {
        Ok(Some(handle)) => Box::into_raw(Box::new(handle)).cast(),
        Ok(None) | Err(_) => core::ptr::null_mut(),
    }
}

/// Decodes one Opus packet (1 to 48 frames) into `*block`.
///
/// # Safety
/// `handle` must be null or a live handle from [`bale_opus_create`]. When `size > 0`, `data` must
/// point to `size` readable bytes. `block` must be null or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_opus_decode(
    handle: *mut c_void,
    data: *const u8,
    size: usize,
    block: *mut BaleOpusBlock,
) -> i32 {
    if handle.is_null() || block.is_null() || (data.is_null() && size > 0) {
        return E_ARG;
    }
    if size == 0 {
        return E_DATA;
    }
    // SAFETY: caller guarantees `handle` is a live `OpusHandle` used from one thread at a time.
    let decoder = unsafe { &mut *handle.cast::<OpusHandle>() };
    // SAFETY: caller guarantees `data` points to `size` readable bytes (`size > 0` checked above).
    let bytes = unsafe { core::slice::from_raw_parts(data, size) };
    // SAFETY: caller guarantees `block` is writable.
    let block_out = unsafe { &mut *block };
    catch_unwind(AssertUnwindSafe(|| decoder.decode(bytes, block_out))).unwrap_or(E_DATA)
}

/// Drops decoder state (a seek or flush). Null is a no-op.
///
/// # Safety
/// `handle` must be null or a live handle from [`bale_opus_create`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_opus_reset(handle: *mut c_void) {
    if !handle.is_null() {
        // SAFETY: caller guarantees `handle` is a live `OpusHandle` used from one thread at a time.
        let decoder = unsafe { &mut *handle.cast::<OpusHandle>() };
        let _ = catch_unwind(AssertUnwindSafe(|| decoder.reset()));
    }
}

/// Destroys a handle created by [`bale_opus_create`]. Null is a no-op.
///
/// # Safety
/// `handle` must be null or a live handle from [`bale_opus_create`], never used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_opus_destroy(handle: *mut c_void) {
    if !handle.is_null() {
        // SAFETY: caller hands back the handle from `bale_opus_create`.
        drop(unsafe { Box::from_raw(handle.cast::<OpusHandle>()) });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn family0_head(channels: u32) -> BaleOpusHead {
        BaleOpusHead {
            channels,
            mapping_family: 0,
            stream_count: 1,
            coupled_count: channels.saturating_sub(1),
            mapping: [0, 1, 0, 0, 0, 0, 0, 0],
            output_gain: 0,
            reserved: [0; 3],
        }
    }

    fn empty_block() -> BaleOpusBlock {
        BaleOpusBlock {
            pcm: core::ptr::null(),
            channel_mask: 0,
            channels: 0,
            samples: 0,
            reserved: [0; 2],
        }
    }

    #[test]
    fn abi_version_is_one() {
        assert_eq!(bale_opus_abi_version(), 1);
    }

    #[test]
    fn create_validates_head_and_layout() {
        // SAFETY: testing null and stack-allocated heads.
        unsafe {
            assert!(bale_opus_create(core::ptr::null()).is_null());

            // Invalid channel counts.
            for bad_ch in [0, 9, 255] {
                let mut h = family0_head(2);
                h.channels = bad_ch;
                assert!(bale_opus_create(&h).is_null());
            }

            // Family 0 with >2 channels, wrong stream_count, or wrong coupled_count.
            let mut f0_3ch = family0_head(2);
            f0_3ch.channels = 3;
            f0_3ch.coupled_count = 2;
            assert!(bale_opus_create(&f0_3ch).is_null());

            let mut f0_bad_streams = family0_head(2);
            f0_bad_streams.stream_count = 2;
            assert!(bale_opus_create(&f0_bad_streams).is_null());

            let mut f0_bad_coupled = family0_head(2);
            f0_bad_coupled.coupled_count = 0;
            assert!(bale_opus_create(&f0_bad_coupled).is_null());

            // Non-zero reserved fields.
            let mut bad_res = family0_head(2);
            bad_res.reserved[2] = 1;
            assert!(bale_opus_create(&bad_res).is_null());

            // Unsupported mapping families.
            for bad_fam in [2, 3, 255] {
                let mut h = family0_head(2);
                h.mapping_family = bad_fam;
                assert!(bale_opus_create(&h).is_null());
            }

            // Valid family 0 mono and stereo.
            for ch in 1..=2 {
                let head = family0_head(ch);
                let dec = bale_opus_create(&head);
                assert!(!dec.is_null());
                bale_opus_reset(dec);
                bale_opus_destroy(dec);
            }

            // Valid family 1 5.1 (standard libopus surround layout: 4 streams, 2 coupled,
            // mapping [0, 4, 1, 2, 3, 5]).
            let head_51 = BaleOpusHead {
                channels: 6,
                mapping_family: 1,
                stream_count: 4,
                coupled_count: 2,
                mapping: [0, 4, 1, 2, 3, 5, 0, 0],
                output_gain: 0,
                reserved: [0; 3],
            };
            let dec = bale_opus_create(&head_51);
            assert!(!dec.is_null());
            bale_opus_reset(dec);
            bale_opus_destroy(dec);

            // Family 1 layout mismatch -> NULL.
            let mut bad_map = head_51;
            bad_map.mapping[0] = 1;
            bad_map.mapping[1] = 0;
            assert!(bale_opus_create(&bad_map).is_null());

            let mut bad_streams = head_51;
            bad_streams.stream_count = 6;
            bad_streams.coupled_count = 0;
            assert!(bale_opus_create(&bad_streams).is_null());

            // Null reset/destroy are no-ops.
            bale_opus_reset(core::ptr::null_mut());
            bale_opus_destroy(core::ptr::null_mut());
        }
    }

    #[test]
    fn decode_e_arg_and_e_data() {
        let head = family0_head(2);
        // SAFETY: valid head and argument validation tests.
        unsafe {
            let h = bale_opus_create(&head);
            assert!(!h.is_null());
            let mut blk = empty_block();
            let dummy = [0u8; 4];

            assert_eq!(
                bale_opus_decode(core::ptr::null_mut(), dummy.as_ptr(), dummy.len(), &mut blk),
                E_ARG
            );
            assert_eq!(
                bale_opus_decode(h, core::ptr::null(), dummy.len(), &mut blk),
                E_ARG
            );
            assert_eq!(
                bale_opus_decode(h, dummy.as_ptr(), dummy.len(), core::ptr::null_mut()),
                E_ARG
            );

            // Empty packet (both non-null and null data with size 0) -> E_DATA.
            assert_eq!(bale_opus_decode(h, dummy.as_ptr(), 0, &mut blk), E_DATA);
            assert_eq!(bale_opus_decode(h, core::ptr::null(), 0, &mut blk), E_DATA);

            bale_opus_destroy(h);
        }
    }

    #[test]
    fn channel_masks_and_reorder_tables() {
        let expected_masks: [(u32, u64); 8] = [
            (1, 0x0004),
            (2, 0x0003),
            (3, 0x0007),
            (4, 0x0033),
            (5, 0x0037),
            (6, 0x003F),
            (7, 0x070F),
            (8, 0x063F),
        ];
        for (ch, mask) in expected_masks {
            assert_eq!(vorbis_channel_mask(ch), mask);
            assert_eq!(mask.count_ones(), ch, "popcount mismatch for {ch}ch");
        }

        // Verify each reorder table is a valid permutation of 0..ch and maps Vorbis -> WAVE.
        let cases: &[(u32, &[&str], &[&str])] = &[
            (3, &["FL", "FC", "FR"], &["FL", "FR", "FC"]),
            (
                5,
                &["FL", "FC", "FR", "BL", "BR"],
                &["FL", "FR", "FC", "BL", "BR"],
            ),
            (
                6,
                &["FL", "FC", "FR", "BL", "BR", "LFE"],
                &["FL", "FR", "FC", "LFE", "BL", "BR"],
            ),
            (
                7,
                &["FL", "FC", "FR", "SL", "SR", "BC", "LFE"],
                &["FL", "FR", "FC", "LFE", "BC", "SL", "SR"],
            ),
            (
                8,
                &["FL", "FC", "FR", "SL", "SR", "BL", "BR", "LFE"],
                &["FL", "FR", "FC", "LFE", "BL", "BR", "SL", "SR"],
            ),
        ];
        for &(ch, vorbis, wave) in cases {
            let perm = vorbis_to_wave_perm(ch).expect("expected reorder perm");
            assert_eq!(perm.len(), ch as usize);
            let mapped: Vec<&str> = perm.iter().map(|&idx| vorbis[idx]).collect();
            assert_eq!(mapped.as_slice(), wave, "wrong reorder for {ch}ch");
        }
        assert!(vorbis_to_wave_perm(1).is_none());
        assert!(vorbis_to_wave_perm(2).is_none());
        assert!(vorbis_to_wave_perm(4).is_none());
    }

    #[test]
    fn output_gain_math() {
        assert_eq!(linear_output_gain(0), 1.0);
        // +20 dB in Q7.8 = 20 * 256 = 5120 -> linear 10.0
        assert!((linear_output_gain(20 * 256) - 10.0).abs() < 1e-5);
        // -20 dB in Q7.8 = -5120 -> linear 0.1
        assert!((linear_output_gain(-20 * 256) - 0.1).abs() < 1e-6);
        // +6.0206 dB (~1541 in Q7.8) -> ~2.0
        assert!((linear_output_gain(1541) - 2.0).abs() < 1e-3);
    }

    #[test]
    fn real_rfc8251_vector_decodes_all_packets() {
        let data = include_bytes!("../tests/data/testvector12.bit");
        let mut packets: Vec<&[u8]> = Vec::new();
        let mut i = 0usize;
        while i + 8 <= data.len() {
            let len = u32::from_be_bytes([data[i], data[i + 1], data[i + 2], data[i + 3]]) as usize;
            // Bytes i+4..i+8 are the expected final range coder state.
            packets.push(&data[i + 8..i + 8 + len]);
            i += 8 + len;
        }
        assert_eq!(i, data.len());
        assert!(!packets.is_empty());

        let head = family0_head(2);
        // SAFETY: valid head and packet slices.
        unsafe {
            let h = bale_opus_create(&head);
            assert!(!h.is_null());
            let mut total_samples = 0u64;
            let mut decoded_packets = 0usize;
            for pkt in &packets {
                let mut blk = empty_block();
                let rc = bale_opus_decode(h, pkt.as_ptr(), pkt.len(), &mut blk);
                assert_eq!(rc, BLOCK);
                assert_eq!(blk.channels, 2);
                assert_eq!(blk.channel_mask, 0x0003);
                assert!((120..=5760).contains(&blk.samples));
                assert_eq!(blk.reserved, [0; 2]);
                assert!(!blk.pcm.is_null());
                total_samples += u64::from(blk.samples);
                decoded_packets += 1;
            }
            assert_eq!(decoded_packets, packets.len());
            assert!(total_samples > 0);

            // Handle stays usable after reset.
            bale_opus_reset(h);
            let mut blk = empty_block();
            let rc = bale_opus_decode(h, packets[0].as_ptr(), packets[0].len(), &mut blk);
            assert_eq!(rc, BLOCK);
            assert!((120..=5760).contains(&blk.samples));

            bale_opus_destroy(h);
        }
    }
}
