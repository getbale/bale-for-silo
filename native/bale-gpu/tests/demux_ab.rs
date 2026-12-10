//! A/B of bale_demux against ffprobe 9.0.2 on the synthetic fixtures in tests/data/demux (made by gen.sh, which
//! also wrote the ffprobe references). Drives the C ABI as the wrapper will: callbacks over an in-memory source
//! (seekable and forward-only) and a caller allocator.
//!
//! Compared: every packet (stream, pts, duration, size, key, CRC32, pos, skip/discard samples, interleaving), the
//! forward-only run against the seekable one, the first 12 packets after av_seek_frame(BACKWARD) to 0.5 s and
//! 1.5 s, and the stream/format fields the wrapper reads. Video dts is not compared (Matroska has none; FFmpeg's
//! generic layer guesses it). The known, deliberate differences are listed in `expected_difference`.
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
        let mut h = ptr::null_mut();
        // SAFETY: valid structs; src and live outlive the handle.
        assert_eq!(
            unsafe { bale_demux_open(&io, &al, ptr::null(), 1, &mut h) },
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

fn fixtures() -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(data_dir())
        .unwrap()
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| n.ends_with(".mkv") || n.ends_with(".webm"))
        .collect();
    v.sort();
    assert!(
        v.len() >= 10,
        "fixtures missing (run tests/data/demux/gen.sh)"
    );
    v
}

fn tsv(name: &str, kind: &str) -> Vec<Vec<String>> {
    std::fs::read_to_string(data_dir().join(format!("{name}.{kind}.tsv")))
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
fn expected_difference(
    file: &str,
    codec: &str,
    field: &str,
    last_of_stream: bool,
) -> Option<&'static str> {
    match (codec, field) {
        // FFmpeg's MP3 parser replaces the last block's BlockDuration with the frame duration; we keep the
        // container's (the decoder trims with discard_padding either way).
        ("mp3", "duration") if last_of_stream => Some("MP3 BlockDuration"),
        _ => {
            let _ = file;
            None
        }
    }
}

fn read_all(d: &mut Demux) -> Vec<Pkt> {
    std::iter::from_fn(|| d.next()).collect()
}

#[test]
fn packets_match_ffprobe() {
    let mut compared = 0;
    for name in fixtures() {
        let data = std::fs::read(data_dir().join(&name)).unwrap();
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
            let last = !reference[i + 1..].iter().any(|x| x[0] == r[0]);
            let codec = codecs[stream as usize].as_str();
            let fields: [(&str, String, String); 8] = [
                ("pts", format!("{:?}", p.pts), format!("{:?}", opt(&r[1]))),
                ("duration", p.duration.to_string(), r[2].clone()),
                ("size", p.size.to_string(), r[3].clone()),
                ("key", (p.key as u8).to_string(), r[4].clone()),
                ("crc", format!("{:08x}", p.crc), r[5].clone()),
                ("pos", p.pos.to_string(), r[6].clone()),
                ("skip", p.skip.to_string(), r[7].clone()),
                ("discard", p.discard.to_string(), r[8].clone()),
            ];
            for (field, us, ff) in fields {
                if us != ff && expected_difference(&name, codec, field, last).is_none() {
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
        let data = std::fs::read(data_dir().join(&name)).unwrap();
        let mut d = Demux::open(data, false);
        let pic: Vec<bool> = (0..d.format().nb_tracks)
            .map(|i| d.track(i).flags & 1 != 0)
            .collect();
        for sec in ["0.5", "1.5"] {
            let want: Vec<(u32, Option<i64>, bool, String)> = reference
                .iter()
                .filter(|r| r[0] == sec && !pic[r[1].parse::<usize>().unwrap()])
                .map(|r| (r[1].parse().unwrap(), opt(&r[2]), r[3] == "1", r[4].clone()))
                .collect();
            let ms: i64 = (sec.parse::<f64>().unwrap() * 1000.0) as i64;
            // SAFETY: live handle.
            assert_eq!(
                unsafe { bale_demux_seek(d.h, -1, i64::MIN, ms, ms, 0) },
                OK,
                "{name}"
            );
            let got: Vec<(u32, Option<i64>, bool, String)> = (0..want.len())
                .filter_map(|_| d.next())
                .map(|p| (p.stream, p.pts, p.key, format!("{:08x}", p.crc)))
                .collect();
            assert_eq!(got, want, "{name}: seek {sec}");
        }
    }
}

#[test]
fn streams_match_ffprobe() {
    for name in fixtures() {
        let data = std::fs::read(data_dir().join(&name)).unwrap();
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
            // Subtitles get the format start (bale_demux.h); FFmpeg probes their first packet.
            if t.kind != 3 {
                assert_eq!(format!("{start:.6}"), r[11], "{ctx}: start");
            }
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
    let data = std::fs::read(data_dir().join("h264_aac_subs.mkv")).unwrap();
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
