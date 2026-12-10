//! Fuzzes MPEG-TS/M2TS through the bale_demux C ABI as the wrapper calls it: open (formats = MPEG-TS), format,
//! track, video_params, audio_params, set_discard, read_packet, seek, reset, stats and destroy, on seekable
//! and forward-only sources (with and without a known size), with injected IO errors. A panic is a finding (libfuzzer-sys's panic hook
//! aborts before the ABI's catch_unwind would poison the handle). After destroy all packet memory must be back, and a forward-only source
//! must never have been read backwards.
//!
//! Input: byte 0 = mode flags, bytes 1..9 = operation seed, the rest = the file.
//! Run: `cargo +nightly fuzz run demux_abi_ts corpus/demux_abi_ts -- -rss_limit_mb=1024 -max_len=262144`
//! Seed corpus: the clips in tests/data/demux_ts with 9 zero bytes in front.
#![no_main]

use bale_gpu::codecpar::{BaleVideoParams, PARAMS_SIZE_1};
use bale_gpu::demux::ffi::*;
use libfuzzer_sys::fuzz_target;
use std::ffi::c_void;
use std::ptr;

struct Src<'a> {
    data: &'a [u8],
    forward: bool,
    at: u64,
    fail_at: Option<u64>,
    backward: u32,
}

unsafe extern "C" fn read_at(o: *mut c_void, off: u64, buf: *mut u8, size: u64) -> i64 {
    // SAFETY: o is the run's Src; buf holds size bytes (ABI contract).
    let s = unsafe { &mut *(o as *mut Src<'_>) };
    if s.forward && off < s.at {
        s.backward += 1;
        return -1;
    }
    if let Some(f) = s.fail_at
        && off <= f
        && off + size > f
    {
        s.fail_at = None;
        return -1;
    }
    let st = off.min(s.data.len() as u64) as usize;
    let n = (size as usize).min(s.data.len() - st);
    // SAFETY: as above.
    unsafe { ptr::copy_nonoverlapping(s.data.as_ptr().add(st), buf, n) };
    s.at = off + n as u64;
    n as i64
}

unsafe extern "C" fn alloc(o: *mut c_void, size: u64, token: *mut *mut c_void) -> *mut u8 {
    // SAFETY: o is the live counter; token writable.
    unsafe { *(o as *mut i64) += 1 };
    let raw = Box::into_raw(Box::new(vec![0u8; size as usize + 64].into_boxed_slice()));
    // SAFETY: as above.
    unsafe {
        *token = raw as *mut c_void;
        (*raw).as_mut_ptr()
    }
}

unsafe extern "C" fn release(o: *mut c_void, token: *mut c_void) {
    // SAFETY: as above; the token is a Box made by alloc.
    unsafe {
        *(o as *mut i64) -= 1;
        drop(Box::from_raw(token as *mut Box<[u8]>));
    }
}

fuzz_target!(|input: &[u8]| {
    if input.len() < 9 {
        return;
    }
    let flags = input[0];
    let mut seed = u64::from_le_bytes(input[1..9].try_into().unwrap());
    let data = &input[9..];
    let mut next = move || {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        seed >> 33
    };
    let forward = flags & 1 != 0;
    let mut src = Src {
        data,
        forward,
        at: 0,
        fail_at: (flags & 4 != 0).then(|| next() % (data.len() as u64 + 1)),
        backward: 0,
    };
    let mut live = 0i64;
    let io = BaleDemuxIo {
        struct_size: IO_SIZE_1,
        flags: if forward { 0 } else { IO_SEEKABLE },
        size: if forward || flags & 2 != 0 {
            UNKNOWN_SIZE
        } else {
            data.len() as u64
        },
        opaque: &mut src as *mut Src<'_> as *mut c_void,
        read_at: Some(read_at),
        aborted: None,
        reserved: [0; 4],
    };
    let al = BaleDemuxAlloc {
        opaque: &mut live as *mut i64 as *mut c_void,
        alloc: Some(alloc),
        release: Some(release),
    };
    // Small packet limit: exercises E_LIMIT; the defaults are tested in-crate.
    let cfg = BaleDemuxConfig {
        struct_size: CONFIG_SIZE_1,
        max_packet_bytes: if flags & 8 != 0 { 4096 } else { 1 << 20 },
        ..Default::default()
    };
    let mut h = ptr::null_mut();
    // SAFETY: valid structs; src and live outlive the handle.
    let r = unsafe { bale_demux_open(&io, &al, &cfg, FORMAT_MPEGTS, &mut h) };
    if r != OK {
        assert!(h.is_null());
        assert_eq!(live, 0);
        return;
    }
    // SAFETY: every call below gets the live handle and valid out structs, as the header requires.
    unsafe {
        let mut f: BaleDemuxFormat = std::mem::zeroed();
        f.struct_size = FORMAT_SIZE_1;
        let tracks = if bale_demux_format(h, &mut f) == OK {
            f.nb_tracks
        } else {
            0
        };
        for i in 0..tracks {
            let mut t: BaleDemuxTrack = std::mem::zeroed();
            t.struct_size = TRACK_SIZE_1;
            let _ = bale_demux_track(h, i, &mut t);
        }
        if flags & 16 != 0 && tracks > 0 {
            let mut p = BaleVideoParams {
                struct_size: PARAMS_SIZE_1,
                ..Default::default()
            };
            let _ = bale_demux_video_params(h, next() as u32 % tracks, &mut p);
            let mut a: BaleDemuxAudioParams = std::mem::zeroed();
            a.struct_size = AUDIO_PARAMS_SIZE_1;
            let _ = bale_demux_audio_params(h, next() as u32 % tracks, &mut a);
        }
        let span = if f.duration > 0 {
            f.duration * 9 / 100
        } else {
            900_000
        };
        let mut ops = 0;
        let mut errors = 0;
        while ops < 400 && errors < 32 {
            ops += 1;
            match next() % 16 {
                0 if tracks > 0 => {
                    let _ = bale_demux_set_discard(h, next() as u32 % tracks, (next() & 1) as u32);
                }
                1 => bale_demux_reset(h),
                2 | 3 => {
                    let ts = (next() as i64 % (span + 1)) - 9_000;
                    let track = if tracks > 0 && next() & 3 == 0 {
                        (next() as u32 % tracks) as i32
                    } else {
                        -1
                    };
                    let any = if next() & 7 == 0 { SEEK_ANY } else { 0 };
                    if bale_demux_seek(h, track, i64::MIN, ts, ts, any) != OK {
                        errors += 1;
                    }
                }
                4 => {
                    let mut s: BaleDemuxStats = std::mem::zeroed();
                    s.struct_size = STATS_SIZE_1;
                    assert_eq!(bale_demux_stats(h, &mut s), OK);
                }
                _ => {
                    let mut p: BaleDemuxPacket = std::mem::zeroed();
                    p.struct_size = PACKET_SIZE_1;
                    match bale_demux_read_packet(h, &mut p) {
                        OK => {
                            if !p.data.is_null() {
                                let pad =
                                    std::slice::from_raw_parts(p.data.add(p.size as usize), 64);
                                assert!(pad.iter().all(|&b| b == 0));
                            }
                            if !p.buffer.is_null() {
                                release(&mut live as *mut i64 as *mut c_void, p.buffer);
                            }
                        }
                        EOF => {
                            if next() & 1 == 0 {
                                break;
                            }
                        }
                        _ => errors += 1,
                    }
                }
            }
        }
        bale_demux_destroy(h);
    }
    assert_eq!(live, 0, "packet memory leaked");
    if forward {
        assert_eq!(src.backward, 0, "forward-only source read backwards");
    }
});
