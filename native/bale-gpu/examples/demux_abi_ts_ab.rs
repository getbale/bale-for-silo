//! The TS research A/B (`demux_ts_ab`) through the bale_demux C ABI instead of the demux_ts module: same
//! commands, same JSON on stdout, so the research compare script runs against the shared layer as the wrapper
//! sees it (track/format structs, packets copied into caller memory, seek through `bale_demux_seek`).
//!
//! cargo run --release --example demux_abi_ts_ab -- packets <file> [--forward]
//! cargo run --release --example demux_abi_ts_ab -- streams <file> [--forward]
//! cargo run --release --example demux_abi_ts_ab -- seek <file> <sec> <n> [--key] [--forward]
//!
//! Differences from `demux_ts_ab` output: streams carry no "id" (PID) or "stream_type" (the ABI has neither), and
//! H.264/HEVC width/height come from bale_codecpar on the parameter sets.
use bale_gpu::demux::ffi::*;
use std::ffi::{CStr, c_void};
use std::fmt::Write as _;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::ptr;

const NOPTS: i64 = i64::MIN;

struct Src {
    file: File,
    at: u64,
    forward: bool,
}

unsafe extern "C" fn read_at(o: *mut c_void, off: u64, buf: *mut u8, size: u64) -> i64 {
    // SAFETY: o is our Src; buf holds size bytes (ABI contract).
    let s = unsafe { &mut *(o as *mut Src) };
    if s.forward && off < s.at {
        eprintln!("backward read on a forward-only source");
        return -1;
    }
    // SAFETY: as above.
    let buf = unsafe { std::slice::from_raw_parts_mut(buf, size as usize) };
    if off != s.at && s.file.seek(SeekFrom::Start(off)).is_err() {
        return -1;
    }
    let mut done = 0;
    while done < buf.len() {
        match s.file.read(&mut buf[done..]) {
            Ok(0) => break,
            Ok(n) => done += n,
            Err(_) => return -1,
        }
    }
    s.at = off + done as u64;
    done as i64
}

unsafe extern "C" fn alloc(_: *mut c_void, size: u64, token: *mut *mut c_void) -> *mut u8 {
    let raw = Box::into_raw(Box::new(vec![0u8; size as usize + 64].into_boxed_slice()));
    // SAFETY: token writable; raw is live.
    unsafe {
        *token = raw as *mut c_void;
        (*raw).as_mut_ptr()
    }
}

unsafe extern "C" fn release(_: *mut c_void, token: *mut c_void) {
    // SAFETY: a Box made by alloc.
    drop(unsafe { Box::from_raw(token as *mut Box<[u8]>) });
}

fn crc32(data: &[u8]) -> u32 {
    let mut c = !0u32;
    for &b in data {
        c ^= b as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 {
                0xEDB88320 ^ (c >> 1)
            } else {
                c >> 1
            };
        }
    }
    !c
}

fn tsj(v: i64) -> String {
    if v == NOPTS {
        "null".into()
    } else {
        v.to_string()
    }
}

fn t6(v: i64, den: f64) -> String {
    if v == NOPTS {
        "null".into()
    } else {
        format!("\"{:.6}\"", v as f64 / den)
    }
}

struct D {
    h: *mut c_void,
    _src: Box<Src>,
}

fn open(path: &str, forward: bool) -> D {
    let file = File::open(path).unwrap_or_else(|e| {
        eprintln!("open failed: {e}");
        std::process::exit(2)
    });
    let size = file.metadata().map(|m| m.len()).unwrap_or(0);
    let mut src = Box::new(Src {
        file,
        at: 0,
        forward,
    });
    let io = BaleDemuxIo {
        struct_size: IO_SIZE_1,
        flags: if forward { 0 } else { IO_SEEKABLE },
        size: if forward { UNKNOWN_SIZE } else { size },
        opaque: &mut *src as *mut Src as *mut c_void,
        read_at: Some(read_at),
        aborted: None,
        reserved: [0; 4],
    };
    let al = BaleDemuxAlloc {
        opaque: ptr::null_mut(),
        alloc: Some(alloc),
        release: Some(release),
    };
    let mut h = ptr::null_mut();
    // SAFETY: valid structs; src outlives the handle (it is kept in D).
    let r = unsafe { bale_demux_open(&io, &al, ptr::null(), FORMAT_MPEGTS, &mut h) };
    if r != OK {
        eprintln!("demux open failed: {r}");
        std::process::exit(3);
    }
    D { h, _src: src }
}

impl D {
    fn format(&self) -> BaleDemuxFormat {
        // SAFETY: plain C struct; live handle.
        unsafe {
            let mut f: BaleDemuxFormat = std::mem::zeroed();
            f.struct_size = FORMAT_SIZE_1;
            assert_eq!(bale_demux_format(self.h, &mut f), OK);
            f
        }
    }
    fn track(&self, i: u32) -> BaleDemuxTrack {
        // SAFETY: plain C struct; live handle.
        unsafe {
            let mut t: BaleDemuxTrack = std::mem::zeroed();
            t.struct_size = TRACK_SIZE_1;
            assert_eq!(bale_demux_track(self.h, i, &mut t), OK);
            t
        }
    }
    /// One packet as JSON; None at EOF; Err(code) on an error.
    fn packet(&mut self, out: &mut String) -> Result<bool, i32> {
        // SAFETY: plain C struct; live handle; packet memory is ours after the call.
        unsafe {
            let mut p: BaleDemuxPacket = std::mem::zeroed();
            p.struct_size = PACKET_SIZE_1;
            match bale_demux_read_packet(self.h, &mut p) {
                OK => {}
                EOF => return Ok(false),
                e => return Err(e),
            }
            let data: &[u8] = if p.size == 0 {
                &[]
            } else {
                std::slice::from_raw_parts(p.data, p.size as usize)
            };
            let _ = writeln!(
                out,
                "{{\"stream_index\":{},\"pts\":{},\"dts\":{},\"duration\":{},\"size\":{},\"pos\":{},\"flags\":\"{}{}\",\"data_hash\":\"CRC32:{:08x}\"}}",
                p.track,
                tsj(p.pts),
                tsj(p.dts),
                p.duration,
                p.size,
                if p.pos < 0 {
                    "null".to_string()
                } else {
                    p.pos.to_string()
                },
                if p.flags & 1 != 0 { "K_" } else { "__" },
                if p.flags & 2 != 0 { "C" } else { "_" },
                crc32(data)
            );
            if !p.buffer.is_null() {
                release(ptr::null_mut(), p.buffer);
            }
            Ok(true)
        }
    }
    fn stats(&self, what: &str) {
        // SAFETY: plain C struct; live handle.
        let s = unsafe {
            let mut s: BaleDemuxStats = std::mem::zeroed();
            s.struct_size = STATS_SIZE_1;
            assert_eq!(bale_demux_stats(self.h, &mut s), OK);
            s
        };
        eprintln!(
            "iostats {what}: calls={} bytes={} seeks={} resyncs={} dropped={}",
            s.read_calls, s.read_bytes, s.seeks, s.resyncs, s.dropped
        );
    }
}

impl Drop for D {
    fn drop(&mut self) {
        // SAFETY: live handle, destroyed once.
        unsafe { bale_demux_destroy(self.h) };
    }
}

fn streams_json(d: &D) -> String {
    let f = d.format();
    let mut o = String::from("{\"streams\":[");
    for i in 0..f.nb_tracks {
        let t = d.track(i);
        if i > 0 {
            o.push(',');
        }
        // SAFETY: static NUL-terminated name.
        let name = unsafe { CStr::from_ptr(t.codec_name) }.to_string_lossy();
        let kind = ["video", "audio", "data", "subtitle", "attachment"][t.kind as usize];
        let _ = write!(
            o,
            "{{\"index\":{},\"codec_type\":\"{}\",\"codec_name\":\"{}\",\"time_base\":\"{}/{}\",\"start_pts\":{},\"start_time\":{}",
            t.index,
            kind,
            name,
            t.time_base_num,
            t.time_base_den,
            tsj(t.start_time),
            t6(
                t.start_time,
                t.time_base_den as f64 / t.time_base_num as f64
            )
        );
        if t.width > 0 {
            let _ = write!(o, ",\"width\":{},\"height\":{}", t.width, t.height);
        }
        if t.kind == 1 {
            let _ = write!(
                o,
                ",\"sample_rate\":\"{}\",\"channels\":{}",
                t.sample_rate, t.channels
            );
        }
        if t.extradata_size > 0 {
            // SAFETY: owned by the handle.
            let x = unsafe { std::slice::from_raw_parts(t.extradata, t.extradata_size as usize) };
            let _ = write!(
                o,
                ",\"extradata_size\":{},\"extradata_hash\":\"CRC32:{:08x}\"",
                x.len(),
                crc32(x)
            );
        }
        if t.duration != NOPTS {
            let _ = write!(o, ",\"duration_ts\":{}", t.duration);
        }
        let dd = t.disposition;
        let _ = write!(
            o,
            ",\"disposition\":{{\"hearing_impaired\":{},\"visual_impaired\":{},\"clean_effects\":{}}}",
            u8::from(dd & 0x80 != 0),
            u8::from(dd & 0x100 != 0),
            u8::from(dd & 0x200 != 0)
        );
        let lang: String = t
            .language
            .iter()
            .take_while(|&&c| c != 0)
            .map(|&c| c as u8 as char)
            .collect();
        if !lang.is_empty() {
            let _ = write!(o, ",\"tags\":{{\"language\":\"{lang}\"}}");
        }
        o.push('}');
    }
    let _ = write!(
        o,
        "],\"format\":{{\"format_name\":\"mpegts\",\"start_time\":{},\"duration\":{}}}}}",
        t6(f.start_time, 1e6),
        t6(f.duration, 1e6)
    );
    o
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
        eprintln!("usage: demux_abi_ts_ab packets|streams|seek <file> [sec n] [--key] [--forward]");
        std::process::exit(1);
    }
    let path = &args[2];
    match args[1].as_str() {
        "packets" => {
            let mut d = open(path, forward);
            d.stats("open");
            let mut out = String::with_capacity(64 << 20);
            let mut n = 0u64;
            loop {
                match d.packet(&mut out) {
                    Ok(true) => n += 1,
                    Ok(false) => break,
                    Err(e) => {
                        eprintln!("read error after {n} packets: {e}");
                        if e == -6 || e == E_DATA {
                            continue;
                        }
                        break;
                    }
                }
            }
            print!("{out}");
            d.stats("end");
        }
        "seek" => {
            let sec: f64 = args[3].parse().expect("seconds");
            let count: usize = args[4].parse().expect("packet count");
            let mut d = open(path, forward);
            let f = d.format();
            let track = (0..f.nb_tracks)
                .find(|&i| d.track(i).kind == 0)
                .unwrap_or(0);
            let start = d.track(track).start_time;
            let target = start + (sec * 90000.0).round() as i64;
            // SAFETY: live handle.
            let r = unsafe {
                bale_demux_seek(
                    d.h,
                    track as i32,
                    i64::MIN,
                    target,
                    target,
                    if key { 0 } else { SEEK_ANY },
                )
            };
            if r != OK {
                eprintln!("seek failed: {r}");
                std::process::exit(4);
            }
            let mut out = String::new();
            for _ in 0..count {
                if !matches!(d.packet(&mut out), Ok(true)) {
                    break;
                }
            }
            print!("{out}");
            d.stats("seek");
        }
        "streams" => {
            let d = open(path, forward);
            println!("{}", streams_json(&d));
            d.stats("streams");
        }
        _ => {
            eprintln!("unknown command");
            std::process::exit(1);
        }
    }
}
