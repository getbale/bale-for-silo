//! Vorbis decoder C ABI (`bale_vorbis_*`, ABI 1), backed by the vendored `lewton` crate.

use core::ffi::c_void;
use lewton::audio::{PreviousWindowRight, get_decoded_sample_count, read_audio_packet_generic};
use lewton::header::{IdentHeader, SetupHeader, read_header_ident, read_header_setup};
use lewton::samples::Samples;
use std::panic::{AssertUnwindSafe, catch_unwind};

/// Returned by [`bale_vorbis_abi_version`]; bumped whenever a `bale_vorbis_*` export changes.
pub const ABI_VERSION: u32 = 1;

/// `bale_vorbis_decode` result: `*block` was filled (samples may be 0).
pub const BLOCK: i32 = 1;
/// `bale_vorbis_decode` result: null handle/pointer.
pub const E_ARG: i32 = -1;
/// `bale_vorbis_decode` result: the packet failed to decode (corrupt, or a header packet); drop it
/// and continue, the handle stays usable.
pub const E_DATA: i32 = -2;

/// Maximum accepted identification or setup header size (1 MiB).
pub const MAX_HEADER_SIZE: usize = 1 << 20;

/// Decoded PCM block returned by [`bale_vorbis_decode`]. Layout matches `include/bale_vorbis.h`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct BaleVorbisBlock {
    pub pcm: *const f32,
    pub channel_mask: u64,
    pub channels: u32,
    pub sample_rate: u32,
    pub samples: u32,
    /// First packet after create/reset: the samples FFmpeg's decoder outputs for it and discards
    /// (lewton `get_decoded_sample_count`), so the caller's start skip counts them; 0 otherwise.
    pub primed_samples: u32,
    pub reserved: [u32; 2],
}

#[cfg(target_pointer_width = "64")]
const _: () = assert!(core::mem::size_of::<BaleVorbisBlock>() == 40);

/// FFmpeg's `ff_vorbis_ch_layouts` (`libavcodec/vorbis_data.c`) as `AV_CH_*` / WAVEFORMATEXTENSIBLE
/// channel mask bits.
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

/// Zero-copy [`Samples`] wrapper that takes lewton's planar `Vec<Vec<f32>>` directly without an
/// intermediate allocation before interleaving into the handle's buffer.
struct RawPlanar(Vec<Vec<f32>>);

impl Samples for RawPlanar {
    fn num_samples(&self) -> usize {
        self.0.first().map_or(0, Vec::len)
    }

    fn truncate(&mut self, limit: usize) {
        for ch in &mut self.0 {
            if limit < ch.len() {
                ch.truncate(limit);
            }
        }
    }

    fn from_floats(floats: Vec<Vec<f32>>) -> Self {
        Self(floats)
    }
}

struct VorbisHandle {
    ident: IdentHeader,
    setup: SetupHeader,
    pwr: PreviousWindowRight,
    channels: u32,
    sample_rate: u32,
    channel_mask: u64,
    reorder: Option<&'static [usize]>,
    pcm: Vec<f32>,
    /// The next packet is the first after create or reset (it yields 0 samples).
    priming: bool,
}

impl VorbisHandle {
    fn try_create(ident_bytes: &[u8], setup_bytes: &[u8]) -> Option<Self> {
        if ident_bytes.is_empty()
            || setup_bytes.is_empty()
            || ident_bytes.len() > MAX_HEADER_SIZE
            || setup_bytes.len() > MAX_HEADER_SIZE
        {
            return None;
        }
        let ident = read_header_ident(ident_bytes).ok()?;
        let channels = u32::from(ident.audio_channels);
        if !(1..=8).contains(&channels) || ident.audio_sample_rate == 0 {
            return None;
        }
        let setup = read_header_setup(
            setup_bytes,
            ident.audio_channels,
            (ident.blocksize_0, ident.blocksize_1),
        )
        .ok()?;

        Some(Self {
            channels,
            sample_rate: ident.audio_sample_rate,
            channel_mask: vorbis_channel_mask(channels),
            reorder: vorbis_to_wave_perm(channels),
            ident,
            setup,
            pwr: PreviousWindowRight::new(),
            pcm: Vec::new(),
            priming: true,
        })
    }

    fn decode(&mut self, data: &[u8], block_out: &mut BaleVorbisBlock) -> i32 {
        if data.is_empty() {
            return E_DATA;
        }
        // Counted before decoding: a packet that fails keeps the handle priming.
        let primed = if self.priming {
            get_decoded_sample_count(&self.ident, &self.setup, data)
                .ok()
                .and_then(|count| u32::try_from(count).ok())
                .unwrap_or(0)
        } else {
            0
        };
        let Ok(RawPlanar(planes)) =
            read_audio_packet_generic::<RawPlanar>(&self.ident, &self.setup, data, &mut self.pwr)
        else {
            return E_DATA;
        };

        let channels = self.channels as usize;
        if planes.len() != channels {
            return E_DATA;
        }
        let samples = planes.first().map_or(0, Vec::len);
        if planes.iter().any(|p| p.len() != samples) {
            return E_DATA;
        }

        let Some(total) = samples.checked_mul(channels) else {
            return E_DATA;
        };
        let Ok(samples_u32) = u32::try_from(samples) else {
            return E_DATA;
        };

        self.pcm.clear();
        if self.pcm.capacity() < total {
            self.pcm.reserve(total - self.pcm.len());
        }
        if samples > 0 {
            if let Some(perm) = self.reorder {
                #[allow(clippy::needless_range_loop)]
                for i in 0..samples {
                    for &src_ch in perm {
                        self.pcm.push(planes[src_ch][i]);
                    }
                }
            } else {
                #[allow(clippy::needless_range_loop)]
                for i in 0..samples {
                    for plane in &planes {
                        self.pcm.push(plane[i]);
                    }
                }
            }
        }

        self.priming = false;
        *block_out = BaleVorbisBlock {
            pcm: self.pcm.as_ptr(),
            channel_mask: self.channel_mask,
            channels: self.channels,
            sample_rate: self.sample_rate,
            samples: samples_u32,
            primed_samples: primed,
            reserved: [0; 2],
        };
        BLOCK
    }

    fn reset(&mut self) {
        self.pwr = PreviousWindowRight::new();
        self.priming = true;
    }
}

/// Returns the Vorbis decoder ABI version (1).
#[unsafe(no_mangle)]
pub extern "C" fn bale_vorbis_abi_version() -> u32 {
    ABI_VERSION
}

/// Creates a Vorbis decoder from the identification and setup header packets. Returns null on
/// invalid or oversized headers, more than 8 channels, sample rate 0, or on failure.
///
/// # Safety
/// When `ident_size > 0`, `ident` must point to `ident_size` readable bytes. When `setup_size > 0`,
/// `setup` must point to `setup_size` readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_vorbis_create(
    ident: *const u8,
    ident_size: usize,
    setup: *const u8,
    setup_size: usize,
) -> *mut c_void {
    if ident.is_null()
        || setup.is_null()
        || ident_size == 0
        || setup_size == 0
        || ident_size > MAX_HEADER_SIZE
        || setup_size > MAX_HEADER_SIZE
    {
        return core::ptr::null_mut();
    }
    // SAFETY: caller guarantees `ident` points to `ident_size` readable bytes (non-null, > 0).
    let ident_bytes = unsafe { core::slice::from_raw_parts(ident, ident_size) };
    // SAFETY: caller guarantees `setup` points to `setup_size` readable bytes (non-null, > 0).
    let setup_bytes = unsafe { core::slice::from_raw_parts(setup, setup_size) };
    match catch_unwind(AssertUnwindSafe(|| {
        VorbisHandle::try_create(ident_bytes, setup_bytes)
    })) {
        Ok(Some(handle)) => Box::into_raw(Box::new(handle)).cast(),
        Ok(None) | Err(_) => core::ptr::null_mut(),
    }
}

/// Decodes one raw Vorbis audio packet into `*block`.
///
/// # Safety
/// `handle` must be null or a live handle from [`bale_vorbis_create`]. When `size > 0`, `data` must
/// point to `size` readable bytes. `block` must be null or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_vorbis_decode(
    handle: *mut c_void,
    data: *const u8,
    size: usize,
    block: *mut BaleVorbisBlock,
) -> i32 {
    if handle.is_null() || block.is_null() || (data.is_null() && size > 0) {
        return E_ARG;
    }
    if size == 0 {
        return E_DATA;
    }
    // SAFETY: caller guarantees `handle` is a live `VorbisHandle` used from one thread at a time.
    let decoder = unsafe { &mut *handle.cast::<VorbisHandle>() };
    // SAFETY: caller guarantees `data` points to `size` readable bytes (`size > 0` checked above).
    let bytes = unsafe { core::slice::from_raw_parts(data, size) };
    // SAFETY: caller guarantees `block` is writable.
    let block_out = unsafe { &mut *block };
    catch_unwind(AssertUnwindSafe(|| decoder.decode(bytes, block_out))).unwrap_or(E_DATA)
}

/// Drops the overlap window (a seek or flush); the next packet yields 0 samples. Null is a no-op.
///
/// # Safety
/// `handle` must be null or a live handle from [`bale_vorbis_create`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_vorbis_reset(handle: *mut c_void) {
    if !handle.is_null() {
        // SAFETY: caller guarantees `handle` is a live `VorbisHandle` used from one thread at a time.
        let decoder = unsafe { &mut *handle.cast::<VorbisHandle>() };
        let _ = catch_unwind(AssertUnwindSafe(|| decoder.reset()));
    }
}

/// Destroys a handle created by [`bale_vorbis_create`]. Null is a no-op.
///
/// # Safety
/// `handle` must be null or a live handle from [`bale_vorbis_create`], never used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_vorbis_destroy(handle: *mut c_void) {
    if !handle.is_null() {
        // SAFETY: caller hands back the handle from `bale_vorbis_create`.
        drop(unsafe { Box::from_raw(handle.cast::<VorbisHandle>()) });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn empty_block() -> BaleVorbisBlock {
        BaleVorbisBlock {
            pcm: core::ptr::null(),
            channel_mask: 0,
            channels: 0,
            sample_rate: 0,
            samples: 0,
            primed_samples: 0,
            reserved: [0; 2],
        }
    }

    /// Minimal Ogg page demuxer for single-stream test fixtures: reassembles laced packets.
    fn demux_ogg_packets(data: &[u8]) -> Vec<Vec<u8>> {
        let mut packets = Vec::new();
        let mut current = Vec::new();
        let mut pos = 0usize;
        while pos + 27 <= data.len() {
            assert_eq!(&data[pos..pos + 4], b"OggS", "bad Ogg page capture");
            let page_segments = data[pos + 26] as usize;
            let seg_table = &data[pos + 27..pos + 27 + page_segments];
            let mut body_pos = pos + 27 + page_segments;
            for &seg_len in seg_table {
                let len = seg_len as usize;
                current.extend_from_slice(&data[body_pos..body_pos + len]);
                body_pos += len;
                if seg_len < 255 {
                    packets.push(core::mem::take(&mut current));
                }
            }
            pos = body_pos;
        }
        assert_eq!(pos, data.len(), "trailing bytes in Ogg fixture");
        packets
    }

    #[test]
    fn abi_version_is_one() {
        assert_eq!(bale_vorbis_abi_version(), 1);
    }

    #[test]
    fn create_rejects_invalid_headers() {
        let ogg = include_bytes!("../tests/data/vorbis_51_48k.ogg");
        let packets = demux_ogg_packets(ogg);
        let ident = &packets[0];
        let setup = &packets[2];

        // SAFETY: testing null, empty, oversized, and mutated header buffers.
        unsafe {
            // Null pointers and zero sizes.
            assert!(
                bale_vorbis_create(core::ptr::null(), ident.len(), setup.as_ptr(), setup.len())
                    .is_null()
            );
            assert!(
                bale_vorbis_create(ident.as_ptr(), ident.len(), core::ptr::null(), setup.len())
                    .is_null()
            );
            assert!(bale_vorbis_create(ident.as_ptr(), 0, setup.as_ptr(), setup.len()).is_null());
            assert!(bale_vorbis_create(ident.as_ptr(), ident.len(), setup.as_ptr(), 0).is_null());

            // Oversized (> 1 MiB) ident or setup header.
            assert!(
                bale_vorbis_create(
                    ident.as_ptr(),
                    MAX_HEADER_SIZE + 1,
                    setup.as_ptr(),
                    setup.len()
                )
                .is_null()
            );
            assert!(
                bale_vorbis_create(
                    ident.as_ptr(),
                    ident.len(),
                    setup.as_ptr(),
                    MAX_HEADER_SIZE + 1
                )
                .is_null()
            );

            // Garbage headers.
            let garbage = [0xAAu8; 64];
            assert!(
                bale_vorbis_create(garbage.as_ptr(), garbage.len(), setup.as_ptr(), setup.len())
                    .is_null()
            );
            assert!(
                bale_vorbis_create(ident.as_ptr(), ident.len(), garbage.as_ptr(), garbage.len())
                    .is_null()
            );

            // >8 channels (ident[11] is audio_channels).
            let mut bad_ch = ident.clone();
            bad_ch[11] = 9;
            assert!(
                bale_vorbis_create(bad_ch.as_ptr(), bad_ch.len(), setup.as_ptr(), setup.len())
                    .is_null()
            );

            // Sample rate 0 (ident[12..16] is little-endian audio_sample_rate).
            let mut bad_sr = ident.clone();
            bad_sr[12..16].copy_from_slice(&0u32.to_le_bytes());
            assert!(
                bale_vorbis_create(bad_sr.as_ptr(), bad_sr.len(), setup.as_ptr(), setup.len())
                    .is_null()
            );

            // Null reset/destroy are no-ops.
            bale_vorbis_reset(core::ptr::null_mut());
            bale_vorbis_destroy(core::ptr::null_mut());
        }
    }

    #[test]
    fn decode_e_arg_and_e_data_keep_handle_usable() {
        let ogg = include_bytes!("../tests/data/vorbis_51_48k.ogg");
        let packets = demux_ogg_packets(ogg);
        let ident = &packets[0];
        let setup = &packets[2];
        let audio = &packets[3..];

        // SAFETY: valid handle and argument validation tests.
        unsafe {
            let h = bale_vorbis_create(ident.as_ptr(), ident.len(), setup.as_ptr(), setup.len());
            assert!(!h.is_null());
            let mut blk = empty_block();
            let dummy = [0u8; 4];

            assert_eq!(
                bale_vorbis_decode(core::ptr::null_mut(), dummy.as_ptr(), dummy.len(), &mut blk),
                E_ARG
            );
            assert_eq!(
                bale_vorbis_decode(h, core::ptr::null(), dummy.len(), &mut blk),
                E_ARG
            );
            assert_eq!(
                bale_vorbis_decode(h, dummy.as_ptr(), dummy.len(), core::ptr::null_mut()),
                E_ARG
            );

            // Empty packet -> E_DATA.
            assert_eq!(bale_vorbis_decode(h, dummy.as_ptr(), 0, &mut blk), E_DATA);
            assert_eq!(
                bale_vorbis_decode(h, core::ptr::null(), 0, &mut blk),
                E_DATA
            );

            // Header packet passed as audio -> E_DATA, handle stays usable.
            assert_eq!(
                bale_vorbis_decode(h, ident.as_ptr(), ident.len(), &mut blk),
                E_DATA
            );

            // Real packets still decode cleanly after E_DATA.
            assert_eq!(
                bale_vorbis_decode(h, audio[0].as_ptr(), audio[0].len(), &mut blk),
                BLOCK
            );
            assert_eq!(blk.samples, 0);
            assert_eq!(
                bale_vorbis_decode(h, audio[1].as_ptr(), audio[1].len(), &mut blk),
                BLOCK
            );
            assert!(blk.samples > 0);

            bale_vorbis_destroy(h);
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
    fn real_51_stream_decodes_with_wave_channel_order_and_reset() {
        let ogg = include_bytes!("../tests/data/vorbis_51_48k.ogg");
        let packets = demux_ogg_packets(ogg);
        assert!(packets.len() > 5);
        let ident = &packets[0];
        let setup = &packets[2];
        let audio = &packets[3..];

        // SAFETY: valid headers and audio packet slices.
        unsafe {
            let h = bale_vorbis_create(ident.as_ptr(), ident.len(), setup.as_ptr(), setup.len());
            assert!(!h.is_null());

            let mut total_samples = 0u64;
            let mut ch_energy = [0.0f64; 6];
            for (idx, pkt) in audio.iter().enumerate() {
                let mut blk = empty_block();
                let rc = bale_vorbis_decode(h, pkt.as_ptr(), pkt.len(), &mut blk);
                assert_eq!(rc, BLOCK);
                assert_eq!(blk.channels, 6);
                assert_eq!(blk.channel_mask, 0x003F);
                assert_eq!(blk.sample_rate, 48_000);
                assert_eq!(blk.reserved, [0; 2]);
                if idx == 0 {
                    assert_eq!(blk.samples, 0);
                    // FFmpeg outputs and discards a first packet's samples: a quarter of its block size.
                    assert!(blk.primed_samples > 0, "first packet primed nothing");
                } else {
                    assert_eq!(blk.primed_samples, 0);
                    let count = blk.samples as usize * blk.channels as usize;
                    let pcm = core::slice::from_raw_parts(blk.pcm, count);
                    for frame in pcm.as_chunks::<6>().0 {
                        for (c, &s) in frame.iter().enumerate() {
                            ch_energy[c] += f64::from(s) * f64::from(s);
                        }
                    }
                    total_samples += u64::from(blk.samples);
                }
            }

            // Exact decoded sample count of the 0.25 s 48 kHz 5.1 fixture before end-trimming.
            assert_eq!(total_samples, 12_864);

            // Fixture has 440 Hz on WAVE ch 1 (FR) and 100 Hz on WAVE ch 3 (LFE), silence elsewhere.
            // Verifies the 5.1 Vorbis -> WAVE reorder ([0, 2, 1, 5, 3, 4]).
            assert!(ch_energy[1] > 50.0, "FR energy too low: {}", ch_energy[1]);
            assert!(ch_energy[3] > 50.0, "LFE energy too low: {}", ch_energy[3]);
            for silent_ch in [0, 2, 4, 5] {
                assert!(
                    ch_energy[silent_ch] < 1.0,
                    "silent ch {silent_ch} has unexpected energy: {}",
                    ch_energy[silent_ch]
                );
            }

            // Reset drops the overlap window: the next packet yields 0 samples, then normal output.
            bale_vorbis_reset(h);
            let mut blk = empty_block();
            assert_eq!(
                bale_vorbis_decode(h, audio[0].as_ptr(), audio[0].len(), &mut blk),
                BLOCK
            );
            assert_eq!(blk.samples, 0);
            assert!(blk.primed_samples > 0, "reset packet primed nothing");
            assert_eq!(
                bale_vorbis_decode(h, audio[1].as_ptr(), audio[1].len(), &mut blk),
                BLOCK
            );
            assert!(blk.samples > 0);

            bale_vorbis_destroy(h);
        }
    }
}
