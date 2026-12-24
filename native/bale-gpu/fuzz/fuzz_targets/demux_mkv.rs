//! Fuzzes the Matroska demuxer through the handle layer the C ABI wraps: open, read_packet, seek, set_discard,
//! reset, the start-time probe, the codecpar keyframe lookup and the audio parameters, on seekable
//! and forward-only sources, with injected IO errors. Panics are what the fuzzer finds (the C ABI would catch and poison them). After every run
//! all packet memory must be released, and a forward-only source must never have been read backwards.
//!
//! Input: byte 0 = mode flags, bytes 1..9 = operation seed, the rest = the file.
//! Run: `cargo +nightly fuzz run demux_mkv corpus/demux_mkv -- -rss_limit_mb=2048 -max_len=262144`
//! Seed corpus: the fixtures in tests/data/demux with 9 zero bytes in front.
#![no_main]

use bale_gpu::demux::demuxer::SeekRequest;
use bale_gpu::demux::handle::Handle;
use bale_gpu::demux::io::{Error, Limits, Mem, PADDING, PacketAlloc, Result, Source};
use libfuzzer_sys::fuzz_target;
use std::cell::Cell;
use std::ptr::NonNull;
use std::rc::Rc;

struct Src {
    data: Rc<[u8]>,
    forward: bool,
    at: u64,
    fail_at: Option<u64>,
    backward: Rc<Cell<u32>>,
}

impl Source for Src {
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> Result<usize> {
        if self.forward && offset < self.at {
            self.backward.set(self.backward.get() + 1);
            return Err(Error::Io);
        }
        if let Some(f) = self.fail_at
            && offset <= f
            && offset + buf.len() as u64 > f
        {
            self.fail_at = None;
            return Err(Error::Io);
        }
        let start = offset.min(self.data.len() as u64) as usize;
        let n = buf.len().min(self.data.len() - start);
        buf[..n].copy_from_slice(&self.data[start..start + n]);
        self.at = offset + n as u64;
        Ok(n)
    }
    fn size(&self) -> Option<u64> {
        (!self.forward).then_some(self.data.len() as u64)
    }
    fn seekable(&self) -> bool {
        !self.forward
    }
}

struct Alloc(Rc<Cell<i64>>);

impl PacketAlloc for Alloc {
    fn alloc(&mut self, len: usize) -> Option<Mem> {
        let raw = Box::into_raw(vec![0u8; len + PADDING].into_boxed_slice()) as *mut u8;
        self.0.set(self.0.get() + 1);
        Some(Mem {
            ptr: NonNull::new(raw)?,
            len,
            token: raw as *mut _,
        })
    }
    fn release(&mut self, mem: Mem) {
        free(mem);
        self.0.set(self.0.get() - 1);
    }
}

fn free(mem: Mem) {
    let slice = std::ptr::slice_from_raw_parts_mut(mem.ptr.as_ptr(), mem.len + PADDING);
    // SAFETY: made by Alloc::alloc from a boxed slice of exactly this length.
    drop(unsafe { Box::from_raw(slice) });
}

fuzz_target!(|input: &[u8]| {
    if input.len() < 9 {
        return;
    }
    let flags = input[0];
    let mut seed = u64::from_le_bytes(input[1..9].try_into().unwrap());
    let data: Rc<[u8]> = input[9..].into();
    let mut next = move || {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        seed >> 33
    };
    let live = Rc::new(Cell::new(0i64));
    let backward = Rc::new(Cell::new(0u32));
    let forward = flags & 1 != 0;
    let src = Src {
        data: data.clone(),
        forward,
        at: 0,
        fail_at: (flags & 4 != 0).then(|| next() % (data.len() as u64 + 1)),
        backward: backward.clone(),
    };
    // Small limits keep runs fast and exercise the E_LIMIT paths; the defaults are tested in-crate.
    let limits = Limits {
        max_packet_bytes: 1 << 20,
        max_header_bytes: 1 << 20,
        max_index_entries: 4096,
        read_chunk: if flags & 8 != 0 { 4096 } else { 64 << 10 },
        eager_index: flags & 2 != 0,
        // No Cues: a tiny keyframe-walk cap exercises the capped landing.
        max_key_walk_bytes: if flags & 64 != 0 { 2048 } else { 1 << 20 },
        // Byte 0 has no bit left: the seed's lowest one lets the start-time probe read on for late subtitles.
        whole_probe: input[1] & 1 != 0,
    };
    let Ok(mut h) = Handle::open(Box::new(src), Box::new(Alloc(live.clone())), limits, 1) else {
        assert_eq!(live.get(), 0);
        return;
    };
    let tracks = h.tracks().len();
    let _ = h.chapters().len();
    let duration = h.format().duration;
    if flags & 16 != 0 {
        let _ = h.starts();
    }
    if flags & 32 != 0 && tracks > 0 {
        let _ = h.first_keyframe(next() as usize % tracks).map(|k| k.len());
    }
    if flags & 128 != 0 && tracks > 0 {
        let _ = h.audio_params(next() as usize % tracks);
    }
    let mut ops = 0;
    let mut errors = 0;
    while ops < 400 && errors < 32 {
        ops += 1;
        match next() % 16 {
            0 if tracks > 0 => h.set_discard(next() as usize % tracks, next() & 1 == 0),
            1 => h.reset(),
            2 | 3 => {
                let span = duration.filter(|&d| d > 0).unwrap_or(10_000_000);
                let ts = (next() as i64 % (span + 1)) - 1_000;
                let req = SeekRequest {
                    track: (tracks > 0 && next() & 3 == 0).then(|| next() as usize % tracks),
                    min_ts: if next() & 1 == 0 {
                        i64::MIN
                    } else {
                        ts - 500_000
                    },
                    ts,
                    max_ts: if next() & 1 == 0 {
                        i64::MAX
                    } else {
                        ts + 500_000
                    },
                    any: next() & 7 == 0,
                };
                if h.seek(&req).is_err() {
                    errors += 1;
                }
            }
            _ => match h.read_packet() {
                Ok(Some(mut p)) => {
                    if let Some(m) = p.data.take() {
                        // SAFETY: the packet's memory, len + PADDING bytes from our allocator.
                        let pad = unsafe {
                            std::slice::from_raw_parts(m.ptr.as_ptr().add(m.len), PADDING)
                        };
                        assert!(pad.iter().all(|&b| b == 0));
                        free(m);
                        live.set(live.get() - 1);
                    }
                }
                Ok(None) => {
                    if next() & 1 == 0 {
                        break;
                    }
                }
                Err(_) => errors += 1,
            },
        }
    }
    h.close();
    drop(h);
    assert_eq!(live.get(), 0, "packet memory leaked");
    if forward {
        assert_eq!(backward.get(), 0, "forward-only source read backwards");
    }
});
