//! Unit tests on the generated clips in tests/data/demux_ts (gen.sh). The expected numbers are
//! ffprobe 9.0.2's for the same files (the A/B against ffprobe runs outside the repository).

use super::parser::{crc32_mpeg, pes_header, sniff};
use super::*;
use std::path::Path;

/// In-memory source. Forward-only mode refuses (and records) any read below the end of the last.
struct Mem {
    data: Vec<u8>,
    forward: bool,
    end: u64,
    backward: bool,
    /// Seekable but `size()` is None.
    hide_size: bool,
}

impl Mem {
    fn new(data: Vec<u8>, forward: bool) -> Self {
        Self {
            data,
            forward,
            end: 0,
            backward: false,
            hide_size: false,
        }
    }
}

impl Source for Mem {
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> io::Result<usize> {
        if self.forward && offset < self.end {
            self.backward = true;
            return Err(io::Error::other("backward read"));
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
        (!self.forward && !self.hide_size).then_some(self.data.len() as u64)
    }

    fn seekable(&self) -> bool {
        !self.forward
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Pk {
    track: usize,
    pts: i64,
    dts: i64,
    duration: i64,
    pos: i64,
    key: bool,
    corrupt: bool,
    data: Vec<u8>,
}

fn fixture(name: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data/demux_ts")
        .join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn open(data: Vec<u8>, forward: bool) -> TsDemuxer<Mem> {
    TsDemuxer::open(Mem::new(data, forward), Options::default()).expect("open")
}

fn read_all(d: &mut TsDemuxer<Mem>) -> Vec<Pk> {
    let mut v = Vec::new();
    while let Some(p) = d.read_packet().expect("read") {
        v.push(Pk {
            track: p.track,
            pts: p.pts,
            dts: p.dts,
            duration: p.duration,
            pos: p.pos,
            key: p.key,
            corrupt: p.corrupt,
            data: p.data.to_vec(),
        });
    }
    v
}

fn of(pk: &[Pk], track: usize) -> Vec<&Pk> {
    pk.iter().filter(|p| p.track == track).collect()
}

fn bytes(pk: &[&Pk]) -> usize {
    pk.iter().map(|p| p.data.len()).sum()
}

#[test]
fn h264_aac_matches_ffprobe() {
    let mut d = open(fixture("ts_h264_aac.ts"), false);
    let f = d.format();
    assert_eq!(f.packet_size, 188);
    assert_eq!(f.start_time, 131280);
    assert_eq!(f.duration, 181920); // 2.021333 s
    assert!(!f.index && f.discontinuities && !f.forward_only);
    let t = d.tracks().to_vec();
    assert_eq!(t.len(), 2);
    assert_eq!(
        (t[0].codec, t[0].pid, t[0].kind()),
        (Codec::H264, 0x100, Kind::Video)
    );
    assert_eq!((t[0].start_time, t[0].duration), (133200, 180000));
    let x = t[0].extradata.as_deref().expect("parameter sets");
    assert_eq!(x.len(), 37);
    assert_eq!(&x[..5], &[0, 0, 0, 1, 0x67]);
    assert_eq!((t[1].codec, t[1].pid), (Codec::Aac, 0x101));
    assert_eq!((t[1].sample_rate, t[1].channels), (48000, 1));
    assert_eq!((t[1].start_time, t[1].duration), (131280, 165120));
    let pk = read_all(&mut d);
    let (v, a) = (of(&pk, 0), of(&pk, 1));
    assert_eq!((v.len(), a.len()), (50, 95));
    assert_eq!(v.iter().filter(|p| p.key).count(), 5);
    assert_eq!((bytes(&v), bytes(&a)), (18209, 8816));
    assert_eq!(
        (v[0].pts, v[0].dts, v[0].pos, v[0].data.len()),
        (133200, 126000, 564, 1802)
    );
    assert!(v[0].key);
    assert_eq!((v[1].pts, v[1].pos, v[1].data.len()), (144000, 2444, 337));
    assert!(v.iter().all(|p| p.duration == 3600));
    // Audio: the first frame of a PES has its position, later ones -1; running timestamps.
    assert_eq!((a[0].pts, a[0].pos, a[0].data.len()), (131280, 8084, 147));
    assert_eq!((a[1].pts, a[1].pos, a[1].data.len()), (133200, -1, 166));
    assert!(pk.iter().all(|p| !p.corrupt));
}

#[test]
fn hevc_ac3_and_m2ts() {
    let mut d = open(fixture("ts_hevc_ac3.ts"), false);
    let t = d.tracks().to_vec();
    assert_eq!((t[0].codec, t[1].codec), (Codec::Hevc, Codec::Ac3));
    assert_eq!(t[0].extradata.as_ref().map(Vec::len), Some(84));
    let pk = read_all(&mut d);
    let (v, a) = (of(&pk, 0), of(&pk, 1));
    assert_eq!((v.len(), a.len()), (50, 63));
    assert_eq!((bytes(&v), bytes(&a)), (31180, 16128));
    assert_eq!(v[0].data.len(), 3564);
    assert_eq!(a[0].pts, 132720);

    let mut d = open(fixture("m2ts_h264_ac3.m2ts"), false);
    assert_eq!(d.format().packet_size, 192);
    assert_eq!(d.format().duration, 180480); // 2.005333 s
    let pk = read_all(&mut d);
    let (v, a) = (of(&pk, 0), of(&pk, 1));
    assert_eq!((v.len(), a.len()), (50, 63));
    assert_eq!((v[0].pos, v[1].pos), (576, 2496));
    assert_eq!(a[0].pos, 8256);
}

#[test]
fn truehd_pid_gives_truehd_and_its_ac3_core() {
    let mut d = open(fixture("m2ts_truehd_core.m2ts"), false);
    let t = d.tracks().to_vec();
    assert_eq!(t.len(), 3);
    assert_eq!(
        [t[0].codec, t[1].codec, t[2].codec],
        [Codec::H264, Codec::TrueHd, Codec::Ac3]
    );
    assert_eq!(t[1].pid, t[2].pid);
    assert!(t[2].truehd_core && !t[1].truehd_core);
    assert_eq!(t[1].language.as_deref(), Some("eng"));
    assert_eq!(t[2].language, None);
    assert_eq!((t[1].sample_rate, t[1].channels), (48000, 2));
    assert_eq!((t[2].start_time, t[2].duration), (132720, 161280));
    let pk = read_all(&mut d);
    let (thd, core) = (of(&pk, 1), of(&pk, 2));
    assert_eq!((thd.len(), core.len()), (2400, 63));
    assert_eq!(thd.iter().filter(|p| p.key).count(), 150);
    assert_eq!((bytes(&thd), bytes(&core)), (70120, 16128));
    assert_eq!(
        (thd[0].pts, thd[0].pos, thd[1].pts, thd[1].pos),
        (133200, 4224, 133275, -1)
    );
    assert_eq!((core[0].pts, core[0].pos), (132720, 20544));
}

#[test]
fn start_near_the_wrap_is_negative() {
    let mut d = open(fixture("ts_wrap.ts"), false);
    assert_eq!(d.format().start_time, -120512);
    assert_eq!(d.tracks()[0].start_time, -118592);
    let pk = read_all(&mut d);
    let v = of(&pk, 0);
    assert_eq!((v[0].pts, v[1].pts), (-118592, -107792));
    // The wrap happens inside the clip: timestamps keep counting past 0.
    assert!(v.last().unwrap().pts > 0);
    assert!(v.windows(2).all(|w| w[1].dts > w[0].dts));
}

#[test]
fn access_units_cut_from_merged_and_straddling_pes() {
    let base = read_all(&mut open(fixture("ts_h264_aac.ts"), false));
    let bv = of(&base, 0);
    for (name, nopts) in [("ts_au_merge3.ts", 33), ("ts_au_straddle.ts", 1)] {
        let pk = read_all(&mut open(fixture(name), false));
        let v = of(&pk, 0);
        assert_eq!(v.len(), bv.len(), "{name}");
        for (x, y) in v.iter().zip(&bv) {
            assert_eq!(x.data, y.data, "{name}");
            assert_eq!(x.key, y.key, "{name}");
            assert_eq!(x.duration, 3600, "{name}");
            if x.pts != NOPTS {
                assert_eq!((x.pts, x.dts), (y.pts, y.dts), "{name}");
            } else {
                assert_eq!((x.dts, x.pos), (NOPTS, -1), "{name}");
            }
        }
        assert_eq!(v.iter().filter(|p| p.pts == NOPTS).count(), nopts, "{name}");
        assert_eq!(of(&pk, 1).len(), 95, "{name}");
    }
}

#[test]
fn forward_only_reads_the_same_packets_without_going_back() {
    for name in [
        "ts_h264_aac.ts",
        "ts_hevc_ac3.ts",
        "m2ts_h264_ac3.m2ts",
        "m2ts_truehd_core.m2ts",
        "ts_wrap.ts",
        "ts_au_merge3.ts",
    ] {
        let seekable = read_all(&mut open(fixture(name), false));
        let mut d = open(fixture(name), true);
        let f = d.format();
        assert!(f.forward_only, "{name}");
        assert_eq!(f.duration, NOPTS, "{name}");
        assert!(d.tracks().iter().all(|t| t.duration == NOPTS), "{name}");
        assert_eq!(read_all(&mut d), seekable, "{name}");
        assert!(!d.source().backward, "{name}");
        assert!(matches!(
            d.seek(None, 0, SeekMode::Backward),
            Err(Error::Seek)
        ));
        assert!(!d.source().backward, "{name}");
    }
}

/// Offsets of the transport packets of `pid` in a 188-byte stream: (offset, pusi).
fn ts_packets(data: &[u8], pid: u16) -> Vec<(usize, bool)> {
    (0..data.len() / 188)
        .map(|i| i * 188)
        .filter(|&o| (((data[o + 1] & 0x1F) as u16) << 8 | data[o + 2] as u16) == pid)
        .map(|o| (o, data[o + 1] & 0x40 != 0))
        .collect()
}

#[test]
fn continuity_gap_flags_one_packet_corrupt() {
    let mut data = fixture("ts_h264_aac.ts");
    let vid = ts_packets(&data, 0x100);
    // A continuation packet in the middle of the clip: skip one counter value.
    let (o, _) = vid[vid.len() / 2..]
        .iter()
        .copied()
        .find(|&(_, pusi)| !pusi)
        .unwrap();
    let after: Vec<usize> = vid.iter().map(|&(x, _)| x).filter(|&x| x >= o).collect();
    for x in after {
        data[x + 3] = (data[x + 3] & 0xF0) | ((data[x + 3] + 1) & 0x0F);
    }
    let pk = read_all(&mut open(data, false));
    let bad: Vec<&Pk> = pk.iter().filter(|p| p.corrupt).collect();
    assert_eq!(bad.len(), 1);
    assert_eq!(bad[0].track, 0);
    assert_eq!(of(&pk, 0).len(), 50);
}

#[test]
fn oversized_pes_is_dropped_with_a_limit_error_and_reading_goes_on() {
    let opts = Options {
        max_packet_bytes: 1000,
        ..Options::default()
    };
    // The keyframes (about 1.8 KB) are over the limit, the other frames are not. A PES dropped
    // during the probe does not fail open.
    let mut d = TsDemuxer::open(Mem::new(fixture("ts_h264_aac.ts"), false), opts).expect("open");
    let mut limits = 0;
    let mut video = 0;
    let mut audio = 0;
    loop {
        match d.read_packet() {
            Ok(Some(p)) if p.track == 0 => {
                assert!(p.data.len() <= 1000);
                video += 1;
            }
            Ok(Some(_)) => audio += 1,
            Ok(None) => break,
            Err(Error::Limit) => limits += 1,
            Err(e) => panic!("{e}"),
        }
    }
    // The clip is short enough for the probe to cover it, so the drops happen inside open
    // (silently) and none reach read_packet here: the 5 keyframes and the audio PES over 1000
    // bytes are gone, everything else is intact.
    assert_eq!((limits, video), (0, 45));
    assert!(audio > 0 && audio < 95, "{audio}");
}

#[test]
fn seek_lands_on_the_first_or_last_timestamped_packet_around_the_target() {
    for name in [
        "ts_h264_aac.ts",
        "ts_hevc_ac3.ts",
        "m2ts_h264_ac3.m2ts",
        "m2ts_truehd_core.m2ts",
        "ts_wrap.ts",
    ] {
        let all = read_all(&mut open(fixture(name), false));
        // FFmpeg's search probes for packets of the track that carry a dts and a position.
        let probed: Vec<i64> = of(&all, 0)
            .iter()
            .filter(|p| p.dts != NOPTS && p.pos >= 0)
            .map(|p| p.dts)
            .collect();
        let mut d = open(fixture(name), false);
        let start = d.tracks()[0].start_time;
        // Before the start, mid-GOP, exactly on a packet, past the end.
        for target in [
            start - 9000,
            start + 50_000,
            probed[7],
            start + 117_000,
            start + 900_000,
        ] {
            for mode in [SeekMode::Forward, SeekMode::Backward] {
                d.seek(None, target, mode).unwrap();
                let after = read_all(&mut d);
                let want = match mode {
                    SeekMode::Forward => probed.iter().copied().find(|&t| t >= target),
                    SeekMode::Backward => probed.iter().copied().rev().find(|&t| t <= target),
                }
                .unwrap_or(if target < probed[0] {
                    probed[0]
                } else {
                    *probed.last().unwrap()
                });
                let v = of(&after, 0);
                let first = v.iter().find(|p| p.dts != NOPTS).unwrap();
                assert_eq!(first.dts, want, "{name} {target} {mode:?}");
                // From the landing point on, the video is the same as in a straight read; nothing is dropped.
                let tail = of(&all, 0);
                let at = tail.iter().position(|p| p.dts == first.dts).unwrap();
                let k = v.iter().position(|p| p.dts == first.dts).unwrap();
                assert_eq!(v.len() - k, tail.len() - at, "{name} {target}");
                assert!(
                    v[k..]
                        .iter()
                        .zip(&tail[at..])
                        .all(|(x, y)| x.data == y.data)
                );
            }
        }
        assert_eq!(d.stats().dropped, 0, "{name}");
    }
}

#[test]
fn forward_seek_lands_on_the_first_pes_at_or_after_the_target() {
    let mut d = open(fixture("ts_h264_aac.ts"), false);
    let start = d.tracks()[0].start_time;
    let target = start + 50_000;
    d.seek(Some(0), target, SeekMode::Forward).unwrap();
    let after = read_all(&mut d);
    let v = of(&after, 0);
    assert!(v[0].dts >= target && v[0].dts < target + 3600 * 3);
    // Seeking again after a partial read starts over cleanly: back to the start, the packets are the straight
    // read's from the first video packet's transport packet on (two audio frames before it are not read again).
    d.seek(Some(0), start, SeekMode::Backward).unwrap();
    let again = read_all(&mut d);
    let all = read_all(&mut open(fixture("ts_h264_aac.ts"), false));
    assert_eq!(again.len(), 143);
    assert!(
        again
            .iter()
            .zip(&all[all.len() - again.len()..])
            .all(|(x, y)| x.data == y.data && x.pts == y.pts)
    );
    assert!(matches!(
        d.seek(Some(9), 0, SeekMode::Forward),
        Err(Error::Data(_))
    ));
}

#[test]
fn not_a_transport_stream() {
    for data in [
        Vec::new(),
        vec![0x47; 100],
        b"RIFF....WAVEfmt ".repeat(1000),
    ] {
        assert!(matches!(
            TsDemuxer::open(Mem::new(data, false), Options::default()),
            Err(Error::Data(_))
        ));
    }
    // Sync bytes but no PAT/PMT: no streams.
    let mut null = vec![0u8; 188 * 50];
    for p in null.chunks_mut(188) {
        p[..4].copy_from_slice(&[0x47, 0x1F, 0xFF, 0x10]);
    }
    assert!(matches!(
        TsDemuxer::open(Mem::new(null, false), Options::default()),
        Err(Error::Data(_))
    ));
}

#[test]
fn garbage_tails_end_the_stream() {
    // Research fuzz run 1 found a hang in resync when the bytes left were exactly one packet;
    // the input file was not kept, so this covers the lengths around it.
    let data = fixture("ts_h264_aac.ts");
    let head = &data[..188 * 120];
    for len in [1, 187, 188, 189, 375, 376, 377, 4096] {
        for fill in [0u8, 0x47] {
            let mut d = head.to_vec();
            d.extend(std::iter::repeat_n(fill, len));
            for forward in [false, true] {
                let mut t = open(d.clone(), forward);
                let n = read_all(&mut t).len();
                assert!(n > 0, "{len} {fill} {forward}");
            }
        }
    }
}

#[test]
fn lpcm_with_a_reserved_channel_assignment_is_not_a_division_by_zero() {
    // Research fuzz run 2: a reserved Blu-ray LPCM channel assignment gave 0 channels and a
    // division by zero in the duration. The crash input was not kept; this rebuilds the case: the
    // M2TS clip's AC-3 PID turned into LPCM (stream type 0x80) with assignment 0 in every PES.
    assert_eq!(es::pcm_bluray_header(&[0, 0, 0x01, 0x40]), None);
    assert_eq!(es::pcm_bluray_header(&[0, 0, 0x21, 0x40]), None);
    assert_eq!(es::pcm_bluray_header(&[0, 0, 0xC1, 0x40]), None);
    assert_eq!(
        es::pcm_bluray_header(&[0, 0, 0x31, 0x40]),
        Some((48000, 2, 16))
    );
    let mut data = fixture("m2ts_h264_ac3.m2ts");
    let units = data.len() / 192;
    for i in 0..units {
        let o = i * 192 + 4;
        let p = &mut data[o..o + 188];
        let pid = (((p[1] & 0x1F) as u16) << 8) | p[2] as u16;
        let pusi = p[1] & 0x40 != 0;
        let afc = (p[3] >> 4) & 3;
        let mut off = 4 + if afc & 2 != 0 { 1 + p[4] as usize } else { 0 };
        if pid == 0x100 && pusi {
            // PMT: AC-3 (0x81) becomes LPCM (0x80); the CRC is recomputed.
            off += 1 + p[off] as usize;
            let len = 3 + ((((p[off + 1] & 0x0F) as usize) << 8) | p[off + 2] as usize);
            let sec = &mut p[off..off + len];
            let pil = (((sec[10] & 0x0F) as usize) << 8) | sec[11] as usize;
            let mut i = 12 + pil;
            while i + 5 <= len - 4 {
                if sec[i] == 0x81 {
                    sec[i] = 0x80;
                }
                i += 5 + ((((sec[i + 3] & 0x0F) as usize) << 8) | sec[i + 4] as usize);
            }
            let crc = crc32_mpeg(&sec[..len - 4]);
            sec[len - 4..].copy_from_slice(&crc.to_be_bytes());
        } else if pid == 0x1100 && pusi {
            let h = pes_header(&p[off..]).unwrap();
            let pl = off + h.payload;
            p[pl + 2] = 0x01; // assignment 0, 48 kHz
            p[pl + 3] = 0x40; // 16 bits
        }
    }
    let mut d = open(data, false);
    assert_eq!(d.tracks()[1].codec, Codec::PcmBluray);
    let pk = read_all(&mut d);
    let a = of(&pk, 1);
    assert!(!a.is_empty());
    assert!(a.iter().all(|p| p.duration == 0));
}

#[test]
fn packet_size_sniffing() {
    for (size, pre) in [(188usize, 0usize), (192, 4), (204, 0)] {
        let mut d = vec![0u8; size * 8 + 7];
        for k in 0..8 {
            d[7 + k * size + pre] = 0x47;
        }
        assert_eq!(sniff(&d), Some((size as u64, pre as u64, 7)), "{size}");
    }
    assert_eq!(sniff(&[0x47; 3]), None);
}

#[test]
fn pes_header_fields() {
    // PTS + DTS, PES extension with stream_id_extension 0x76 (Blu-ray AC-3 core).
    let mut h = vec![0, 0, 1, 0xFD, 0, 0, 0x80, 0xC1, 13];
    h.extend([0x31, 0, 1, 0, 1]); // pts 0 (marker bits)
    h.extend([0x11, 0, 1, 0, 3]); // dts 1
    h.extend([0x01, 0x81, 0x76]);
    h.push(0xAB);
    let p = pes_header(&h).unwrap();
    assert_eq!((p.stream_id, p.pts, p.dts, p.ext), (0xFD, 0, 1, Some(0x76)));
    assert_eq!(h[p.payload], 0xAB);
    // Padding stream: no header extension.
    assert_eq!(pes_header(&[0, 0, 1, 0xBE, 0, 0]).unwrap().payload, 6);
    assert!(pes_header(&[0, 0, 1, 0xE0, 0, 0, 0x80, 0x80, 40]).is_none());
}

#[test]
fn timestamp_wrap_rules() {
    let mut p = parser::Parser::new(1 << 20, 1 << 26);
    // First timestamp far from the wrap: later values past it get + 2^33.
    assert_eq!(p.unwrap_ts(1 << 32), 1 << 32);
    assert_eq!(p.unwrap_ts((1 << 32) - 9000), (1 << 32) - 9000);
    // A jump back by more than half the range is a wrap.
    assert_eq!(p.unwrap_ts(5), 5 + (1 << 33));
    let mut p = parser::Parser::new(1 << 20, 1 << 26);
    let near = (1i64 << 33) - 90000 * 10;
    assert_eq!(p.unwrap_ts(near), near - (1 << 33));
    assert_eq!(p.unwrap_ts(100), 100);
    let mut p = parser::Parser::new(1 << 20, 1 << 26);
    let late = (1i64 << 33) - 90000 * 100;
    assert_eq!(p.unwrap_ts(late), late);
    assert_eq!(p.unwrap_ts(100), 100 + (1 << 33));
    assert_eq!(p.unwrap_ts(NOPTS), NOPTS);
}

#[test]
fn oversized_pes_while_reading_is_a_limit_error() {
    let mut d = open(fixture("ts_h264_aac.ts"), false);
    d.parser.max_pes = 1000;
    let (mut limits, mut video) = (0, 0);
    loop {
        match d.read_packet() {
            Ok(Some(p)) => video += usize::from(p.track == 0),
            Ok(None) => break,
            Err(Error::Limit) => limits += 1,
            Err(e) => panic!("{e}"),
        }
    }
    // Packets queued by the probe still come out; every later keyframe is dropped with an error.
    assert!(limits >= 1);
    assert!(video < 50 && video > 0);
}

// ---------------------------------------------------------------- synthetic streams (review fixes)

/// A minimal TS muxer for hand-built streams (also used by the shared layer's tests).
pub(crate) struct Mux {
    pub(crate) out: Vec<u8>,
    cc: Vec<u8>,
}

impl Mux {
    pub(crate) fn new() -> Self {
        Self {
            out: Vec::new(),
            cc: vec![0; 8192],
        }
    }

    /// One transport packet; `data` at most 184 bytes (182 with `rai`), the rest stuffed.
    fn packet(&mut self, pid: u16, pusi: bool, rai: bool, data: &[u8]) {
        let cc = self.cc[pid as usize];
        self.cc[pid as usize] = (cc + 1) & 0x0F;
        let mut p = vec![0x47, (u8::from(pusi) << 6) | (pid >> 8) as u8, pid as u8];
        if data.len() < 184 || rai {
            p.push(0x30 | cc);
            let af = 183 - data.len();
            p.push(af as u8);
            if af > 0 {
                p.push(if rai { 0x40 } else { 0 });
                p.resize(p.len() + af - 1, 0xFF);
            }
        } else {
            p.push(0x10 | cc);
        }
        p.extend_from_slice(data);
        assert_eq!(p.len(), 188);
        self.out.extend(p);
    }

    /// A payload split over packets of `pid` (PSI: give it with the pointer field).
    pub(crate) fn stream(&mut self, pid: u16, mut data: &[u8], rai: bool) {
        let mut first = true;
        while !data.is_empty() || first {
            let room = if first && rai { 182 } else { 184 };
            let n = data.len().min(room);
            self.packet(pid, first, first && rai, &data[..n]);
            data = &data[n..];
            first = false;
        }
    }

    pub(crate) fn section(&mut self, pid: u16, sec: &[u8]) {
        let mut d = vec![0];
        d.extend_from_slice(sec);
        self.stream(pid, &d, false);
    }
}

fn section(table: u8, ext: u16, version: u8, body: &[u8]) -> Vec<u8> {
    let len = 5 + body.len() + 4;
    let mut s = vec![
        table,
        0xB0 | (len >> 8) as u8,
        len as u8,
        (ext >> 8) as u8,
        ext as u8,
        0xC1 | (version << 1),
        0,
        0,
    ];
    s.extend_from_slice(body);
    let crc = crc32_mpeg(&s);
    s.extend(crc.to_be_bytes());
    s
}

pub(crate) fn pat(programs: &[(u16, u16)]) -> Vec<u8> {
    let mut b = Vec::new();
    for &(num, pid) in programs {
        b.extend([
            (num >> 8) as u8,
            num as u8,
            0xE0 | (pid >> 8) as u8,
            pid as u8,
        ]);
    }
    section(0, 1, 0, &b)
}

/// A PMT whose streams carry descriptors: (stream_type, PID, descriptor loop bytes).
pub(crate) fn pmt_desc(program: u16, streams: &[(u8, u16, &[u8])]) -> Vec<u8> {
    let pcr = streams.first().map_or(0x1FFF, |s| s.1);
    let mut b = vec![0xE0 | (pcr >> 8) as u8, pcr as u8, 0xF0, 0];
    for &(st, pid, d) in streams {
        b.extend([
            st,
            0xE0 | (pid >> 8) as u8,
            pid as u8,
            0xF0 | (d.len() >> 8) as u8,
            d.len() as u8,
        ]);
        b.extend_from_slice(d);
    }
    section(2, program, 0, &b)
}

fn pmt(program: u16, version: u8, streams: &[(u8, u16)]) -> Vec<u8> {
    let pcr = streams.first().map_or(0x1FFF, |s| s.1);
    let mut b = vec![0xE0 | (pcr >> 8) as u8, pcr as u8, 0xF0, 0];
    for &(st, pid) in streams {
        b.extend([st, 0xE0 | (pid >> 8) as u8, pid as u8, 0xF0, 0]);
    }
    section(2, program, version, &b)
}

fn ts_bytes(prefix: u8, v: i64) -> [u8; 5] {
    [
        (prefix << 4) | (((v >> 29) & 0x0E) as u8) | 1,
        (v >> 22) as u8,
        ((v >> 14) as u8 & 0xFE) | 1,
        (v >> 7) as u8,
        ((v << 1) as u8) | 1,
    ]
}

/// A PES with a pts (= dts); `bounded` writes its length, else 0 (open-ended video PES).
pub(crate) fn pes(sid: u8, pts: i64, body: &[u8], bounded: bool) -> Vec<u8> {
    let len = 3 + 5 + body.len();
    let len = if bounded && len <= 0xFFFF { len } else { 0 };
    let mut p = vec![0, 0, 1, sid, (len >> 8) as u8, len as u8, 0x80, 0x80, 5];
    p.extend(ts_bytes(2, pts));
    p.extend_from_slice(body);
    p
}

fn open_with(data: Vec<u8>, opts: Options) -> Result<TsDemuxer<Mem>, Error> {
    TsDemuxer::open(Mem::new(data, false), opts)
}

#[test]
fn short_pmt_section_with_a_valid_crc_is_skipped() {
    // section_length 9: nothing after the PCR PID, not even program_info_length.
    let mut short = vec![2, 0xB0, 9, 0, 1, 0xC1, 0, 0, 0xE1];
    let crc = crc32_mpeg(&short);
    short.extend(crc.to_be_bytes());
    let mut m = Mux::new();
    m.section(0, &pat(&[(1, 0x1000)]));
    m.section(0x1000, &short);
    for k in 0..20 {
        m.stream(
            0x100,
            &pes(0xE0, 90000 + k * 3600, &[0x55; 300], false),
            false,
        );
    }
    assert!(matches!(
        open_with(m.out, Options::default()),
        Err(Error::Data(_))
    ));

    // The same section as a new PMT version in the tail (read by the duration estimate).
    let mut m = Mux::new();
    m.section(0, &pat(&[(1, 0x1000)]));
    m.section(0x1000, &pmt(1, 0, &[(0x02, 0x100)]));
    for k in 0..2000 {
        m.stream(
            0x100,
            &pes(0xE0, 90000 + k * 3600, &[0x55; 300], false),
            false,
        );
    }
    short[5] = 0xC1 | (1 << 1);
    let n = short.len();
    let crc = crc32_mpeg(&short[..n - 4]);
    short[n - 4..].copy_from_slice(&crc.to_be_bytes());
    m.section(0x1000, &short);
    for k in 2000..2010 {
        m.stream(
            0x100,
            &pes(0xE0, 90000 + k * 3600, &[0x55; 300], false),
            false,
        );
    }
    let mut d = open_with(m.out, Options::default()).expect("open");
    assert_eq!(d.tracks().len(), 1);
    assert!(d.format().duration > 0);
    assert_eq!(read_all(&mut d).len(), 2010);
}

#[test]
fn many_open_ended_pes_stay_inside_the_total_budget() {
    // 20 MPEG-2 video PIDs, each an open-ended PES of about 130 KB, interleaved: 2.6 MB in
    // assembly at once against a 1 MiB budget.
    let pids: Vec<u16> = (0..20).map(|i| 0x100 + i).collect();
    let streams: Vec<(u8, u16)> = pids.iter().map(|&p| (0x02, p)).collect();
    let mut m = Mux::new();
    m.section(0, &pat(&[(1, 0x1000)]));
    m.section(0x1000, &pmt(1, 0, &streams));
    for round in 0..3i64 {
        for &p in &pids {
            m.packet(
                p,
                true,
                false,
                &pes(0xE0, 90000 + round * 3600, &[0x55; 170], false),
            );
        }
        for _ in 0..700 {
            for &p in &pids {
                m.packet(p, false, false, &[0x55; 184]);
            }
        }
    }
    let max = 1 << 20;
    let opts = Options {
        max_buffered_bytes: max,
        ..Options::default()
    };
    let mut d = open_with(m.out, opts).expect("open");
    assert!(d.parser.budget.live <= max);
    let (mut packets, mut limits) = (0, 0);
    loop {
        match d.read_packet() {
            Ok(Some(_)) => packets += 1,
            Ok(None) => break,
            Err(Error::Limit) => limits += 1,
            Err(e) => panic!("{e}"),
        }
        assert!(d.parser.budget.live <= max, "{}", d.parser.budget.live);
    }
    // Without a total budget all 60 PES would come out; with it only the few that fit.
    assert!(packets < 60, "{packets}");
    let _ = limits;
}

#[test]
fn a_large_pes_buffer_shrinks_back_once_done() {
    let mut m = Mux::new();
    m.section(0, &pat(&[(1, 0x1000)]));
    m.section(0x1000, &pmt(1, 0, &[(0x02, 0x100)]));
    m.packet(0x100, true, false, &pes(0xE0, 90000, &[0x55; 170], false));
    for _ in 0..(3 << 20) / 184 {
        m.packet(0x100, false, false, &[0x55; 184]);
    }
    for k in 1..6 {
        m.stream(
            0x100,
            &pes(0xE0, 90000 + k * 3600, &[0x55; 300], false),
            false,
        );
    }
    let mut d = open(m.out, false);
    let pk = read_all(&mut d);
    assert_eq!(pk.len(), 6);
    assert!(pk[0].data.len() > 3_000_000);
    assert!(
        d.parser.budget.live <= parser::KEEP_CAP + (64 << 10),
        "{}",
        d.parser.budget.live
    );
}

/// Open-GOP H.264 as broadcast sends it: no IDR at all, random_access_indicator on every 10th
/// PES (with SPS/PPS), one access unit per PES, 3600 apart.
fn open_gop_h264(count: i64) -> Vec<u8> {
    const AUD: &[u8] = &[0, 0, 0, 1, 9, 0xF0];
    const SPS: &[u8] = &[0, 0, 0, 1, 0x67, 0x42, 0, 0x1E, 0x95, 0xA8];
    const PPS: &[u8] = &[0, 0, 0, 1, 0x68, 0xCE, 0x38, 0x80];
    const SLICE: &[u8] = &[0, 0, 0, 1, 0x41, 0x9A, 0x55, 0x55, 0x55, 0x55];
    let mut m = Mux::new();
    m.section(0, &pat(&[(1, 0x1000)]));
    m.section(0x1000, &pmt(1, 0, &[(0x1B, 0x100)]));
    for k in 0..count {
        let rai = k % 10 == 0;
        let mut au = AUD.to_vec();
        if rai {
            au.extend_from_slice(SPS);
            au.extend_from_slice(PPS);
        }
        au.extend_from_slice(SLICE);
        au.resize(au.len() + 400, 0x55);
        m.stream(0x100, &pes(0xE0, 90000 + k * 3600, &au, false), rai);
    }
    m.out
}

#[test]
fn seek_without_keyframes_lands_on_the_target_and_drops_nothing() {
    let mut d = open(open_gop_h264(400), false);
    let all = read_all(&mut open(open_gop_h264(400), false));
    assert!(all.iter().all(|p| !p.key));
    let target = 90000 + 125 * 3600;
    d.seek(None, target, SeekMode::Backward).unwrap();
    let after = read_all(&mut d);
    assert_eq!(after[0].pts, target);
    assert_eq!(after.len(), 400 - 125);
    d.seek(None, target + 1, SeekMode::Forward).unwrap();
    let after = read_all(&mut d);
    assert_eq!(after[0].pts, target + 3600);
    assert_eq!(d.stats().dropped, 0);
}

#[test]
fn seek_without_a_known_size_is_an_error() {
    let mut src = Mem::new(fixture("ts_h264_aac.ts"), false);
    src.hide_size = true;
    let mut d = TsDemuxer::open(src, Options::default()).expect("open");
    assert_eq!(d.format().duration, NOPTS);
    assert!(matches!(
        d.seek(None, 200_000, SeekMode::Backward),
        Err(Error::Seek)
    ));
    assert!(matches!(
        d.seek(Some(0), 200_000, SeekMode::Forward),
        Err(Error::Seek)
    ));
    // Reading goes on from where it was.
    assert_eq!(read_all(&mut d).len(), 145);
}

#[test]
fn pat_keeps_at_most_64_programs() {
    let programs: Vec<(u16, u16)> = (1..=200).map(|n| (n, 0x1000 + n)).collect();
    let mut m = Mux::new();
    m.section(0, &pat(&programs));
    // Program 1 is kept, program 200 is past the cap: its stream never appears.
    m.section(0x1001, &pmt(1, 0, &[(0x02, 0x100)]));
    m.section(0x1000 + 200, &pmt(200, 0, &[(0x02, 0x200)]));
    for k in 0..10 {
        m.stream(
            0x100,
            &pes(0xE0, 90000 + k * 3600, &[0x55; 300], false),
            false,
        );
        m.stream(
            0x200,
            &pes(0xE0, 90000 + k * 3600, &[0x55; 300], false),
            false,
        );
    }
    let d = open(m.out, false);
    assert_eq!(d.parser.program_count(), 64);
    assert_eq!(d.tracks().len(), 1);
    assert_eq!(d.tracks()[0].pid, 0x100);
}

#[test]
fn the_tail_parse_keeps_a_pending_limit_error() {
    let mut d = open(fixture("ts_h264_aac.ts"), false);
    d.parser.error = Some(parser::ParseError::Limit);
    d.estimate_duration().unwrap();
    // Reported once, after the packets already queued before it.
    let (mut packets, mut limits) = (0, 0);
    loop {
        match d.read_packet() {
            Ok(Some(_)) => packets += 1,
            Ok(None) => break,
            Err(Error::Limit) => limits += 1,
            Err(e) => panic!("{e}"),
        }
    }
    assert_eq!((limits, packets), (1, 145));
}

#[test]
fn ffmpeg_frame_arithmetic() {
    use super::parser::{add_stable, std_frame_dur};
    // av_add_stable with 44.1 kHz AAC frames (ffprobe on ts_ms_jitter_aac44.ts).
    let mut ts = 129960;
    let mut got = Vec::new();
    for _ in 0..5 {
        ts = add_stable(ts, 1024, 44100);
        got.push(ts);
    }
    assert_eq!(got, [132050, 134140, 136230, 138320, 140409]);
    assert_eq!(add_stable(1000, 1152, 48000), 1000 + 2160);
    // r_frame_rate: 2999/3000 jitter and 2970/3060 millisecond steps are 30 fps; 23.976 rounds down; a PES of
    // seven frames keeps its step.
    assert_eq!(std_frame_dur(2999, 2999 * 3 + 3000 * 3, 6), 3000);
    assert_eq!(std_frame_dur(2970, 2970 * 2 + 3060, 3), 3000);
    assert_eq!(std_frame_dur(3753, 3753 * 2 + 3754 * 2, 4), 3753);
    assert_eq!(std_frame_dur(21000, 21000 * 4, 4), 21000);
}

/// FFmpeg's H.264 key frames: IDR, or a slice after a recovery-point SEI; HEVC: IRAP pictures.
#[test]
fn video_key_follows_the_parsers() {
    use super::es::{mlp_major_sync, video_key};
    let aud = [0, 0, 0, 1, 9, 0x10];
    let i_slice = [0, 0, 0, 1, 0x41, 0x88, 0x84];
    // SEI: buffering period (type 0, 1 byte), recovery point (type 6, 1 byte), trailing bits.
    let sei_rp = [0, 0, 0, 1, 6, 0, 1, 0xC0, 6, 1, 0x84, 0x80];
    let sei_bp = [0, 0, 0, 1, 6, 0, 1, 0xC0, 0x80];
    assert!(video_key(
        Codec::H264,
        &[&aud[..], &sei_rp, &i_slice].concat()
    ));
    assert!(!video_key(
        Codec::H264,
        &[&aud[..], &sei_bp, &i_slice].concat()
    ));
    assert!(!video_key(Codec::H264, &[&aud[..], &i_slice].concat()));
    // A recovery point after the first slice does not count.
    assert!(!video_key(
        Codec::H264,
        &[&aud[..], &i_slice, &sei_rp].concat()
    ));
    assert!(video_key(
        Codec::H264,
        &[&aud[..], &[0, 0, 0, 1, 0x65, 0x88]].concat()
    ));
    // HEVC CRA (21) and reserved IRAP 22/23 are key, RASL (8) is not.
    assert!(video_key(Codec::Hevc, &[0, 0, 0, 1, 21 << 1, 1, 0x80]));
    assert!(video_key(Codec::Hevc, &[0, 0, 0, 1, 23 << 1, 1, 0x80]));
    assert!(!video_key(Codec::Hevc, &[0, 0, 0, 1, 8 << 1, 1, 0x80]));
    assert!(mlp_major_sync(&[0x10, 0x10, 0, 0, 0xF8, 0x72, 0x6F, 0xBA]));
    assert!(mlp_major_sync(&[0x10, 0x10, 0, 0, 0xF8, 0x72, 0x6F, 0xBB]));
    assert!(!mlp_major_sync(&[0x10, 0x10, 0, 0, 0xF8, 0x72, 0x6F]));
}

/// After a seek, TrueHD frames up to the first major sync are dropped and the major-sync frame takes the first
/// one's pts and pos (M2TS fixture, against FFmpeg 9.1's packets in seek3.tsv as well).
#[test]
fn truehd_after_a_seek_waits_for_a_major_sync() {
    let all = read_all(&mut open(fixture("m2ts_truehd_core.m2ts"), false));
    let mut d = open(fixture("m2ts_truehd_core.m2ts"), false);
    d.seek(Some(0), 178200, SeekMode::Forward).unwrap();
    let after = read_all(&mut d);
    let t: Vec<&Pk> = of(&after, 1);
    assert!(super::es::mlp_major_sync(&t[0].data));
    assert!(t[0].pos >= 0);
    // In the straight read, the frame at that pts is another, not a major sync, and the sync frame comes later.
    let same = of(&all, 1).into_iter().find(|p| p.pts == t[0].pts).unwrap();
    assert_ne!(same.data, t[0].data);
    assert_eq!(t[1].pts, t[0].pts + t[0].duration);
}

/// A/52 Table 5.18 at 32 kHz: a 192 kbit/s frame is 576 words, 1152 bytes, the odd frmsizecod the same.
#[test]
fn ac3_frame_sizes_at_32_khz() {
    for (code, words) in [(0u8, 96), (1, 96), (20, 576), (21, 576), (37, 1920)] {
        let head = [0x0B, 0x77, 0, 0, 0x80 | code, 8 << 3, 0x40, 0, 0, 0];
        let es::Probe::Frame(f) = es::audio_frame(es::Codec::Ac3, &head) else {
            panic!("{code}");
        };
        assert_eq!(
            (f.len, f.rate, f.samples),
            (words * 2, 32000, 1536),
            "{code}"
        );
    }
}

/// Audio whose stream type alone doesn't say what it is: the registration or Opus descriptor does, or the first
/// frame of a Blu-ray type without Blu-ray's registration; otherwise it stays data.
#[test]
fn audio_under_private_stream_types() {
    // A DTS core frame of 512 bytes: 512 samples, 48 kHz, stereo.
    let mut dts = vec![0x7F, 0xFE, 0x80, 0x01, 0xFC, 0x3C, 0x1F, 0xF0, 0xB5, 0x40];
    dts.resize(512, 0);
    // AC-3 at 48 kHz, 32 kbit/s: 128 bytes.
    let mut ac3 = vec![0x0B, 0x77, 0, 0, 0, 8 << 3, 0x40, 0];
    ac3.resize(128, 0);
    let mut truehd = vec![0xA0, 32, 0, 0, 0xF8, 0x72, 0x6F, 0xBA];
    truehd.resize(64, 0);
    let mut junk = vec![0x55; 512];
    junk[..4].copy_from_slice(&[0x7F, 0xFE, 0, 0]);
    let opus = [
        &[0x7F, 0xE0, 255, 5][..],
        &[0xFC; 260],
        &[0x7F, 0xF0, 3, 0, 9, 0xFC, 1, 2],
    ]
    .concat();
    let reg = |x: &[u8; 4]| [&[5, 4][..], x].concat();
    let opus_desc = [reg(b"Opus"), vec![0x7F, 2, 0x80, 2]].concat();
    // (type, descriptors, PES payload, codec, the packets' sizes and durations)
    type Case<'a> = (u8, Vec<u8>, Vec<u8>, &'a str, Vec<(usize, i64)>);
    let cases: Vec<Case> = vec![
        (0x82, vec![], dts.clone(), "dts", vec![(512, 960)]),
        (0x8A, vec![], dts.clone(), "dts", vec![(512, 960)]),
        (0x82, vec![], junk.clone(), "bin_data", vec![(512, 0)]),
        (0x86, vec![], dts.clone(), "bin_data", vec![(512, 0)]),
        (0x83, vec![], truehd.clone(), "truehd", vec![(64, 75)]),
        (0x83, vec![], junk, "bin_data", vec![(512, 0)]),
        (0x90, reg(b"AC-3"), ac3, "ac3", vec![(128, 2880)]),
        (0xA5, reg(b"DTS1"), dts, "dts", vec![(512, 960)]),
        (
            0x06,
            opus_desc,
            opus.clone(),
            "opus",
            vec![(260, 1800), (3, 1800)],
        ),
        // Opus whose channels are not known.
        (0x06, reg(b"Opus"), opus, "bin_data", vec![(272, 0)]),
    ];
    for (st, desc, body, codec, want) in cases {
        let mut m = Mux::new();
        m.section(0, &pat(&[(1, 0x1000)]));
        m.section(
            0x1000,
            &pmt_desc(1, &[(0x02, 0x100, &[]), (st, 0x101, &desc)]),
        );
        for k in 0..10 {
            m.stream(
                0x100,
                &pes(0xE0, 90000 + k * 3600, &[0x55; 300], false),
                false,
            );
            m.stream(0x101, &pes(0xBD, 90000 + k * 3600, &body, true), false);
        }
        let mut d = open(m.out, false);
        let t = &d.tracks()[1];
        assert_eq!(t.codec.name(), codec, "{st:#x}");
        if codec == "opus" {
            let head = b"OpusHead\x01\x02\0\0\x80\xBB\0\0\0\0\0";
            assert_eq!(t.extradata.as_deref(), Some(&head[..]));
            assert_eq!((t.sample_rate, t.channels), (48000, 2));
        }
        let mut got = Vec::new();
        while let Some(p) = d.read_packet().unwrap() {
            if p.track == 1 {
                got.push((p.data.len(), p.duration));
            }
        }
        assert_eq!(got.len(), want.len() * 10, "{st:#x}");
        assert_eq!(got[..want.len()], want, "{st:#x}");
    }
    for code in 0..=8 {
        let (x, channels) = es::opus_head(code).unwrap();
        assert_eq!(x[9] as u32, channels);
        assert_eq!(
            x.len(),
            if matches!(code, 1 | 2) {
                19
            } else {
                21 + channels as usize
            }
        );
    }
    assert!(es::opus_head(9).is_none() && es::opus_head(0x82).is_none());
}
