//! bale_demux_audio_params against FFmpeg 9.1's codecpar after avformat_find_stream_info (74e43935) on the generated
//! files in tests/data/demux_audio (gen.sh; the reference params.tsv by refs.sh), through the C ABI.
//!
//! A value must be FFmpeg's or unknown; the only unknown ones FFmpeg has a value for are listed in `ALLOWED`.
use bale_gpu::demux::audio_params::*;
use bale_gpu::demux::ffi::*;
use bale_gpu::demux::mkv::codec as ids;
use std::ffi::c_void;
use std::path::PathBuf;
use std::ptr;

/// AAC whose config does not state the SBR it has: the rate is ambiguous by design. FFmpeg's profile for
/// parametric stereo is the SBR payload's.
const ALLOWED: &[(&str, &str)] = &[
    ("aac_he_unstated.mkv", "profile sample_rate frame_size"),
    (
        "aac_he_v2_unstated.mkv",
        "profile sample_rate frame_size channels channel_mask",
    ),
    ("aac_hev2_explicit.mkv", "profile"),
];

struct Src {
    data: Vec<u8>,
    at: u64,
    forward: bool,
}

unsafe extern "C" fn read_at(o: *mut c_void, offset: u64, buf: *mut u8, size: u64) -> i64 {
    // SAFETY: o is our Src; buf holds size bytes (ABI contract).
    let s = unsafe { &mut *(o as *mut Src) };
    if s.forward && offset < s.at {
        return -1;
    }
    let start = (offset as usize).min(s.data.len());
    let n = (size as usize).min(s.data.len() - start);
    // SAFETY: as above.
    unsafe { ptr::copy_nonoverlapping(s.data.as_ptr().add(start), buf, n) };
    s.at = offset + n as u64;
    n as i64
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
    // SAFETY: the token is a Box made by alloc.
    drop(unsafe { Box::from_raw(token as *mut Box<[u8]>) });
}

struct Demux {
    h: *mut c_void,
    _src: Box<Src>,
}

impl Drop for Demux {
    fn drop(&mut self) {
        // SAFETY: live handle, destroyed once.
        unsafe { bale_demux_destroy(self.h) };
    }
}

impl Demux {
    fn open(file: &str, forward: bool) -> Self {
        let data = std::fs::read(dir().join(file)).unwrap();
        let size = data.len() as u64;
        let mut src = Box::new(Src {
            data,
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
        // SAFETY: valid structs; src outlives the handle.
        let r = unsafe { bale_demux_open(&io, &al, ptr::null(), FORMAT_MATROSKA, &mut h) };
        assert_eq!(r, OK, "{file}");
        Self { h, _src: src }
    }

    fn params(&self, index: u32, struct_size: u32) -> (i32, BaleDemuxAudioParams) {
        // SAFETY: plain C struct; zero is valid.
        let mut p: BaleDemuxAudioParams = unsafe { std::mem::zeroed() };
        p.struct_size = struct_size;
        p.reserved = [7; 7];
        // SAFETY: live handle.
        let r = unsafe { bale_demux_audio_params(self.h, index, &mut p) };
        (r, p)
    }

    /// (track, pts, pos, bytes) of every packet.
    fn packets(&self) -> Vec<(u32, i64, i64, Vec<u8>)> {
        let mut v = Vec::new();
        loop {
            // SAFETY: plain C struct; zero is valid.
            let mut p: BaleDemuxPacket = unsafe { std::mem::zeroed() };
            p.struct_size = PACKET_SIZE_1;
            // SAFETY: live handle.
            let r = unsafe { bale_demux_read_packet(self.h, &mut p) };
            if r == EOF {
                return v;
            }
            assert_eq!(r, OK);
            // SAFETY: packet memory handed to us, freed once.
            unsafe {
                let data = std::slice::from_raw_parts(p.data, p.size as usize).to_vec();
                v.push((p.track, p.pts, p.pos, data));
                release(ptr::null_mut(), p.buffer);
            }
        }
    }
}

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/demux_audio")
}

fn rows() -> Vec<Vec<String>> {
    let t = std::fs::read_to_string(dir().join("params.tsv")).unwrap();
    let rows: Vec<Vec<String>> = t
        .lines()
        .map(|l| l.split('\t').map(str::to_string).collect())
        .collect();
    assert!(rows.len() > 25 && rows.iter().all(|r| r.len() == 11));
    rows
}

fn codec_id(name: &str) -> u32 {
    match name {
        "aac" => ids::AAC,
        "ac3" => ids::AC3,
        "eac3" => ids::EAC3,
        "truehd" => ids::TRUEHD,
        "dts" => ids::DTS,
        "flac" => ids::FLAC,
        "alac" => ids::ALAC,
        "opus" => ids::OPUS,
        "vorbis" => ids::VORBIS,
        "mp2" => ids::MP2,
        "mp3" => ids::MP3,
        "pcm_s16le" => ids::PCM_S16LE,
        "pcm_s24le" => ids::PCM_S24LE,
        "pcm_f32le" => ids::PCM_F32LE,
        "mlp" => 0,
        n => panic!("{n}"),
    }
}

#[test]
fn values_match_ffmpeg() {
    let mut bad = Vec::new();
    for r in rows() {
        let allowed = ALLOWED.iter().find(|a| a.0 == r[0]).map_or("", |a| a.1);
        for forward in [false, true] {
            let (ret, p) = Demux::open(&r[0], forward).params(0, AUDIO_PARAMS_SIZE_1);
            assert_eq!(ret, OK, "{}", r[0]);
            assert_eq!(p.reserved, [0; 7]);
            let num = |i: usize| r[i].parse::<i64>().unwrap();
            let codec = codec_id(&r[2]) as i64;
            let mask = i64::from_str_radix(&r[6], 16).unwrap();
            for (name, bit, ours, unset, theirs) in [
                ("codec", AP_CODEC, p.codec as i64, 0, codec),
                ("profile", AP_PROFILE, p.profile as i64, -99, num(3)),
                (
                    "sample_rate",
                    AP_SAMPLE_RATE,
                    p.sample_rate as i64,
                    0,
                    num(4),
                ),
                ("channels", AP_CHANNELS, p.channels as i64, 0, num(5)),
                (
                    "channel_mask",
                    AP_CHANNEL_MASK,
                    p.channel_mask as i64,
                    0,
                    mask,
                ),
                (
                    "raw",
                    AP_BITS_PER_RAW_SAMPLE,
                    p.bits_per_raw_sample as i64,
                    0,
                    num(7),
                ),
                (
                    "coded",
                    AP_BITS_PER_CODED_SAMPLE,
                    p.bits_per_coded_sample as i64,
                    0,
                    num(8),
                ),
                ("bit_rate", AP_BIT_RATE, p.bit_rate as i64, 0, num(9)),
                ("frame_size", AP_FRAME_SIZE, p.frame_size as i64, 0, num(10)),
            ] {
                let set = p.valid & bit != 0;
                let ok = if set {
                    ours == theirs
                } else {
                    ours == unset && (theirs == unset || allowed.split(' ').any(|a| a == name))
                };
                if !ok {
                    bad.push(format!(
                        "{} {name}: {ours} (set {set}), FFmpeg {theirs}",
                        r[0]
                    ));
                }
            }
            for a in allowed.split(' ').filter(|a| *a == "sample_rate") {
                assert_eq!(p.valid & AP_SAMPLE_RATE, 0, "{} {a}", r[0]);
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn packets_are_the_same_after_the_call() {
    for r in rows() {
        for forward in [false, true] {
            let want = Demux::open(&r[0], forward).packets();
            assert!(!want.is_empty());
            let d = Demux::open(&r[0], forward);
            assert_eq!(d.params(0, AUDIO_PARAMS_SIZE_1).0, OK);
            assert!(d.packets() == want, "{} forward {forward}", r[0]);
        }
    }
}

#[test]
fn bad_arguments_are_refused() {
    let d = Demux::open("ac3_51.mkv", false);
    assert_eq!(d.params(1, AUDIO_PARAMS_SIZE_1).0, E_ARG);
    assert_eq!(d.params(u32::MAX, AUDIO_PARAMS_SIZE_1).0, E_ARG);
    let (r, p) = d.params(0, AUDIO_PARAMS_SIZE_1 - 4);
    assert_eq!((r, p.valid, p.reserved), (E_ARG, 0, [7; 7]));
    // SAFETY: a null out pointer or handle is checked.
    unsafe {
        assert_eq!(bale_demux_audio_params(d.h, 0, ptr::null_mut()), E_ARG);
        let mut p: BaleDemuxAudioParams = std::mem::zeroed();
        p.struct_size = AUDIO_PARAMS_SIZE_1;
        assert_eq!(bale_demux_audio_params(ptr::null_mut(), 0, &mut p), E_ARG);
    }
    // A larger struct of a later version: only this version's fields are written.
    let (r, p) = d.params(0, AUDIO_PARAMS_SIZE_1 + 8);
    assert_eq!((r, p.channels), (OK, 6));
}
