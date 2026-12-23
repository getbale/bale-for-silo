//! demux_ab: prints what bale_demux produces, in ffprobe's terms, for an A/B against ffprobe dumps. Drives the
//! C ABI exactly as the wrapper will (callbacks, caller allocator).
//!   demux_ab packets <file>            one JSON object per packet; IO statistics on stderr
//!   demux_ab streams <file>            streams, format and chapters as one JSON object
//!   demux_ab seek <file> <sec> <n>     av_seek_frame(default stream, BACKWARD), then n packets
//!   demux_ab seek3 <file> <track> <min> <ts> <max> <n>
//!                                      bale_demux_seek(track, min, ts, max, 0) in that track's ticks ("min"/"max"
//!                                      for INT64_MIN/INT64_MAX), then n packets: the wrapper's call shape
//!   demux_ab audio <files...>          bale_demux_audio_params of every audio track, one tab-separated line each: file,
//!                                      stream, codec, profile, rate, channels, mask, raw bits, coded bits, bit rate,
//!                                      frame size; "-" = unknown
//!   add --any to seek with BALE_DEMUX_SEEK_ANY (AVSEEK_FLAG_ANY)
//!   add --forward to read through a forward-only source (no backward reads, unknown size)
use bale_gpu::codecpar::{BaleContainerVideo, BaleVideoParams};
use bale_gpu::demux::audio_params::*;
use bale_gpu::demux::ffi::*;
use std::ffi::{CStr, c_char, c_void};
use std::fmt::Write as _;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::ptr;

struct Src {
    file: File,
    at: u64,
    forward: bool,
    backward_refused: bool,
}

unsafe extern "C" fn read_at(opaque: *mut c_void, offset: u64, buf: *mut u8, size: u64) -> i64 {
    // SAFETY: opaque is the Src this program passed; buf has size bytes (the ABI contract).
    let s = unsafe { &mut *(opaque as *mut Src) };
    // SAFETY: the demuxer calls read_at with a `buf` of `size` writable bytes it owns for this call (the bale_demux I/O
    // contract), and no other reference to it exists meanwhile.
    let buf = unsafe { std::slice::from_raw_parts_mut(buf, size as usize) };
    if s.forward {
        if offset < s.at {
            s.backward_refused = true;
            return -1;
        }
        // Forward gap: read and drop, as an IInputStream would.
        let mut gap = offset - s.at;
        let mut sink = [0u8; 65536];
        while gap > 0 {
            let n = s
                .file
                .read(&mut sink[..gap.min(65536) as usize])
                .unwrap_or(0);
            if n == 0 {
                return 0;
            }
            gap -= n as u64;
            s.at += n as u64;
        }
    } else if offset != s.at && s.file.seek(SeekFrom::Start(offset)).is_err() {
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
    s.at = offset + done as u64;
    done as i64
}

unsafe extern "C" fn alloc(_: *mut c_void, size: u64, token: *mut *mut c_void) -> *mut u8 {
    let b: Box<[u8]> = vec![0u8; size as usize + 64].into_boxed_slice();
    let raw = Box::into_raw(Box::new(b));
    // SAFETY: token is writable (the ABI contract); raw is a live Box.
    unsafe {
        *token = raw as *mut c_void;
        (*raw).as_mut_ptr()
    }
}

unsafe extern "C" fn release(_: *mut c_void, token: *mut c_void) {
    // SAFETY: the token is a Box made by alloc above.
    drop(unsafe { Box::from_raw(token as *mut Box<[u8]>) });
}

fn crc32(data: &[u8]) -> u32 {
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

fn cstr(p: *const c_char) -> Option<String> {
    // SAFETY: non-null pointers from the handle are NUL-terminated strings it owns.
    (!p.is_null()).then(|| unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned())
}

struct Demux {
    h: *mut c_void,
    src: Box<Src>,
}

impl Demux {
    fn open(path: &str, forward: bool) -> Self {
        let file = File::open(path).unwrap_or_else(|e| {
            eprintln!("open failed: {e}");
            std::process::exit(2)
        });
        let size = file.metadata().map(|m| m.len()).unwrap_or(0);
        let mut src = Box::new(Src {
            file,
            at: 0,
            forward,
            backward_refused: false,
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
        // Every value is compared with FFmpeg's.
        let config = BaleDemuxConfig {
            struct_size: CONFIG_SIZE_1,
            flags: CFG_WHOLE_PROBE,
            ..Default::default()
        };
        let mut h = ptr::null_mut();
        // SAFETY: valid structs and callbacks; src outlives the handle (dropped after destroy).
        let r =
            unsafe { bale_demux_open(&io, &al, &config, FORMAT_MATROSKA | FORMAT_MPEGTS, &mut h) };
        if r != OK {
            eprintln!("demux open failed: {r}");
            std::process::exit(3);
        }
        Self { h, src }
    }

    fn stats(&self, what: &str) {
        let mut s = BaleDemuxStats {
            struct_size: STATS_SIZE_1,
            ..Default::default()
        };
        // SAFETY: live handle, valid out.
        unsafe { bale_demux_stats(self.h, &mut s) };
        eprintln!(
            "iostats {what}: calls={} bytes={} seeks={} direct_bytes={} resyncs={} dropped={}",
            s.read_calls, s.read_bytes, s.seeks, s.direct_bytes, s.resyncs, s.dropped
        );
        if self.src.backward_refused {
            eprintln!("error: backward read refused");
        }
    }

    fn format(&self) -> BaleDemuxFormat {
        // SAFETY: zeroed is a valid bit pattern for these plain C structs (null pointers, zero numbers).
        let mut f: BaleDemuxFormat = unsafe { std::mem::zeroed() };
        f.struct_size = FORMAT_SIZE_1;
        // SAFETY: live handle, valid out.
        unsafe { bale_demux_format(self.h, &mut f) };
        f
    }

    fn track(&self, i: u32) -> BaleDemuxTrack {
        // SAFETY: as above.
        let mut t: BaleDemuxTrack = unsafe { std::mem::zeroed() };
        t.struct_size = TRACK_SIZE_1;
        // SAFETY: live handle, valid out.
        unsafe { bale_demux_track(self.h, i, &mut t) };
        t
    }

    /// Next packet as JSON (data freed here); None at EOF, Err(code) on an error.
    fn next(&self) -> Result<Option<String>, i32> {
        // SAFETY: as above.
        let mut p: BaleDemuxPacket = unsafe { std::mem::zeroed() };
        p.struct_size = PACKET_SIZE_1;
        // SAFETY: live handle, valid out.
        let r = unsafe { bale_demux_read_packet(self.h, &mut p) };
        match r {
            OK => {}
            EOF => return Ok(None),
            e => return Err(e),
        }
        let data: &[u8] = if p.size == 0 {
            &[]
        } else {
            // SAFETY: data/size from the handle; memory owned by us via the token.
            unsafe { std::slice::from_raw_parts(p.data, p.size as usize) }
        };
        let ts = |v: i64| {
            if v == i64::MIN {
                "null".to_string()
            } else {
                v.to_string()
            }
        };
        let mut s = format!(
            "{{\"stream_index\":{},\"pts\":{},\"dts\":{},\"duration\":{},\"size\":{},\"pos\":{},\"flags\":\"{}\",\"data_hash\":\"CRC32:{:08x}\"",
            p.track,
            ts(p.pts),
            ts(p.dts),
            p.duration,
            p.size,
            p.pos,
            if p.flags & 1 != 0 { "K__" } else { "___" },
            crc32(data)
        );
        if p.skip_samples > 0 || p.discard_padding > 0 {
            let _ = write!(
                s,
                ",\"skip_samples\":{},\"discard_padding\":{}",
                p.skip_samples, p.discard_padding
            );
        }
        if !p.block_additional.is_null() {
            let _ = write!(s, ",\"additions\":1,\"block_add_id\":{}", p.block_add_id);
        }
        s.push('}');
        if !p.buffer.is_null() {
            // SAFETY: the token came from our allocator and is ours now.
            unsafe { release(ptr::null_mut(), p.buffer) };
        }
        Ok(Some(s))
    }
}

impl Drop for Demux {
    fn drop(&mut self) {
        // SAFETY: live handle, destroyed once.
        unsafe { bale_demux_destroy(self.h) };
    }
}

fn streams(d: &Demux) -> String {
    let f = d.format();
    let mut o = String::from("{\"streams\":[");
    for i in 0..f.nb_tracks {
        let t = d.track(i);
        if i > 0 {
            o.push(',');
        }
        let kind = ["video", "audio", "data", "subtitle", "attachment"]
            .get(t.kind as usize)
            .copied()
            .unwrap_or("data");
        let _ = write!(o, "{{\"index\":{},\"codec_type\":\"{}\"", t.index, kind);
        if t.kind != 4 {
            let _ = write!(
                o,
                ",\"codec_name\":{},\"time_base\":\"{}/{}\"",
                json_str(&cstr(t.codec_name).unwrap_or_default()),
                t.time_base_num,
                t.time_base_den
            );
        }
        if t.width > 0 {
            let _ = write!(o, ",\"width\":{},\"height\":{}", t.width, t.height);
        }
        if t.kind == 1 {
            let _ = write!(
                o,
                ",\"sample_rate\":\"{}\",\"channels\":{},\"initial_padding\":{}",
                t.sample_rate, t.channels, t.initial_padding
            );
        }
        let ex: Vec<u8> = if t.kind == 4 || t.flags & 1 != 0 {
            let mut v = vec![0u8; t.attachment_size as usize];
            // SAFETY: live handle, buffer of the given size.
            let n =
                unsafe { bale_demux_read_attachment(d.h, i, 0, v.as_mut_ptr(), v.len() as u64) };
            v.truncate(n.max(0) as usize);
            v
        } else if t.extradata_size > 0 {
            // SAFETY: extradata owned by the handle.
            unsafe { std::slice::from_raw_parts(t.extradata, t.extradata_size as usize) }.to_vec()
        } else {
            Vec::new()
        };
        if !ex.is_empty() {
            let _ = write!(
                o,
                ",\"extradata_size\":{},\"extradata_hash\":\"CRC32:{:08x}\"",
                ex.len(),
                crc32(&ex)
            );
        }
        if t.start_time != i64::MIN {
            let s = t.start_time as f64 * t.time_base_num as f64 / t.time_base_den as f64;
            let _ = write!(o, ",\"start_time\":\"{s:.6}\"");
        }
        // ffprobe's integer fields (time base ticks), absent for N/A as ffprobe omits them.
        if t.start_time != i64::MIN {
            let _ = write!(o, ",\"start_pts\":{}", t.start_time);
        }
        if t.duration != i64::MIN {
            let _ = write!(o, ",\"duration_ts\":{}", t.duration);
        }
        let dsp = t.disposition;
        let _ = write!(
            o,
            ",\"disposition\":{{\"default\":{},\"forced\":{},\"hearing_impaired\":{},\"visual_impaired\":{},\"original\":{},\"comment\":{},\"attached_pic\":{}}}",
            dsp & 1,
            (dsp >> 6) & 1,
            (dsp >> 7) & 1,
            (dsp >> 8) & 1,
            (dsp >> 2) & 1,
            (dsp >> 3) & 1,
            (dsp >> 10) & 1
        );
        let mut tags = Vec::new();
        let lang: Vec<u8> = t
            .language
            .iter()
            .map(|&c| c as u8)
            .take_while(|&c| c != 0)
            .collect();
        if !lang.is_empty() {
            tags.push(format!(
                "\"language\":{}",
                json_str(&String::from_utf8_lossy(&lang))
            ));
        }
        if let Some(n) = cstr(t.title) {
            tags.push(format!("\"title\":{}", json_str(&n)));
        }
        if let Some(n) = cstr(t.file_name) {
            tags.push(format!("\"filename\":{}", json_str(&n)));
        }
        if let Some(n) = cstr(t.mime_type) {
            tags.push(format!("\"mimetype\":{}", json_str(&n)));
        }
        let _ = write!(o, ",\"tags\":{{{}}}}}", tags.join(","));
    }
    o.push_str("],\"format\":{");
    let us = |v: i64| {
        if v == i64::MIN {
            "null".to_string()
        } else {
            format!("\"{:.6}\"", v as f64 / 1e6)
        }
    };
    let _ = write!(
        o,
        "\"format_name\":{},\"nb_streams\":{},\"start_time\":{},\"duration\":{}",
        json_str(&cstr(f.name).unwrap_or_default()),
        f.nb_tracks,
        us(f.start_time),
        us(f.duration)
    );
    if let Some(t) = cstr(f.title) {
        let _ = write!(o, ",\"tags\":{{\"title\":{}}}", json_str(&t));
    }
    o.push_str("},\"chapters\":[");
    for i in 0..f.nb_chapters {
        // SAFETY: as above.
        let mut c: BaleDemuxChapter = unsafe { std::mem::zeroed() };
        c.struct_size = CHAPTER_SIZE_1;
        // SAFETY: live handle, valid out.
        unsafe { bale_demux_chapter(d.h, i, &mut c) };
        if i > 0 {
            o.push(',');
        }
        let _ = write!(
            o,
            "{{\"id\":{},\"start\":{},\"end\":{},\"title\":{}}}",
            c.uid,
            c.start_ns,
            if c.end_ns == i64::MIN {
                "null".into()
            } else {
                c.end_ns.to_string()
            },
            cstr(c.title).map_or("null".into(), |s| json_str(&s))
        );
    }
    o.push_str("]}");
    o
}

fn video_params(d: &Demux) {
    let f = d.format();
    for i in 0..f.nb_tracks {
        let t = d.track(i);
        if t.kind != 0 || t.flags & 1 != 0 {
            continue;
        }
        let mut c = BaleContainerVideo::default();
        let mut p = BaleVideoParams {
            struct_size: bale_gpu::codecpar::PARAMS_SIZE_1,
            ..Default::default()
        };
        // SAFETY: live handle, valid outs.
        let (rc, rp) = unsafe {
            (
                bale_demux_container_video(d.h, i, &mut c),
                bale_demux_video_params(d.h, i, &mut p),
            )
        };
        eprintln!(
            "video_params track {i}: container={rc} params={rp} {}x{} profile={} level={} dpb={} reorder={} dovi={}",
            p.width, p.height, p.profile, p.level, p.dpb_size, p.reorder_frames, c.dovi_record_size
        );
    }
}

fn audio_params(path: &str) {
    let d = Demux::open(path, false);
    for i in 0..d.format().nb_tracks {
        let t = d.track(i);
        if t.kind != 1 {
            continue;
        }
        let mut p = BaleDemuxAudioParams {
            struct_size: AUDIO_PARAMS_SIZE_1,
            ..Default::default()
        };
        // SAFETY: live handle; p is ours.
        let r = unsafe { bale_demux_audio_params(d.h, i, &mut p) };
        assert_eq!(r, OK);
        let val = |bit: u32, v: String| if p.valid & bit != 0 { v } else { "-".into() };
        println!(
            "{path}\t{i}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            cstr(t.codec_name).unwrap_or_default(),
            val(AP_PROFILE, p.profile.to_string()),
            val(AP_SAMPLE_RATE, p.sample_rate.to_string()),
            val(AP_CHANNELS, p.channels.to_string()),
            val(AP_CHANNEL_MASK, format!("{:x}", p.channel_mask)),
            val(AP_BITS_PER_RAW_SAMPLE, p.bits_per_raw_sample.to_string()),
            val(
                AP_BITS_PER_CODED_SAMPLE,
                p.bits_per_coded_sample.to_string()
            ),
            val(AP_BIT_RATE, p.bit_rate.to_string()),
            val(AP_FRAME_SIZE, p.frame_size.to_string()),
        );
    }
}

fn main() {
    let mut args: Vec<String> = std::env::args().collect();
    let forward = if let Some(i) = args.iter().position(|a| a == "--forward") {
        args.remove(i);
        true
    } else {
        false
    };
    if args.len() < 3 {
        eprintln!("usage: demux_ab packets|streams|seek <file> [sec n] [--forward]");
        std::process::exit(1);
    }
    if args[1] == "audio" {
        args[2..].iter().for_each(|f| audio_params(f));
        return;
    }
    let path = &args[2];
    let d = Demux::open(path, forward);
    match args[1].as_str() {
        "packets" => {
            d.stats("open");
            let mut out = String::new();
            let mut n = 0u64;
            loop {
                match d.next() {
                    Ok(Some(s)) => {
                        out.push_str(&s);
                        out.push('\n');
                        n += 1;
                    }
                    Ok(None) => break,
                    Err(e) => {
                        eprintln!("read error after {n} packets: {e}");
                        break;
                    }
                }
            }
            print!("{out}");
            d.stats("end");
        }
        "seek" => {
            let sec: f64 = args[3].parse().expect("seconds");
            let count: usize = args[4].parse().expect("count");
            let f = d.format();
            let def = (0..f.nb_tracks)
                .find(|&i| d.track(i).kind == 0 && d.track(i).flags & 1 == 0)
                .unwrap_or(0);
            let t = d.track(def);
            let target = (sec * t.time_base_den as f64 / t.time_base_num as f64).round() as i64;
            let flags = if args.iter().any(|x| x == "--any") {
                SEEK_ANY
            } else {
                0
            };
            // SAFETY: live handle.
            let r = unsafe { bale_demux_seek(d.h, -1, i64::MIN, target, target, flags) };
            if r != OK {
                eprintln!("seek failed: {r}");
                std::process::exit(4);
            }
            for _ in 0..count {
                match d.next() {
                    Ok(Some(s)) => println!("{s}"),
                    _ => break,
                }
            }
            d.stats("seek");
        }
        "seek3" => {
            let tick = |v: &str| match v {
                "min" => i64::MIN,
                "max" => i64::MAX,
                v => v.parse().expect("ticks"),
            };
            let track: i32 = args[3].parse().expect("track");
            let (min, ts, max) = (tick(&args[4]), tick(&args[5]), tick(&args[6]));
            let count: usize = args[7].parse().expect("count");
            // SAFETY: live handle.
            let r = unsafe { bale_demux_seek(d.h, track, min, ts, max, 0) };
            if r != OK {
                eprintln!("seek failed: {r}");
                std::process::exit(4);
            }
            for _ in 0..count {
                match d.next() {
                    Ok(Some(s)) => println!("{s}"),
                    _ => break,
                }
            }
            d.stats("seek");
        }
        "streams" => {
            println!("{}", streams(&d));
            video_params(&d);
            d.stats("streams");
        }
        _ => {
            eprintln!("unknown command");
            std::process::exit(1);
        }
    }
}
