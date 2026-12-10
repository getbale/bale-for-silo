#![no_main]
//! demux_ts over arbitrary bytes: open, read every packet, seek (keyframe and any) and read on,
//! all on a seekable source, or forward-only when the first byte is odd (where seeking must fail
//! without a backward read). A panic, a hang or runaway memory is a finding.
//!
//! Run from native/bale-gpu/fuzz: `cargo +nightly fuzz run demux_ts -- -rss_limit_mb=512`.

#[allow(dead_code, unused_imports)]
#[path = "../../src/demux_ts/mod.rs"]
mod demux_ts;

use demux_ts::{Options, SeekMode, Source, TsDemuxer};
use libfuzzer_sys::fuzz_target;
use std::io;

struct Mem {
    data: Vec<u8>,
    forward: bool,
    end: u64,
}

impl Source for Mem {
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> io::Result<usize> {
        if self.forward {
            assert!(offset >= self.end, "backward read on a forward-only source");
        }
        let len = self.data.len() as u64;
        if offset >= len {
            return Ok(0);
        }
        let n = ((len - offset) as usize).min(buf.len());
        buf[..n].copy_from_slice(&self.data[offset as usize..offset as usize + n]);
        self.end = offset + n as u64;
        Ok(n)
    }

    fn size(&self) -> Option<u64> {
        (!self.forward).then_some(self.data.len() as u64)
    }

    fn seekable(&self) -> bool {
        !self.forward
    }
}

fn drain(d: &mut TsDemuxer<Mem>, max: usize) {
    for _ in 0..max {
        match d.read_packet() {
            Ok(Some(p)) => {
                std::hint::black_box(p.data.iter().fold(0u8, |a, &b| a ^ b));
            }
            Ok(None) => break,
            Err(demux_ts::Error::Limit) => {}
            Err(_) => break,
        }
    }
}

fuzz_target!(|data: &[u8]| {
    if data.len() < 2 {
        return;
    }
    let forward = data[0] & 1 == 1;
    let pick = data[1];
    let src = Mem {
        data: data[2..].to_vec(),
        forward,
        end: 0,
    };
    // A small limit so the oversized-PES path runs often.
    let opts = Options {
        max_packet_bytes: if pick & 0x80 != 0 { 4096 } else { 1 << 20 },
    };
    let Ok(mut d) = TsDemuxer::open(src, opts) else {
        return;
    };
    drain(&mut d, 100_000);
    let tracks = d.tracks().len();
    if tracks == 0 {
        return;
    }
    let track = (pick as usize) % tracks;
    let start = d.tracks()[track].start_time;
    let base = if start == demux_ts::NOPTS { 0 } else { start };
    for (k, mode, t) in [
        (pick as i64 * 9000, SeekMode::Any, Some(track)),
        (pick as i64 * 3000, SeekMode::Keyframe, None),
        (-(pick as i64) * 90000, SeekMode::Keyframe, Some(track)),
    ] {
        let r = d.seek(t, base + k, mode);
        if forward {
            assert!(r.is_err(), "seek on a forward-only source");
            return;
        }
        if r.is_ok() {
            drain(&mut d, 300);
        }
    }
});
