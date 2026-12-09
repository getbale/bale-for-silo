//! FLAC decoder C ABI (`bale_flac_*`, ABI 1), backed by the `claxon` crate (vendored and patched in
//! `vendor/claxon`: depth from STREAMINFO for frames whose header omits it, 32-bit FLAC).

use claxon::frame::FrameReader;
use claxon::input::BufferedReader;
use core::ffi::c_void;
use std::io::Cursor;

/// Returned by [`bale_flac_abi_version`]; bumped whenever a `bale_flac_*` export changes.
pub const ABI_VERSION: u32 = 1;

/// `bale_flac_decode` result: `*block` was filled.
pub const BLOCK: i32 = 1;
/// `bale_flac_decode` result: null handle/pointer or empty packet.
pub const E_ARG: i32 = -1;
/// `bale_flac_decode` result: the frame failed to parse or decode.
pub const E_DATA: i32 = -2;
/// `bale_flac_decode` result: decoded frame's channel count or bit depth differs from `bale_flac_create`.
pub const E_FORMAT: i32 = -3;

/// Decoded PCM block returned by [`bale_flac_decode`]. Layout matches `include/bale_flac.h`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct BaleFlacBlock {
    pub pcm: *const i32,
    pub channels: u32,
    pub bits_per_sample: u32,
    pub samples: u32,
    pub reserved: [u32; 3],
}

#[cfg(target_pointer_width = "64")]
const _: () = assert!(core::mem::size_of::<BaleFlacBlock>() == 32);

fn valid_create_params(channels: u32, bits_per_sample: u32) -> bool {
    (1..=8).contains(&channels) && (4..=32).contains(&bits_per_sample)
}

/// Parses the bits-per-sample field from a FLAC frame header (RFC 9639 §9.1): code `0` ("get from
/// STREAMINFO") gives `stream_bits`, the create value claxon decoded the frame with. Returns `None` if the
/// header is too short or uses the reserved code `3`.
fn frame_header_bits_per_sample(data: &[u8], stream_bits: u32) -> Option<u32> {
    if data.len() < 4 {
        return None;
    }
    match (data[3] >> 1) & 0x07 {
        0 => Some(stream_bits),
        1 => Some(8),
        2 => Some(12),
        4 => Some(16),
        5 => Some(20),
        6 => Some(24),
        7 => Some(32),
        _ => None,
    }
}

struct FlacDecoder {
    channels: u32,
    bits_per_sample: u32,
    planar: Vec<i32>,
    pcm: Vec<i32>,
}

impl FlacDecoder {
    fn new(channels: u32, bits_per_sample: u32) -> Self {
        Self {
            channels,
            bits_per_sample,
            planar: Vec::new(),
            pcm: Vec::new(),
        }
    }

    fn decode(&mut self, data: &[u8], block_out: &mut BaleFlacBlock) -> i32 {
        let reader = BufferedReader::new(Cursor::new(data));
        let mut frame_reader =
            FrameReader::with_default_bits_per_sample(reader, self.bits_per_sample);
        let buffer = core::mem::take(&mut self.planar);
        let decoded = match frame_reader.read_next_or_eof(buffer) {
            Ok(Some(block)) => block,
            Ok(None) | Err(_) => return E_DATA,
        };

        let channels = decoded.channels();
        let samples = decoded.duration();
        let bps = frame_header_bits_per_sample(data, self.bits_per_sample);
        if channels != self.channels || bps != Some(self.bits_per_sample) {
            self.planar = decoded.into_buffer();
            return E_FORMAT;
        }
        if samples == 0 {
            self.planar = decoded.into_buffer();
            return E_DATA;
        }

        let channels_usize = channels as usize;
        let samples_usize = samples as usize;
        let Some(total) = samples_usize.checked_mul(channels_usize) else {
            self.planar = decoded.into_buffer();
            return E_DATA;
        };

        self.pcm.clear();
        self.pcm.resize(total, 0);
        for ch in 0..channels {
            let Some(source) = decoded.channel(ch).get(..samples_usize) else {
                self.planar = decoded.into_buffer();
                return E_DATA;
            };
            let offset = ch as usize;
            for (frame, &sample) in self.pcm.chunks_exact_mut(channels_usize).zip(source) {
                frame[offset] = sample;
            }
        }
        self.planar = decoded.into_buffer();

        *block_out = BaleFlacBlock {
            pcm: self.pcm.as_ptr(),
            channels: self.channels,
            bits_per_sample: self.bits_per_sample,
            samples,
            reserved: [0; 3],
        };
        BLOCK
    }
}

/// Returns the FLAC decoder ABI version (1).
#[unsafe(no_mangle)]
pub extern "C" fn bale_flac_abi_version() -> u32 {
    ABI_VERSION
}

/// Creates a FLAC decoder for `channels` (1..=8) and `bits_per_sample` (4..=32, STREAMINFO's depth).
/// Returns null for any other value.
#[unsafe(no_mangle)]
pub extern "C" fn bale_flac_create(channels: u32, bits_per_sample: u32) -> *mut c_void {
    if !valid_create_params(channels, bits_per_sample) {
        return core::ptr::null_mut();
    }
    Box::into_raw(Box::new(FlacDecoder::new(channels, bits_per_sample))).cast()
}

/// Decodes one packet holding one whole FLAC frame.
///
/// # Safety
/// `handle` must be null or a live handle from [`bale_flac_create`]. When `size > 0`, `data`
/// must point to `size` readable bytes. `block` must be null or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_flac_decode(
    handle: *mut c_void,
    data: *const u8,
    size: usize,
    block: *mut BaleFlacBlock,
) -> i32 {
    if handle.is_null() || data.is_null() || block.is_null() || size == 0 {
        return E_ARG;
    }
    // SAFETY: caller guarantees `handle` is a live `FlacDecoder` used from one thread at a time.
    let decoder = unsafe { &mut *handle.cast::<FlacDecoder>() };
    // SAFETY: caller guarantees `data` points to `size` readable bytes.
    let bytes = unsafe { core::slice::from_raw_parts(data, size) };
    // SAFETY: caller guarantees `block` is writable.
    let block_out = unsafe { &mut *block };
    decoder.decode(bytes, block_out)
}

/// Destroys a handle created by [`bale_flac_create`]. Null is a no-op.
///
/// # Safety
/// `handle` must be null or a live handle from [`bale_flac_create`], never used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_flac_destroy(handle: *mut c_void) {
    if !handle.is_null() {
        // SAFETY: caller hands back the handle from `bale_flac_create`.
        drop(unsafe { Box::from_raw(handle.cast::<FlacDecoder>()) });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn abi_version_is_one() {
        assert_eq!(bale_flac_abi_version(), 1);
    }

    #[test]
    fn create_rejects_invalid_params() {
        assert!(bale_flac_create(0, 16).is_null());
        assert!(bale_flac_create(9, 16).is_null());
        for bad_bps in [0, 1, 3, 33, 64] {
            assert!(
                bale_flac_create(2, bad_bps).is_null(),
                "expected null for bits_per_sample={bad_bps}"
            );
        }
        for ch in 1..=8 {
            for bps in [4, 8, 12, 16, 20, 24, 25, 32] {
                let h = bale_flac_create(ch, bps);
                assert!(!h.is_null());
                // SAFETY: `h` was just created by `bale_flac_create`.
                unsafe { bale_flac_destroy(h) };
            }
        }
    }

    #[test]
    fn decode_rejects_null_and_empty() {
        let h = bale_flac_create(2, 16);
        assert!(!h.is_null());
        let mut blk = BaleFlacBlock {
            pcm: core::ptr::null(),
            channels: 0,
            bits_per_sample: 0,
            samples: 0,
            reserved: [0; 3],
        };
        let dummy = [0u8; 4];
        // SAFETY: testing null/empty argument validation.
        unsafe {
            assert_eq!(
                bale_flac_decode(core::ptr::null_mut(), dummy.as_ptr(), dummy.len(), &mut blk),
                E_ARG
            );
            assert_eq!(
                bale_flac_decode(h, core::ptr::null(), dummy.len(), &mut blk),
                E_ARG
            );
            assert_eq!(
                bale_flac_decode(h, dummy.as_ptr(), dummy.len(), core::ptr::null_mut()),
                E_ARG
            );
            assert_eq!(bale_flac_decode(h, dummy.as_ptr(), 0, &mut blk), E_ARG);
            bale_flac_destroy(h);
            bale_flac_destroy(core::ptr::null_mut());
        }
    }

    #[test]
    fn decode_returns_e_data_on_garbage() {
        let h = bale_flac_create(2, 16);
        assert!(!h.is_null());
        let mut blk = BaleFlacBlock {
            pcm: core::ptr::null(),
            channels: 0,
            bits_per_sample: 0,
            samples: 0,
            reserved: [0; 3],
        };
        let garbage = [0xDE, 0xAD, 0xBE, 0xEF, 0x01, 0x02, 0x03, 0x04];
        // SAFETY: valid handle, readable slice, writable block.
        let rc = unsafe { bale_flac_decode(h, garbage.as_ptr(), garbage.len(), &mut blk) };
        assert_eq!(rc, E_DATA);
        // SAFETY: `h` is a live handle.
        unsafe { bale_flac_destroy(h) };
    }

    #[test]
    fn real_flac_round_trip_matches_claxon_reader() {
        let flac_bytes = include_bytes!("../tests/data/sine_440_16bit_stereo.flac");

        // Reference decode via claxon::FlacReader::samples() (interleaved i32).
        let mut ref_reader = claxon::FlacReader::new(Cursor::new(flac_bytes.as_slice())).unwrap();
        let info = ref_reader.streaminfo();
        assert_eq!(info.channels, 2);
        assert_eq!(info.bits_per_sample, 16);
        let expected: Vec<i32> = ref_reader.samples().map(|s| s.unwrap()).collect();
        assert!(!expected.is_empty());

        // Skip the 4-byte "fLaC" marker and all metadata blocks to reach the first FLAC frame.
        assert_eq!(&flac_bytes[..4], b"fLaC");
        let mut pos = 4usize;
        loop {
            let header = flac_bytes[pos];
            let is_last = (header & 0x80) != 0;
            let len = ((flac_bytes[pos + 1] as usize) << 16)
                | ((flac_bytes[pos + 2] as usize) << 8)
                | (flac_bytes[pos + 3] as usize);
            pos += 4 + len;
            if is_last {
                break;
            }
        }

        // A tiny std::io::Read wrapper that serves one byte at a time so BufferedReader never
        // reads past the end of the current FLAC frame.
        struct OneByteReader<'a> {
            data: &'a [u8],
            pos: usize,
        }
        impl std::io::Read for OneByteReader<'_> {
            fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
                if self.pos >= self.data.len() || buf.is_empty() {
                    return Ok(0);
                }
                buf[0] = self.data[self.pos];
                self.pos += 1;
                Ok(1)
            }
        }

        // Decode frame by frame using bale_flac_decode, advancing by the exact bytes claxon reads
        // per frame.
        let h = bale_flac_create(info.channels, info.bits_per_sample);
        assert!(!h.is_null());

        let mut actual = Vec::with_capacity(expected.len());
        let mut frame_count = 0usize;
        while pos < flac_bytes.len() {
            let mut reader = OneByteReader {
                data: &flac_bytes[pos..],
                pos: 0,
            };
            {
                let mut fr = FrameReader::new(BufferedReader::new(&mut reader));
                let blk = fr.read_next_or_eof(Vec::new()).unwrap();
                if blk.is_none() {
                    break;
                }
            }
            let frame_len = reader.pos;
            assert!(frame_len > 0);
            let frame_slice = &flac_bytes[pos..pos + frame_len];

            let mut out = BaleFlacBlock {
                pcm: core::ptr::null(),
                channels: 0,
                bits_per_sample: 0,
                samples: 0,
                reserved: [1; 3],
            };
            // SAFETY: valid handle, readable frame slice, writable out block.
            let rc =
                unsafe { bale_flac_decode(h, frame_slice.as_ptr(), frame_slice.len(), &mut out) };
            assert_eq!(rc, BLOCK);
            assert_eq!(out.channels, info.channels);
            assert_eq!(out.bits_per_sample, info.bits_per_sample);
            assert!(out.samples > 0);
            assert_eq!(out.reserved, [0; 3]);
            // SAFETY: `out.pcm` points to `out.samples * out.channels` valid i32s until next decode.
            let pcm = unsafe {
                core::slice::from_raw_parts(out.pcm, (out.samples * out.channels) as usize)
            };
            actual.extend_from_slice(pcm);
            frame_count += 1;
            pos += frame_len;
        }

        assert!(frame_count > 0);
        assert_eq!(actual, expected);

        // Also verify E_FORMAT when channel count or bit depth doesn't match create.
        let wrong_h = bale_flac_create(1, 16);
        assert!(!wrong_h.is_null());
        let mut first_frame_pos = 4usize;
        loop {
            let is_last = (flac_bytes[first_frame_pos] & 0x80) != 0;
            let len = ((flac_bytes[first_frame_pos + 1] as usize) << 16)
                | ((flac_bytes[first_frame_pos + 2] as usize) << 8)
                | (flac_bytes[first_frame_pos + 3] as usize);
            first_frame_pos += 4 + len;
            if is_last {
                break;
            }
        }
        let mut sentinel = BaleFlacBlock {
            pcm: core::ptr::null(),
            channels: 99,
            bits_per_sample: 99,
            samples: 99,
            reserved: [7; 3],
        };
        // SAFETY: valid handle, readable slice, writable sentinel.
        let rc = unsafe {
            bale_flac_decode(
                wrong_h,
                flac_bytes[first_frame_pos..].as_ptr(),
                flac_bytes.len() - first_frame_pos,
                &mut sentinel,
            )
        };
        assert_eq!(rc, E_FORMAT);
        assert_eq!(sentinel.channels, 99);
        assert_eq!(sentinel.samples, 99);

        // SAFETY: live handles.
        unsafe {
            bale_flac_destroy(wrong_h);
            bale_flac_destroy(h);
        }
    }
}

#[cfg(test)]
mod header_tests {
    use super::frame_header_bits_per_sample;

    #[test]
    fn header_depth_codes_map_to_bits() {
        let header = |code: u8| [0xFF, 0xF8, 0x69, code << 1];
        assert_eq!(frame_header_bits_per_sample(&header(0), 18), Some(18));
        assert_eq!(frame_header_bits_per_sample(&header(1), 18), Some(8));
        assert_eq!(frame_header_bits_per_sample(&header(3), 18), None);
        assert_eq!(frame_header_bits_per_sample(&header(6), 18), Some(24));
        assert_eq!(frame_header_bits_per_sample(&header(7), 18), Some(32));
        assert_eq!(frame_header_bits_per_sample(&[0xFF, 0xF8], 16), None);
    }
}
