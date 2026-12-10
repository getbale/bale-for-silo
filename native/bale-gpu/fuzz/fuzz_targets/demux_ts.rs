#![no_main]
//! demux_ts over arbitrary bytes: open, read every packet, seek (backward and forward) and read on,
//! all on a seekable source, or forward-only when the first byte is odd (where seeking must fail
//! without a backward read). With bit 1 of the first byte set, every PSI section that fits in its
//! packet gets a valid CRC first, so mutated PAT/PMT sections reach the parser instead of stopping
//! at the CRC check. A panic, a hang or runaway memory is a finding.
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

fn crc32_mpeg(d: &[u8]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for &b in d {
        c ^= (b as u32) << 24;
        for _ in 0..8 {
            c = if c & 0x8000_0000 != 0 {
                (c << 1) ^ 0x04C1_1DB7
            } else {
                c << 1
            };
        }
    }
    c
}

/// Rewrites the CRC of each section that starts and ends inside one 188-byte packet (packets
/// counted from offset 0, whatever the stream's real packet size).
fn fix_crcs(b: &mut [u8]) {
    for p in b.chunks_exact_mut(188) {
        if p[0] != 0x47 || p[1] & 0x40 == 0 {
            continue;
        }
        let afc = (p[3] >> 4) & 3;
        let mut o = 4;
        if afc & 2 != 0 {
            o += 1 + p[4] as usize;
        }
        if afc & 1 == 0 || o >= 188 {
            continue;
        }
        let at = o + 1 + p[o] as usize;
        if at + 3 > 188 {
            continue;
        }
        let len = 3 + ((((p[at + 1] & 0x0F) as usize) << 8) | p[at + 2] as usize);
        if len < 8 || at + len > 188 {
            continue;
        }
        let crc = crc32_mpeg(&p[at..at + len - 4]);
        p[at + len - 4..at + len].copy_from_slice(&crc.to_be_bytes());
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
    let mut bytes = data[2..].to_vec();
    if data[0] & 2 != 0 {
        fix_crcs(&mut bytes);
    }
    let src = Mem {
        data: bytes,
        forward,
        end: 0,
    };
    // A small limit so the oversized-PES path runs often.
    let opts = Options {
        max_packet_bytes: if pick & 0x80 != 0 { 4096 } else { 1 << 20 },
        max_buffered_bytes: if pick & 0x40 != 0 { 64 << 10 } else { 64 << 20 },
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
        (pick as i64 * 9000, SeekMode::Forward, Some(track)),
        (pick as i64 * 3000, SeekMode::Backward, None),
        (-(pick as i64) * 90000, SeekMode::Backward, Some(track)),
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
