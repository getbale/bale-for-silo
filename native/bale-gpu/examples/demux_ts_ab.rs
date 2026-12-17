//! Prints what the MPEG-TS demuxer (`src/demux_ts`, crate-private until the shared demux layer
//! registers it, so it is compiled in here by path) produces, in ffprobe's terms, for the A/B
//! against ffprobe. Same commands and output as the TS research prototype's tool, so its compare
//! scripts run unchanged:
//!
//! cargo run --release --example demux_ts_ab -- packets <file> [--forward]
//! cargo run --release --example demux_ts_ab -- streams <file> [--forward]
//! cargo run --release --example demux_ts_ab -- seek <file> <sec> <n> [--key] [--forward]
//!
//! `packets`: one JSON object per packet (stream, pts, dts, duration, size, pos, flags, CRC32 of
//! the data); IO counters and the heap allocations made after the first 1,000 packets on stderr.
//! `streams`: streams and format as one JSON object. `seek`: seeks the first video track (else the
//! first) to its start + sec, FFmpeg-like or keyframe-exact (`--key`), prints n packets and the
//! bytes and 1 MiB blocks read. `--forward` reads through a forward-only source of unknown size.

#[path = "../src/demux_ts/mod.rs"]
mod demux_ts;

use demux_ts::{Kind, NOPTS, Packet, SeekMode, Source, Track, TsDemuxer};
use std::alloc::{GlobalAlloc, Layout, System};
use std::collections::HashSet;
use std::fmt::Write as _;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::sync::atomic::{AtomicU64, Ordering};

/// Counts allocation calls, to check the per-packet path allocates nothing in steady state.
struct Counting;

static ALLOCS: AtomicU64 = AtomicU64::new(0);

// SAFETY: forwards every call unchanged to the system allocator; the counter never allocates.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCS.fetch_add(1, Ordering::Relaxed);
        // SAFETY: forwards alloc unchanged to System; the caller of GlobalAlloc::alloc upholds its contract.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: forwards dealloc unchanged to System, which made the allocation; the caller passes its pointer and
        // Layout.
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        ALLOCS.fetch_add(1, Ordering::Relaxed);
        // SAFETY: forwards realloc unchanged to System, which made the allocation; the caller upholds the realloc
        // contract.
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

struct FileSource {
    file: File,
    size: u64,
    at: u64,
    forward_only: bool,
    blocks: HashSet<u64>,
}

impl Source for FileSource {
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> io::Result<usize> {
        if self.forward_only && offset < self.at {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "backward read on a forward-only source",
            ));
        }
        if offset != self.at {
            self.file.seek(SeekFrom::Start(offset))?;
        }
        let mut done = 0;
        while done < buf.len() {
            let n = self.file.read(&mut buf[done..])?;
            if n == 0 {
                break;
            }
            done += n;
        }
        if done > 0 {
            for b in offset >> 20..=(offset + done as u64 - 1) >> 20 {
                self.blocks.insert(b);
            }
        }
        self.at = offset + done as u64;
        Ok(done)
    }

    fn size(&self) -> Option<u64> {
        (!self.forward_only).then_some(self.size)
    }

    fn seekable(&self) -> bool {
        !self.forward_only
    }
}

fn crc32(data: &[u8]) -> u32 {
    static TABLE: std::sync::OnceLock<[u32; 256]> = std::sync::OnceLock::new();
    let t = TABLE.get_or_init(|| {
        let mut t = [0u32; 256];
        for (i, e) in t.iter_mut().enumerate() {
            let mut c = i as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 {
                    0xEDB88320 ^ (c >> 1)
                } else {
                    c >> 1
                };
            }
            *e = c;
        }
        t
    });
    let mut c = !0u32;
    for &b in data {
        c = t[((c ^ b as u32) & 0xFF) as usize] ^ (c >> 8);
    }
    !c
}

fn json_str(s: &str) -> String {
    let mut o = String::from("\"");
    for ch in s.chars() {
        match ch {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            c if (c as u32) < 0x20 => {
                let _ = write!(o, "\\u{:04x}", c as u32);
            }
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

fn tsj(v: i64) -> String {
    if v == NOPTS {
        "null".into()
    } else {
        v.to_string()
    }
}

fn t6(v: i64) -> String {
    if v == NOPTS {
        "null".into()
    } else {
        format!("\"{:.6}\"", v as f64 / 90000.0)
    }
}

fn packet_json(p: &Packet<'_>, out: &mut String) {
    let _ = writeln!(
        out,
        "{{\"stream_index\":{},\"pts\":{},\"dts\":{},\"duration\":{},\"size\":{},\"pos\":{},\"flags\":\"{}{}\",\"data_hash\":\"CRC32:{:08x}\"}}",
        p.track,
        tsj(p.pts),
        tsj(p.dts),
        p.duration,
        p.data.len(),
        if p.pos < 0 {
            "null".to_string()
        } else {
            p.pos.to_string()
        },
        if p.key { "K_" } else { "__" },
        if p.corrupt { "C" } else { "_" },
        crc32(p.data)
    );
}

fn kind_name(k: Kind) -> &'static str {
    match k {
        Kind::Video => "video",
        Kind::Audio => "audio",
        Kind::Data => "data",
        Kind::Subtitle => "subtitle",
    }
}

fn streams_json(d: &TsDemuxer<FileSource>) -> String {
    let mut o = String::from("{\"streams\":[");
    for (i, s) in d.tracks().iter().enumerate() {
        let s: &Track = s;
        if i > 0 {
            o.push(',');
        }
        let _ = write!(
            o,
            "{{\"index\":{},\"id\":\"0x{:x}\",\"stream_type\":{},\"codec_type\":\"{}\",\"codec_name\":\"{}\",\"time_base\":\"1/90000\",\"start_pts\":{},\"start_time\":{}",
            s.index,
            s.pid,
            s.stream_type,
            kind_name(s.kind()),
            s.codec.name(),
            tsj(s.start_time),
            t6(s.start_time)
        );
        if (s.codec.is_video() || s.codec == demux_ts::Codec::Pgs) && s.width > 0 {
            let _ = write!(o, ",\"width\":{},\"height\":{}", s.width, s.height);
        }
        if s.kind() == Kind::Audio {
            let _ = write!(
                o,
                ",\"sample_rate\":\"{}\",\"channels\":{}",
                s.sample_rate, s.channels
            );
        }
        if let Some(x) = &s.extradata {
            let _ = write!(
                o,
                ",\"extradata_size\":{},\"extradata_hash\":\"CRC32:{:08x}\"",
                x.len(),
                crc32(x)
            );
        }
        if s.duration != NOPTS {
            let _ = write!(o, ",\"duration_ts\":{}", s.duration);
        }
        let d = s.disposition;
        let _ = write!(
            o,
            ",\"disposition\":{{\"hearing_impaired\":{},\"visual_impaired\":{},\"clean_effects\":{}}}",
            u8::from(d & 0x80 != 0),
            u8::from(d & 0x100 != 0),
            u8::from(d & 0x200 != 0)
        );
        if let Some(l) = &s.language {
            let _ = write!(o, ",\"tags\":{{\"language\":{}}}", json_str(l));
        }
        o.push('}');
    }
    let f = d.format();
    let _ = write!(
        o,
        "],\"format\":{{\"format_name\":\"mpegts\",\"packet_size\":{},\"start_time\":{},\"duration\":{}}}}}",
        f.packet_size,
        t6(f.start_time),
        t6(f.duration)
    );
    o
}

fn open(path: &str, forward: bool) -> TsDemuxer<FileSource> {
    let file = File::open(path).unwrap_or_else(|e| {
        eprintln!("open failed: {e}");
        std::process::exit(2)
    });
    let size = file.metadata().map(|m| m.len()).unwrap_or(0);
    let src = FileSource {
        file,
        size,
        at: 0,
        forward_only: forward,
        blocks: HashSet::new(),
    };
    TsDemuxer::open(src, Default::default()).unwrap_or_else(|e| {
        eprintln!("demux open failed: {e}");
        std::process::exit(3)
    })
}

fn stats(d: &TsDemuxer<FileSource>, what: &str) {
    let s = d.stats();
    eprintln!(
        "iostats {what}: calls={} bytes={} seeks={} probe_bytes={} resyncs={}",
        s.read_calls, s.read_bytes, s.seeks, s.probe_bytes, s.resyncs
    );
}

fn main() {
    let mut args: Vec<String> = std::env::args().collect();
    let mut flag = |name: &str| {
        if let Some(i) = args.iter().position(|a| a == name) {
            args.remove(i);
            true
        } else {
            false
        }
    };
    let forward = flag("--forward");
    let key = flag("--key");
    if args.len() < 3 {
        eprintln!("usage: demux_ts_ab packets|streams|seek <file> [sec n] [--key] [--forward]");
        std::process::exit(1);
    }
    let path = &args[2];
    match args[1].as_str() {
        "packets" => {
            let mut d = open(path, forward);
            stats(&d, "open");
            let mut out = String::with_capacity(64 << 20);
            let mut n = 0u64;
            // Heap allocations inside read_packet after the first 1,000 packets (formatting the
            // output allocates; it is not counted).
            let mut allocs = 0u64;
            loop {
                let before = ALLOCS.load(Ordering::Relaxed);
                let r = d.read_packet();
                if n >= 1000 {
                    allocs += ALLOCS.load(Ordering::Relaxed) - before;
                }
                match r {
                    Ok(Some(p)) => {
                        packet_json(&p, &mut out);
                        n += 1;
                    }
                    Ok(None) => break,
                    Err(e) => {
                        eprintln!("read error after {n} packets: {e}");
                        if matches!(e, demux_ts::Error::Limit) {
                            continue;
                        }
                        break;
                    }
                }
            }
            print!("{out}");
            stats(&d, "end");
            if n > 1000 {
                eprintln!(
                    "allocs in read_packet after 1000 packets: {allocs} over {} packets",
                    n - 1000
                );
            }
        }
        "seek" => {
            let sec: f64 = args[3].parse().expect("seconds");
            let count: usize = args[4].parse().expect("packet count");
            let mut d = open(path, forward);
            let track = d
                .tracks()
                .iter()
                .position(|t| t.codec.is_video())
                .unwrap_or(0);
            let start = d.tracks()[track].start_time;
            let target = start + (sec * 90000.0).round() as i64;
            let before = d.stats();
            d.source_mut().blocks.clear();
            // --key: av_seek_frame(BACKWARD); otherwise forward (the wrapper's forward seek).
            let mode = if key {
                SeekMode::Backward
            } else {
                SeekMode::Forward
            };
            if let Err(e) = d.seek(Some(track), target, mode) {
                eprintln!("seek failed: {e}");
                std::process::exit(4);
            }
            let mut out = String::new();
            for _ in 0..count {
                match d.read_packet() {
                    Ok(Some(p)) => packet_json(&p, &mut out),
                    _ => break,
                }
            }
            print!("{out}");
            let after = d.stats();
            eprintln!(
                "seekstats target={target} bytes={} calls={} seeks={} blocks={}",
                after.read_bytes - before.read_bytes,
                after.read_calls - before.read_calls,
                after.seeks - before.seeks,
                d.source().blocks.len()
            );
        }
        "streams" => {
            let d = open(path, forward);
            println!("{}", streams_json(&d));
            stats(&d, "streams");
            eprintln!("blocks open: {}", d.source().blocks.len());
        }
        _ => {
            eprintln!("unknown command");
            std::process::exit(1);
        }
    }
}
