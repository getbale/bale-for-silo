//! Audio sample-format, channel-layout and sample-rate converter C ABI (`bale_swr_*`, ABI 1),
//! backed by `rubato` (`Fft` resampler) and a port of FFmpeg `libswresample`'s default channel
//! rematrix.

mod converter;
pub mod layout;
pub mod matrix;

use converter::{Converter, Fmt, Params};
use core::ffi::c_void;

/// Returned by [`bale_swr_abi_version`]; bumped whenever a `bale_swr_*` export changes.
pub const ABI_VERSION: u32 = 1;

/// Result: success.
pub const OK: i32 = 0;
/// Result: null pointer, wrong `struct_size`, or output capacity too small.
pub const E_ARG: i32 = -1;
/// Result: format, layout or rate combination not supported (caller keeps swresample).
pub const E_UNSUPPORTED: i32 = -2;
/// Result: allocation failure.
pub const E_MEMORY: i32 = -3;

/// Sample format IDs matching `include/bale_swr.h`.
pub const FMT_U8: u32 = 0;
pub const FMT_S16: u32 = 1;
pub const FMT_S32: u32 = 2;
pub const FMT_FLT: u32 = 3;
pub const FMT_DBL: u32 = 4;

/// Configuration passed to [`bale_swr_create`]. Layout matches `include/bale_swr.h`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct BaleSwrParams {
    pub struct_size: u32,
    pub in_format: u32,
    pub in_planar: u32,
    pub in_channels: u32,
    pub in_channel_mask: u64,
    pub in_rate: u32,
    pub out_format: u32,
    pub out_channel_mask: u64,
    pub out_rate: u32,
    pub flags: u32,
}

const _: () = assert!(core::mem::size_of::<BaleSwrParams>() == 48);

fn parse_fmt(code: u32) -> Option<Fmt> {
    match code {
        FMT_U8 => Some(Fmt::U8),
        FMT_S16 => Some(Fmt::S16),
        FMT_S32 => Some(Fmt::S32),
        FMT_FLT => Some(Fmt::F32),
        FMT_DBL => Some(Fmt::F64),
        _ => None,
    }
}

/// Audio converter ABI version (1).
#[unsafe(no_mangle)]
pub extern "C" fn bale_swr_abi_version() -> u32 {
    ABI_VERSION
}

/// Creates a converter context for `params` and stores it in `*context`.
/// Returns [`OK`], [`E_ARG`], [`E_UNSUPPORTED`], or [`E_MEMORY`].
///
/// # Safety
/// `params` must point to a readable `BaleSwrParams` (or be null); `context` must point to a
/// writable pointer slot (or be null).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_swr_create(
    params: *const BaleSwrParams,
    context: *mut *mut c_void,
) -> i32 {
    if !context.is_null() {
        // SAFETY: the caller guarantees a writable out pointer when non-null.
        unsafe { *context = core::ptr::null_mut() };
    }
    if params.is_null() || context.is_null() {
        return E_ARG;
    }
    // SAFETY: validated non-null; the caller guarantees a readable `BaleSwrParams`.
    let p = unsafe { &*params };
    if p.struct_size != core::mem::size_of::<BaleSwrParams>() as u32 {
        return E_ARG;
    }
    if p.flags != 0 || p.in_planar > 1 {
        return E_UNSUPPORTED;
    }
    let (Some(in_fmt), Some(out_fmt)) = (parse_fmt(p.in_format), parse_fmt(p.out_format)) else {
        return E_UNSUPPORTED;
    };
    let conv_params = Params {
        in_fmt,
        in_planar: p.in_planar != 0,
        in_channels: p.in_channels as usize,
        in_mask: p.in_channel_mask,
        in_rate: p.in_rate,
        out_fmt,
        out_mask: p.out_channel_mask,
        out_rate: p.out_rate,
    };
    let Ok(conv) = Converter::new(conv_params) else {
        return E_UNSUPPORTED;
    };
    let boxed = Box::new(conv);
    // SAFETY: validated non-null; the caller guarantees a writable out pointer.
    unsafe { *context = Box::into_raw(boxed).cast() };
    OK
}

/// Converts `in_frames` input frames into interleaved `out` (capacity `out_capacity` frames).
/// `*out_frames` receives the number of frames written (possibly 0).
///
/// # Safety
/// `context` must be a live pointer from [`bale_swr_create`] (or null). When `in_frames > 0`,
/// `input` must point to `in_channels` readable plane pointers (when planar) or 1 pointer (when
/// interleaved), each pointing to enough readable bytes for `in_frames`. `out` must point to
/// `out_capacity` writable output frames when `out_capacity > 0`. `out_frames` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_swr_convert(
    context: *mut c_void,
    input: *const *const u8,
    in_frames: u32,
    out: *mut u8,
    out_capacity: u32,
    out_frames: *mut u32,
) -> i32 {
    // SAFETY: the caller guarantees a writable `u32` (or null).
    let Some(out_frames) = (unsafe { out_frames.as_mut() }) else {
        return E_ARG;
    };
    *out_frames = 0;
    // SAFETY: the caller guarantees a live converter pointer (or null) used on one thread at a time.
    let Some(conv) = (unsafe { context.cast::<Converter>().as_mut() }) else {
        return E_ARG;
    };
    if in_frames == 0 {
        return OK;
    }
    if input.is_null() {
        return E_ARG;
    }

    let frames = in_frames as usize;
    let in_ch = conv.in_channels();
    let sample_bytes = conv.in_sample_bytes();
    let (plane_count, plane_bytes) = if conv.in_planar() {
        let Some(bytes) = frames.checked_mul(sample_bytes) else {
            return E_ARG;
        };
        (in_ch, bytes)
    } else {
        let Some(bytes) = frames
            .checked_mul(in_ch)
            .and_then(|n| n.checked_mul(sample_bytes))
        else {
            return E_ARG;
        };
        (1, bytes)
    };

    // Build plane slices on the stack (in_channels <= 8): zero heap allocation.
    let mut planes: [&[u8]; 8] = [&[]; 8];
    // SAFETY: validated non-null `input` and `plane_count <= 8`.
    let ptrs = unsafe { core::slice::from_raw_parts(input, plane_count) };
    for (slot, &ptr) in planes.iter_mut().zip(ptrs.iter()) {
        if ptr.is_null() {
            return E_ARG;
        }
        // SAFETY: validated non-null; the caller guarantees `plane_bytes` readable bytes per plane.
        *slot = unsafe { core::slice::from_raw_parts(ptr, plane_bytes) };
    }

    let cap = out_capacity as usize;
    let Some(out_bytes) = cap.checked_mul(conv.out_bytes_per_frame()) else {
        return E_ARG;
    };
    let out_slice = if out_bytes == 0 {
        &mut [][..]
    } else {
        if out.is_null() {
            return E_ARG;
        }
        // SAFETY: validated non-null; the caller guarantees `out_bytes` writable bytes.
        unsafe { core::slice::from_raw_parts_mut(out, out_bytes) }
    };

    match conv.convert(&planes[..plane_count], frames, out_slice, cap) {
        Ok(written) => {
            *out_frames = written as u32;
            OK
        }
        Err(()) => E_ARG,
    }
}

/// Upper bound of output frames one [`bale_swr_convert`] of `in_frames` input frames can write.
///
/// # Safety
/// `context` must be a live pointer from [`bale_swr_create`] (or null).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_swr_out_frames_max(context: *mut c_void, in_frames: u32) -> u32 {
    // SAFETY: the caller guarantees a live converter pointer (or null).
    let Some(conv) = (unsafe { context.cast::<Converter>().as_ref() }) else {
        return 0;
    };
    conv.out_frames_max(in_frames)
}

/// At the end of the stream: writes remaining output (repeat until `*out_frames` is 0).
///
/// # Safety
/// `context` must be a live pointer from [`bale_swr_create`] (or null). `out` must point to
/// `out_capacity` writable output frames when `out_capacity > 0`. `out_frames` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_swr_flush(
    context: *mut c_void,
    out: *mut u8,
    out_capacity: u32,
    out_frames: *mut u32,
) -> i32 {
    // SAFETY: the caller guarantees a writable `u32` (or null).
    let Some(out_frames) = (unsafe { out_frames.as_mut() }) else {
        return E_ARG;
    };
    *out_frames = 0;
    // SAFETY: the caller guarantees a live converter pointer (or null).
    let Some(conv) = (unsafe { context.cast::<Converter>().as_mut() }) else {
        return E_ARG;
    };
    if out_capacity == 0 {
        return if conv.buffered_out_frames() > 0 {
            E_ARG
        } else {
            OK
        };
    }
    if out.is_null() {
        return E_ARG;
    }
    let cap = out_capacity as usize;
    let Some(out_bytes) = cap.checked_mul(conv.out_bytes_per_frame()) else {
        return E_ARG;
    };
    // SAFETY: validated non-null; the caller guarantees `out_bytes` writable bytes.
    let out_slice = unsafe { core::slice::from_raw_parts_mut(out, out_bytes) };
    *out_frames = conv.flush(out_slice, cap) as u32;
    OK
}

/// Output frames held inside that later converts or flush will write.
///
/// # Safety
/// `context` must be a live pointer from [`bale_swr_create`] (or null).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_swr_buffered_out_frames(context: *mut c_void) -> u64 {
    // SAFETY: the caller guarantees a live converter pointer (or null).
    let Some(conv) = (unsafe { context.cast::<Converter>().as_ref() }) else {
        return 0;
    };
    conv.buffered_out_frames()
}

/// Drops everything held inside (seek or discontinuity); the next input frame is frame 0 again.
///
/// # Safety
/// `context` must be a live pointer from [`bale_swr_create`] (or null).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_swr_reset(context: *mut c_void) {
    // SAFETY: the caller guarantees a live converter pointer (or null).
    if let Some(conv) = unsafe { context.cast::<Converter>().as_mut() } {
        conv.reset();
    }
}

/// Destroys a converter created by [`bale_swr_create`]. Null is a no-op.
///
/// # Safety
/// `context` must be null or a live pointer from [`bale_swr_create`], never used again after.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_swr_destroy(context: *mut c_void) {
    if context.is_null() {
        return;
    }
    // SAFETY: the caller transfers ownership of the pointer returned by `bale_swr_create`.
    drop(unsafe { Box::from_raw(context.cast::<Converter>()) });
}

#[cfg(test)]
mod tests {
    use super::converter::{Converter, Fmt, Params, auto_fft_chunk};
    use super::layout::{self, BC, BL, BR, FC, FL, FR, LFE, SL, SR, STEREO};
    use super::matrix;
    use super::*;
    use core::ptr;

    fn make_params(in_fmt: Fmt, planar: bool, lay: &str, rate: u32) -> Params {
        let m = layout::by_name(lay).unwrap();
        Params {
            in_fmt,
            in_planar: planar,
            in_channels: m.count_ones() as usize,
            in_mask: m,
            in_rate: rate,
            out_fmt: Fmt::F32,
            out_mask: layout::by_name("7.1").unwrap(),
            out_rate: 48_000,
        }
    }

    fn signal_s32(n: usize, ch: usize) -> Vec<u8> {
        let mut s = 12345u32;
        (0..n * ch)
            .flat_map(|_| {
                s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                ((s >> 8) as i32 - (1 << 23)).wrapping_shl(8).to_le_bytes()
            })
            .collect()
    }

    fn run_stream(p: Params, data: &[u8], frame: usize, flush_cap: usize) -> Vec<u8> {
        let mut c = Converter::new(p).unwrap();
        let ch = p.in_channels;
        let total = data.len() / (4 * ch);
        let fb = c.out_bytes_per_frame();
        let cap = (c.out_frames_max(frame.min(total) as u32) as usize).max(1);
        let mut buf = vec![0u8; cap * fb];
        let mut out = Vec::new();
        let mut s = 0;
        while s < total {
            let n = frame.min(total - s);
            let il = &data[s * ch * 4..(s + n) * ch * 4];
            let planes: Vec<Vec<u8>> = if p.in_planar {
                (0..ch)
                    .map(|c| {
                        (0..n)
                            .flat_map(|f| il[(f * ch + c) * 4..(f * ch + c) * 4 + 4].to_vec())
                            .collect()
                    })
                    .collect()
            } else {
                vec![il.to_vec()]
            };
            let refs: Vec<&[u8]> = planes.iter().map(|v| v.as_slice()).collect();
            let w = c.convert(&refs, n, &mut buf, cap).unwrap();
            out.extend_from_slice(&buf[..w * fb]);
            s += n;
        }
        let mut fbuf = vec![0u8; flush_cap * fb];
        loop {
            let w = c.flush(&mut fbuf, flush_cap);
            if w == 0 {
                break;
            }
            out.extend_from_slice(&fbuf[..w * fb]);
        }
        assert_eq!(c.buffered_out_frames(), 0);
        out
    }

    #[test]
    fn frame_size_does_not_change_output() {
        for &(rate, lay) in &[
            (44_100, "stereo"),
            (96_000, "5.1"),
            (192_000, "7.1"),
            (48_000, "6.1"),
            (88_200, "mono"),
        ] {
            let p = make_params(Fmt::S32, true, lay, rate);
            let data = signal_s32(rate as usize / 4 + 77, p.in_channels);
            let whole = run_stream(p, &data, usize::MAX >> 8, 4096);
            for frame in [4096, 40, 80, 512, 1024, 960, 1] {
                if frame == 1 && rate > 48_000 {
                    continue;
                }
                assert_eq!(
                    run_stream(p, &data, frame, 4096),
                    whole,
                    "rate {rate} {lay} frame {frame}"
                );
            }
            let total = data.len() / (4 * p.in_channels);
            let expect = (total as u64 * 48_000).div_ceil(rate as u64) as usize;
            assert_eq!(whole.len() / 32, expect, "length {rate}");
        }
    }

    #[test]
    fn planar_equals_interleaved() {
        let a = make_params(Fmt::S32, true, "5.1", 96_000);
        let b = Params {
            in_planar: false,
            ..a
        };
        let d = signal_s32(12_000, 6);
        assert_eq!(run_stream(a, &d, 512, 4096), run_stream(b, &d, 512, 4096));
    }

    #[test]
    fn matrix_upmix_and_downmix() {
        let m = matrix::build(
            layout::by_name("6.1").unwrap(),
            layout::by_name("7.1").unwrap(),
            false,
        )
        .unwrap();
        assert!((m[4][4] - core::f64::consts::FRAC_1_SQRT_2).abs() < 1e-12 && m[5][4] == m[4][4]);
        let d = matrix::build(layout::by_name("5.1").unwrap(), STEREO, false).unwrap();
        assert_eq!(
            d[0],
            vec![
                1.0,
                0.0,
                core::f64::consts::FRAC_1_SQRT_2,
                0.0,
                core::f64::consts::FRAC_1_SQRT_2,
                0.0
            ]
        );
        let n = matrix::build(layout::by_name("5.1").unwrap(), STEREO, true).unwrap();
        assert!((n[0].iter().sum::<f64>() - 1.0).abs() < 1e-12);
        // Unsupported channel bit rejected.
        assert!(matrix::build(1u64 << 30, STEREO, false).is_none());
    }

    #[test]
    fn even_fft_block_rule() {
        for &in_rate in &[
            8000, 11025, 16000, 22050, 32000, 44100, 88200, 96000, 176400, 192000,
        ] {
            for &out_rate in &[44100, 48000, 96000] {
                if in_rate == out_rate {
                    continue;
                }
                let chunk = auto_fft_chunk(in_rate, out_rate).unwrap();
                assert_eq!(chunk % 2, 0, "odd chunk {chunk} for {in_rate}->{out_rate}");
            }
        }
        // Pathological coprime rate ratio rejected instead of allocating huge buffers.
        assert!(auto_fft_chunk(44_101, 48_000).is_none());
    }

    #[test]
    fn multi_call_flush_and_buffered_count() {
        let p = make_params(Fmt::S32, false, "stereo", 44_100);
        let data = signal_s32(5000, 2);
        let whole = run_stream(p, &data, 512, 4096);
        let chunked_flush = run_stream(p, &data, 512, 64);
        assert_eq!(chunked_flush, whole);
    }

    #[test]
    fn s16_rematrix_clips_instead_of_wrapping() {
        // 5.0 -> stereo has 3 inputs per output channel (FL + FC + BL); at -32768 on every channel,
        // swr wraps around to +32767, whereas bale_swr clips to -32768.
        let p = Params {
            in_fmt: Fmt::S16,
            in_planar: false,
            in_channels: 5,
            in_mask: STEREO | FC | BL | BR,
            in_rate: 48_000,
            out_fmt: Fmt::S16,
            out_mask: STEREO,
            out_rate: 48_000,
        };
        let mut c = Converter::new(p).unwrap();
        let sample = (-32768i16).to_le_bytes();
        let mut input = Vec::new();
        for _ in 0..5 {
            input.extend_from_slice(&sample);
        }
        let mut out = [0u8; 4];
        let written = c.convert(&[&input], 1, &mut out, 1).unwrap();
        assert_eq!(written, 1);
        let left = i16::from_le_bytes([out[0], out[1]]);
        let right = i16::from_le_bytes([out[2], out[3]]);
        assert_eq!(left, -32768);
        assert_eq!(right, -32768);
    }

    #[test]
    fn c_abi_lifecycle_reset_and_validation() {
        assert_eq!(bale_swr_abi_version(), 1);
        let mut ctx: *mut c_void = ptr::null_mut();

        // Wrong struct_size -> E_ARG.
        let bad_size = BaleSwrParams {
            struct_size: 4,
            in_format: FMT_S16,
            in_planar: 0,
            in_channels: 2,
            in_channel_mask: STEREO,
            in_rate: 48_000,
            out_format: FMT_FLT,
            out_channel_mask: STEREO,
            out_rate: 48_000,
            flags: 0,
        };
        // SAFETY: test: the params are a local struct and `ctx` a writable local out-slot.
        assert_eq!(unsafe { bale_swr_create(&bad_size, &mut ctx) }, E_ARG);
        assert!(ctx.is_null());

        // Resampling to S16 -> E_UNSUPPORTED.
        let bad_out = BaleSwrParams {
            struct_size: core::mem::size_of::<BaleSwrParams>() as u32,
            in_format: FMT_S16,
            in_planar: 0,
            in_channels: 2,
            in_channel_mask: STEREO,
            in_rate: 44_100,
            out_format: FMT_S16,
            out_channel_mask: STEREO,
            out_rate: 48_000,
            flags: 0,
        };
        assert_eq!(
            // SAFETY: test: the params are a local struct and `ctx` a writable local out-slot.
            unsafe { bale_swr_create(&bad_out, &mut ctx) },
            E_UNSUPPORTED
        );

        // Valid 44.1k -> 48k stereo FLT.
        let ok = BaleSwrParams {
            out_format: FMT_FLT,
            ..bad_out
        };
        // SAFETY: test: the params are a local struct and `ctx` a writable local out-slot.
        assert_eq!(unsafe { bale_swr_create(&ok, &mut ctx) }, OK);
        assert!(!ctx.is_null());

        let input = vec![0u8; 512 * 2 * 2];
        let in_ptrs = [input.as_ptr()];
        // SAFETY: test: `ctx` is the live context created above and is destroyed only at the end.
        let max_out = unsafe { bale_swr_out_frames_max(ctx, 512) };
        let mut out_buf = vec![0u8; (max_out as usize).max(1) * 2 * 4];
        let mut out_frames = 0u32;
        assert_eq!(
            // SAFETY: test: live `ctx`; `in_ptrs` holds one plane of 512 stereo s16 frames, and `out_buf` has room for
            // `max_out` stereo f32 frames, the count passed.
            unsafe {
                bale_swr_convert(
                    ctx,
                    in_ptrs.as_ptr(),
                    512,
                    out_buf.as_mut_ptr(),
                    max_out,
                    &mut out_frames,
                )
            },
            OK
        );
        // SAFETY: test: `ctx` is the live context created above and is destroyed only at the end.
        assert!(unsafe { bale_swr_buffered_out_frames(ctx) } > 0);

        // Reset clears buffered frames.
        // SAFETY: test: `ctx` is the live context created above.
        unsafe { bale_swr_reset(ctx) };
        // SAFETY: test: `ctx` is the live context created above and is destroyed only at the end.
        assert_eq!(unsafe { bale_swr_buffered_out_frames(ctx) }, 0);

        // SAFETY: test: `ctx` was created above and is destroyed exactly once here.
        unsafe { bale_swr_destroy(ctx) };
        // SAFETY: test: destroy accepts null and does nothing.
        unsafe { bale_swr_destroy(ptr::null_mut()) };
    }

    #[test]
    fn layout_masks_match_ffmpeg_bits() {
        assert_eq!(
            FL | FR | FC | LFE | BL | BR | SL | SR,
            layout::by_name("7.1").unwrap()
        );
        assert_eq!(
            FL | FR | FC | LFE | BC | SL | SR,
            layout::by_name("6.1").unwrap()
        );
    }
}
