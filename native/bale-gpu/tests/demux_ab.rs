//! A/B of bale_demux against ffprobe 9.1 (FFmpeg 74e43935, the wrapper's build) on the synthetic fixtures in
//! tests/data/demux (Matroska/WebM, made by gen.sh, references by refs.sh) and tests/data/demux_ts (MPEG-TS/M2TS,
//! made by gen.sh there; references by refs.sh). Drives the C ABI as the wrapper will: callbacks over an in-memory source
//! (seekable and forward-only) and a caller allocator.
//!
//! Compared: every packet (stream, pts, duration, size, key, CRC32, pos, skip/discard samples, interleaving), the
//! forward-only run against the seekable one, the first 12 packets after av_seek_frame(BACKWARD) to 0.5 s and
//! 1.5 s (more targets on the Cues-less nocues_gops.mkv), the wrapper's forward and backward avformat_seek_file
//! calls (seek3.tsv), and the stream/format fields the wrapper reads. Matroska video dts is not compared (Matroska
//! has none; FFmpeg's generic layer guesses it); MPEG-TS dts is compared. The known differences are
//! listed in `expected_difference`.
use bale_gpu::codecpar::{BaleContainerVideo, BaleVideoParams, PARAMS_SIZE_1};
use bale_gpu::demux::ffi::*;
use std::ffi::{CStr, c_void};
use std::path::{Path, PathBuf};
use std::ptr;

struct Src {
    data: Vec<u8>,
    at: u64,
    forward: bool,
    backward: u32,
}

unsafe extern "C" fn read_at(opaque: *mut c_void, offset: u64, buf: *mut u8, size: u64) -> i64 {
    // SAFETY: opaque is our Src; buf holds size bytes (ABI contract).
    let s = unsafe { &mut *(opaque as *mut Src) };
    if s.forward && offset < s.at {
        s.backward += 1;
        return -1;
    }
    let start = (offset as usize).min(s.data.len());
    let n = (size as usize).min(s.data.len() - start);
    // SAFETY: as above.
    unsafe { ptr::copy_nonoverlapping(s.data.as_ptr().add(start), buf, n) };
    s.at = offset + n as u64;
    n as i64
}

unsafe extern "C" fn alloc(opaque: *mut c_void, size: u64, token: *mut *mut c_void) -> *mut u8 {
    // SAFETY: opaque is our live counter.
    unsafe { *(opaque as *mut i64) += 1 };
    let raw = Box::into_raw(Box::new(
        vec![0xA5u8; size as usize + 64].into_boxed_slice(),
    ));
    // SAFETY: token writable; raw is live.
    unsafe {
        *token = raw as *mut c_void;
        (*raw).as_mut_ptr()
    }
}

unsafe extern "C" fn release(opaque: *mut c_void, token: *mut c_void) {
    // SAFETY: as above; the token is a Box made by alloc.
    unsafe {
        *(opaque as *mut i64) -= 1;
        drop(Box::from_raw(token as *mut Box<[u8]>));
    }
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

struct Demux {
    h: *mut c_void,
    src: Box<Src>,
    live: Box<i64>,
}

impl Demux {
    fn open(data: Vec<u8>, forward: bool) -> Self {
        let size = data.len() as u64;
        let mut src = Box::new(Src {
            data,
            at: 0,
            forward,
            backward: 0,
        });
        let mut live = Box::new(0i64);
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
            opaque: &mut *live as *mut i64 as *mut c_void,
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
        // SAFETY: valid structs; src and live outlive the handle.
        assert_eq!(
            // SAFETY: test: the I/O and allocator structs and the sources they point to are locals that outlive the
            // handle, and `h` is a writable out-slot.
            unsafe { bale_demux_open(&io, &al, &config, FORMAT_MATROSKA | FORMAT_MPEGTS, &mut h,) },
            OK
        );
        Self { h, src, live }
    }

    fn format(&self) -> BaleDemuxFormat {
        // SAFETY: plain C struct; zero is valid.
        let mut f: BaleDemuxFormat = unsafe { std::mem::zeroed() };
        f.struct_size = FORMAT_SIZE_1;
        // SAFETY: live handle.
        assert_eq!(unsafe { bale_demux_format(self.h, &mut f) }, OK);
        f
    }

    fn track(&self, i: u32) -> BaleDemuxTrack {
        // SAFETY: as above.
        let mut t: BaleDemuxTrack = unsafe { std::mem::zeroed() };
        t.struct_size = TRACK_SIZE_1;
        // SAFETY: live handle.
        assert_eq!(unsafe { bale_demux_track(self.h, i, &mut t) }, OK);
        t
    }

    /// Next packet as ffprobe-shaped fields; None at EOF.
    fn next(&mut self) -> Option<Pkt> {
        // SAFETY: as above.
        let mut p: BaleDemuxPacket = unsafe { std::mem::zeroed() };
        p.struct_size = PACKET_SIZE_1;
        // SAFETY: live handle.
        let r = unsafe { bale_demux_read_packet(self.h, &mut p) };
        if r == EOF {
            return None;
        }
        assert_eq!(r, OK);
        let data: &[u8] = if p.size == 0 {
            &[]
        } else {
            // SAFETY: packet memory handed to us.
            unsafe { std::slice::from_raw_parts(p.data, p.size as usize) }
        };
        // SAFETY: zeroed padding is part of the contract.
        let pad = unsafe { std::slice::from_raw_parts(p.data.add(p.size as usize), 64) };
        assert!(
            p.data.is_null() || pad.iter().all(|&b| b == 0),
            "padding not zeroed"
        );
        let out = Pkt {
            stream: p.track,
            pts: (p.pts != i64::MIN).then_some(p.pts),
            dts: (p.dts != i64::MIN).then_some(p.dts),
            duration: p.duration,
            size: p.size,
            key: p.flags & 1 != 0,
            crc: crc32(data),
            pos: p.pos,
            skip: p.skip_samples,
            discard: p.discard_padding,
        };
        if !p.buffer.is_null() {
            // SAFETY: token from our allocator, ours now.
            unsafe { release(&mut *self.live as *mut i64 as *mut c_void, p.buffer) };
        }
        Some(out)
    }
}

impl Drop for Demux {
    fn drop(&mut self) {
        // SAFETY: live handle, destroyed once.
        unsafe { bale_demux_destroy(self.h) };
        assert_eq!(*self.live, 0, "packet memory leaked");
        assert_eq!(
            self.src.backward, 0,
            "backward read on a forward-only source"
        );
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Pkt {
    stream: u32,
    pts: Option<i64>,
    dts: Option<i64>,
    duration: i64,
    size: u64,
    key: bool,
    crc: u32,
    pos: i64,
    skip: u32,
    discard: u32,
}

fn data_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/demux")
}

fn ts_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/demux_ts")
}

/// Fixture paths relative to tests/data: Matroska/WebM, then MPEG-TS/M2TS.
fn fixtures() -> Vec<String> {
    let list = |dir: PathBuf, sub: &str, ext: &[&str]| {
        let mut v: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .filter_map(|e| e.ok()?.file_name().into_string().ok())
            .filter(|n| ext.iter().any(|x| n.ends_with(x)))
            .map(|n| format!("{sub}/{n}"))
            .collect();
        v.sort();
        v
    };
    let mkv = list(data_dir(), "demux", &[".mkv", ".webm"]);
    let ts = list(ts_dir(), "demux_ts", &[".ts", ".m2ts"]);
    assert!(
        mkv.len() >= 10,
        "fixtures missing (run tests/data/demux/gen.sh)"
    );
    assert!(
        ts.len() >= 7,
        "fixtures missing (run tests/data/demux_ts/gen.sh, refs.sh)"
    );
    mkv.into_iter().chain(ts).collect()
}

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/data")
            .join(name),
    )
    .unwrap()
}

fn tsv(name: &str, kind: &str) -> Vec<Vec<String>> {
    std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/data")
            .join(format!("{name}.{kind}.tsv")),
    )
    .unwrap()
    .lines()
    .map(|l| l.split('\t').map(str::to_string).collect())
    .collect()
}

fn opt(s: &str) -> Option<i64> {
    (s != "-").then(|| s.parse().unwrap())
}

/// The documented differences (bale_demux.h, the A/B report). Returns a reason when (file, stream, field) may
/// differ for this packet.
fn expected_difference(file: &str, codec: &str, field: &str) -> Option<&'static str> {
    match (codec, field) {
        // Millisecond timestamps remuxed into MPEG-TS (2970/3060-tick steps): FFmpeg's packet duration is one frame
        // at the SPS frame rate, bale_demux's the smallest dts step (the stream timings still match, see timing.tsv).
        ("h264", "duration") if file.contains("ms_jitter") => Some("TS ms-jitter frame duration"),
        _ => None,
    }
}

fn read_all(d: &mut Demux) -> Vec<Pkt> {
    std::iter::from_fn(|| d.next()).collect()
}

#[test]
fn packets_match_ffprobe() {
    let mut compared = 0;
    for name in fixtures() {
        let data = fixture(&name);
        let mut d = Demux::open(data.clone(), false);
        let codecs: Vec<String> = (0..d.format().nb_tracks)
            .map(|i| {
                // SAFETY: static NUL-terminated name.
                unsafe { CStr::from_ptr(d.track(i).codec_name) }
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        let pic: Vec<bool> = (0..d.format().nb_tracks)
            .map(|i| d.track(i).flags & 1 != 0)
            .collect();
        let ours = read_all(&mut d);
        // Cover art: FFmpeg emits the attached_pic packet first; the seam reads it with bale_demux_read_attachment.
        let reference: Vec<Vec<String>> = tsv(&name, "packets")
            .into_iter()
            .filter(|r| !pic[r[0].parse::<usize>().unwrap()])
            .collect();
        assert_eq!(ours.len(), reference.len(), "{name}: packet count");
        for (i, (p, r)) in ours.iter().zip(&reference).enumerate() {
            let stream: u32 = r[0].parse().unwrap();
            assert_eq!(p.stream, stream, "{name}#{i}: interleaving");
            let codec = codecs[stream as usize].as_str();
            // MPEG-TS references carry dts (column 10).
            let dts = r
                .get(9)
                .map_or(format!("{:?}", p.dts), |v| format!("{:?}", opt(v)));
            let fields: [(&str, String, String); 9] = [
                ("pts", format!("{:?}", p.pts), format!("{:?}", opt(&r[1]))),
                ("duration", p.duration.to_string(), r[2].clone()),
                ("size", p.size.to_string(), r[3].clone()),
                ("key", (p.key as u8).to_string(), r[4].clone()),
                ("crc", format!("{:08x}", p.crc), r[5].clone()),
                // ffprobe prints pos -1 as N/A.
                (
                    "pos",
                    p.pos.to_string(),
                    opt(&r[6]).unwrap_or(-1).to_string(),
                ),
                ("skip", p.skip.to_string(), r[7].clone()),
                ("discard", p.discard.to_string(), r[8].clone()),
                ("dts", format!("{:?}", p.dts), dts),
            ];
            for (field, us, ff) in fields {
                if us != ff && expected_difference(&name, codec, field).is_none() {
                    panic!("{name}#{i} stream {stream} ({codec}) {field}: ours {us}, ffprobe {ff}");
                }
            }
            compared += 1;
        }
        // Forward-only: the same packets, no backward read (checked on drop).
        let mut f = Demux::open(data, true);
        assert_eq!(read_all(&mut f), ours, "{name}: forward-only differs");
    }
    eprintln!("compared {compared} packets");
    assert!(compared > 500, "{compared}");
}

#[test]
fn seek_matches_ffprobe() {
    for name in fixtures() {
        let reference = tsv(&name, "seek");
        let data = fixture(&name);
        let mut d = Demux::open(data, false);
        let pic: Vec<bool> = (0..d.format().nb_tracks)
            .map(|i| d.track(i).flags & 1 != 0)
            .collect();
        let mut secs: Vec<String> = Vec::new();
        for r in &reference {
            if !secs.contains(&r[0]) {
                secs.push(r[0].clone());
            }
        }
        for sec in &secs {
            let want: Vec<(u32, Option<i64>, bool, String)> = reference
                .iter()
                .filter(|r| r[0] == *sec && !pic[r[1].parse::<usize>().unwrap()])
                .map(|r| (r[1].parse().unwrap(), opt(&r[2]), r[3] == "1", r[4].clone()))
                .collect();
            // ffprobe's interval is absolute; the seek takes the default track's time base (all tracks share it).
            let tb = d.track(0).time_base_den as f64 / d.track(0).time_base_num as f64;
            let ts: i64 = (sec.parse::<f64>().unwrap() * tb).round() as i64;
            // SAFETY: live handle.
            assert_eq!(
                // SAFETY: test: `d.h` is the live handle opened by this test and closed only when `d` drops.
                unsafe { bale_demux_seek(d.h, -1, i64::MIN, ts, ts, 0) },
                OK,
                "{name}"
            );
            // MPEG-TS too: FFmpeg's timestamp search lands where bale_demux's does (no keyframe wait, a cut access
            // unit glued to the next one), so the packets match from the first on.
            let got: Vec<(u32, Option<i64>, bool, String)> = (0..want.len())
                .filter_map(|_| d.next())
                .map(|p| (p.stream, p.pts, p.key, format!("{:08x}", p.crc)))
                .collect();
            assert_eq!(got, want, "{name}: seek {sec}");
        }
    }
}

/// The wrapper's seek calls (tests/data/*/seek3.tsv, written by refs.sh with seekref.c against FFmpeg 9.1):
/// avformat_seek_file on the video stream, forward (min between the position and ts, max INT64_MAX) and backward
/// (INT64_MIN, ts), each from a fresh open; the packets after the landing must be FFmpeg's, field for field.
#[test]
fn wrapper_seeks_match_ffmpeg() {
    let mut cases = 0;
    for name in fixtures() {
        let reference = tsv(&name, "seek3");
        let ts_file = name.starts_with("demux_ts/");
        let mut keys: Vec<[String; 5]> = Vec::new();
        for r in &reference {
            let k = [
                r[0].clone(),
                r[1].clone(),
                r[2].clone(),
                r[3].clone(),
                r[4].clone(),
            ];
            if !keys.contains(&k) {
                keys.push(k);
            }
        }
        assert!(!keys.is_empty(), "{name}: no seek3 references");
        for k in &keys {
            let rows: Vec<&Vec<String>> = reference.iter().filter(|r| r[..5] == k[..]).collect();
            let mut d = Demux::open(fixture(&name), false);
            let n = d.format().nb_tracks;
            let pic: Vec<bool> = (0..n).map(|i| d.track(i).flags & 1 != 0).collect();
            let codecs: Vec<String> = (0..n)
                .map(|i| {
                    // SAFETY: static NUL-terminated name.
                    unsafe { CStr::from_ptr(d.track(i).codec_name) }
                        .to_string_lossy()
                        .into_owned()
                })
                .collect();
            let video = (0..n)
                .find(|&i| d.track(i).kind == 0 && !pic[i as usize])
                .unwrap_or(0);
            let (min, ts, max): (i64, i64, i64) = (
                k[2].parse().unwrap(),
                k[3].parse().unwrap(),
                k[4].parse().unwrap(),
            );
            // SAFETY: live handle.
            let r = unsafe { bale_demux_seek(d.h, video as i32, min, ts, max, 0) };
            if rows.len() == 1 && rows[0][5] == "fail" {
                // FFmpeg's forward seek fails when no keyframe is at or after min_ts (both its tries).
                assert_eq!(r, bale_gpu::demux::io::Error::Seek.code(), "{name} {k:?}");
                // bale_demux then reads on where it was: here, from the start.
                let mut fresh = Demux::open(fixture(&name), false);
                loop {
                    let (p, q) = (d.next(), fresh.next());
                    assert_eq!(
                        p.as_ref().map(|p| (p.stream, p.pts, p.pos, p.crc)),
                        q.map(|q| (q.stream, q.pts, q.pos, q.crc)),
                        "{name} {k:?}"
                    );
                    if p.is_none() {
                        break;
                    }
                }
                cases += 1;
                continue;
            }
            assert_eq!(r, OK, "{name} {k:?}");
            // FFmpeg queues the cover art again after a seek; the seam reads it with bale_demux_read_attachment.
            let want: Vec<&&Vec<String>> = rows
                .iter()
                .filter(|r| !pic[r[5].parse::<usize>().unwrap()])
                .collect();
            let got: Vec<Pkt> = (0..want.len()).filter_map(|_| d.next()).collect();
            assert_eq!(got.len(), want.len(), "{name} {k:?}: packet count");
            for (i, (p, w)) in got.iter().zip(&want).enumerate() {
                let stream: u32 = w[5].parse().unwrap();
                assert_eq!(p.stream, stream, "{name} {k:?}#{i}: interleaving");
                let codec = codecs[stream as usize].as_str();
                let mut fields = vec![
                    ("pts", format!("{:?}", p.pts), format!("{:?}", opt(&w[6]))),
                    ("duration", p.duration.to_string(), w[8].clone()),
                    ("size", p.size.to_string(), w[9].clone()),
                    ("key", (p.key as u8).to_string(), w[10].clone()),
                    ("crc", format!("{:08x}", p.crc), w[11].clone()),
                    ("pos", p.pos.to_string(), w[12].clone()),
                ];
                // Matroska video has no dts (FFmpeg's generic layer guesses one); MPEG-TS stores it.
                if ts_file || d.track(stream).kind != 0 {
                    fields.push(("dts", format!("{:?}", p.dts), format!("{:?}", opt(&w[7]))));
                }
                for (field, us, ff) in fields {
                    if us != ff && expected_difference(&name, codec, field).is_none() {
                        panic!(
                            "{name} {k:?}#{i} stream {stream} ({codec}) {field}: ours {us}, FFmpeg {ff}"
                        );
                    }
                }
            }
            cases += 1;
        }
    }
    eprintln!("compared {cases} wrapper seeks");
    assert!(cases > 100, "{cases}");
}

#[test]
fn streams_match_ffprobe() {
    for name in fixtures() {
        let data = fixture(&name);
        let d = Demux::open(data, false);
        let f = d.format();
        let fr = &tsv(&name, "format")[0];
        let secs = |v: i64| format!("{:.6}", v as f64 / 1e6);
        assert_eq!(secs(f.start_time), fr[0], "{name}: format start");
        if fr[1] != "-" {
            assert_eq!(secs(f.duration), fr[1], "{name}: duration");
        } else {
            assert_eq!(f.duration, i64::MIN, "{name}: duration");
        }
        assert_eq!(f.nb_tracks.to_string(), fr[2], "{name}: stream count");
        assert_eq!(f.nb_chapters.to_string(), fr[3], "{name}: chapter count");
        // Stream timings in ticks (start_pts, duration_ts), FFmpeg's rules after find_stream_info.
        let tick = |v: i64| {
            if v == i64::MIN {
                "-".to_string()
            } else {
                v.to_string()
            }
        };
        for r in tsv(&name, "timing") {
            let i: u32 = r[0].parse().unwrap();
            let t = d.track(i);
            assert_eq!(
                (tick(t.start_time), tick(t.duration)),
                (r[1].clone(), r[2].clone()),
                "{name} stream {i}: start_pts, duration_ts"
            );
        }
        for r in tsv(&name, "streams") {
            let i: u32 = r[0].parse().unwrap();
            let t = d.track(i);
            let pic = t.flags & 1 != 0;
            // SAFETY: static NUL-terminated name.
            let codec = unsafe { CStr::from_ptr(t.codec_name) }
                .to_string_lossy()
                .into_owned();
            let kind = ["video", "audio", "data", "subtitle", "attachment"][t.kind as usize];
            let ctx = format!("{name} stream {i}");
            assert_eq!(kind, r[1], "{ctx}: type");
            assert_eq!(
                if codec.is_empty() { "-".into() } else { codec },
                r[2],
                "{ctx}: codec"
            );
            assert_eq!(
                format!("{}/{}", t.time_base_num, t.time_base_den),
                r[3],
                "{ctx}: time base"
            );
            if !pic {
                // Cover art: its size comes from the image, which is not read at open (the seam decodes it).
                let dim = |v: u32| {
                    if v == 0 {
                        "-".to_string()
                    } else {
                        v.to_string()
                    }
                };
                assert_eq!(
                    (dim(t.width), dim(t.height)),
                    (r[4].clone(), r[5].clone()),
                    "{ctx}: size"
                );
            }
            if t.kind == 1 {
                assert_eq!(t.sample_rate.to_string(), r[6], "{ctx}: rate");
                assert_eq!(t.channels.to_string(), r[7], "{ctx}: channels");
            }
            // Attachments: FFmpeg's extradata is the file; here it is read on demand.
            let ex: Vec<u8> = if t.kind == 4 {
                let mut v = vec![0u8; t.attachment_size as usize];
                // SAFETY: live handle, buffer of that size.
                let n = unsafe {
                    bale_demux_read_attachment(d.h, i, 0, v.as_mut_ptr(), v.len() as u64)
                };
                assert_eq!(n, v.len() as i64);
                v
            } else if pic || t.extradata_size == 0 {
                Vec::new()
            } else {
                // SAFETY: owned by the handle.
                unsafe { std::slice::from_raw_parts(t.extradata, t.extradata_size as usize) }
                    .to_vec()
            };
            assert_eq!(ex.len().to_string(), r[8], "{ctx}: extradata size");
            if !ex.is_empty() {
                assert_eq!(format!("{:08x}", crc32(&ex)), r[9], "{ctx}: extradata");
            }
            assert_eq!(
                t.initial_padding.to_string(),
                r[10],
                "{ctx}: initial padding"
            );
            let start = t.start_time as f64 * t.time_base_num as f64 / t.time_base_den as f64;
            assert_eq!(format!("{start:.6}"), r[11], "{ctx}: start");
            assert_eq!(
                (
                    (t.disposition & 1).to_string(),
                    ((t.disposition >> 6) & 1).to_string()
                ),
                (r[12].clone(), r[13].clone()),
                "{ctx}: disposition"
            );
            let lang: String = t
                .language
                .iter()
                .take_while(|&&c| c != 0)
                .map(|&c| c as u8 as char)
                .collect();
            assert_eq!(
                if lang.is_empty() { "-".into() } else { lang },
                r[14],
                "{ctx}: language"
            );
            let title = if t.title.is_null() {
                "-".to_string()
            } else {
                // SAFETY: owned by the handle.
                unsafe { CStr::from_ptr(t.title) }
                    .to_string_lossy()
                    .into_owned()
            };
            assert_eq!(title, r[15], "{ctx}: title");
        }
    }
}

#[test]
fn codecpar_join_reads_the_first_keyframe_once() {
    let data = fixture("demux/h264_aac_subs.mkv");
    let mut d = Demux::open(data.clone(), false);
    let mut c = BaleContainerVideo::default();
    let mut p = BaleVideoParams {
        struct_size: PARAMS_SIZE_1,
        ..Default::default()
    };
    // SAFETY: live handle, valid outs.
    unsafe {
        assert_eq!(bale_demux_container_video(d.h, 0, &mut c), OK);
        assert_eq!(bale_demux_video_params(d.h, 0, &mut p), OK);
        assert_eq!(bale_demux_video_params(d.h, 1, &mut p), E_ARG);
    }
    assert_eq!(
        (c.width, c.height, c.frame_rate_num, c.frame_rate_den),
        (64, 48, 25, 1)
    );
    assert_eq!((p.width, p.height, p.profile), (64, 48, 100));
    // The keyframe stayed queued: the full packet list is unchanged.
    let after = read_all(&mut d);
    let mut fresh = Demux::open(data, false);
    assert_eq!(after, read_all(&mut fresh));
}

/// BALE_DEMUX_SEEK_ANY on a file without Cues, against av_seek_frame(default stream, BACKWARD | ANY) measured with
/// libavformat 63 (ffprobe cannot pass AVSEEK_FLAG_ANY): from the cluster of the last keyframe at or before the
/// target, whole audio/video blocks before the target are dropped until the first one at or after it.
#[test]
fn seek_any_without_cues_matches_ffmpeg() {
    // (seconds, first three packets as (stream, pts, key)).
    type Landing = (f64, [(u32, i64, bool); 3]);
    let want: [Landing; 8] = [
        (0.0, [(0, 0, true), (0, 160, false), (1, -21, true)]),
        (0.3, [(0, 320, false), (1, 128, true), (1, 149, true)]),
        (0.5, [(0, 560, false), (1, 363, true), (1, 384, true)]),
        (0.79, [(0, 800, true), (1, 725, true), (1, 747, true)]),
        (1.3, [(0, 1320, false), (1, 1173, true), (1, 1195, true)]),
        (2.1, [(0, 2160, false), (1, 1963, true), (1, 1984, true)]),
        (3.0, [(0, 3120, false), (1, 2923, true), (1, 2944, true)]),
        (5.9, [(0, 5920, false), (1, 5739, true), (0, 5840, false)]),
    ];
    let mut d = Demux::open(fixture("demux/nocues_gops.mkv"), false);
    for (sec, w) in want {
        let ts = (sec * 1000.0).round() as i64;
        // SAFETY: live handle.
        assert_eq!(
            // SAFETY: test: `d.h` is the live handle opened by this test and closed only when `d` drops.
            unsafe { bale_demux_seek(d.h, -1, i64::MIN, ts, ts, SEEK_ANY) },
            OK
        );
        let got: Vec<(u32, i64, bool)> = (0..3)
            .filter_map(|_| d.next())
            .map(|p| (p.stream, p.pts.unwrap(), p.key))
            .collect();
        assert_eq!(got, w, "seek any {sec}");
    }
}
