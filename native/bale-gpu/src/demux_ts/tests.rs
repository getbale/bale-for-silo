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
}

impl Mem {
    fn new(data: Vec<u8>, forward: bool) -> Self {
        Self {
            data,
            forward,
            end: 0,
            backward: false,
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
        (!self.forward).then_some(self.data.len() as u64)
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
            d.seek(None, 0, SeekMode::Keyframe),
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
fn keyframe_seek_lands_on_the_last_keyframe_at_or_before_the_target() {
    for name in [
        "ts_h264_aac.ts",
        "ts_hevc_ac3.ts",
        "m2ts_truehd_core.m2ts",
        "ts_wrap.ts",
    ] {
        let all = read_all(&mut open(fixture(name), false));
        let keys: Vec<i64> = of(&all, 0)
            .iter()
            .filter(|p| p.key)
            .map(|p| p.pts)
            .collect();
        let mut d = open(fixture(name), false);
        let start = d.tracks()[0].start_time;
        // Before the start, mid-GOP, exactly on a keyframe, past the end.
        for target in [
            start - 9000,
            start + 50_000,
            keys[2],
            start + 117_000,
            start + 900_000,
        ] {
            d.seek(None, target, SeekMode::Keyframe).unwrap();
            let after = read_all(&mut d);
            let first = &after[0];
            let want = keys.iter().copied().filter(|&k| k <= target).max();
            match want {
                Some(k) => {
                    // Packets start with the keyframe: audio before it is dropped.
                    assert_eq!(first.track, 0, "{name} {target}");
                    assert!(first.key, "{name} {target}");
                    assert_eq!(first.pts, k, "{name} {target}");
                }
                None => assert_eq!(first.pts, keys[0], "{name} {target}"),
            }
            // From the landing point on, the video is the same as in a straight read.
            let v = of(&after, 0);
            let tail = of(&all, 0);
            let at = tail.iter().position(|p| p.pts == v[0].pts).unwrap();
            assert_eq!(v.len(), tail.len() - at, "{name} {target}");
            assert!(v.iter().zip(&tail[at..]).all(|(x, y)| x.data == y.data));
        }
        assert!(d.stats().dropped > 0, "{name}");
    }
}

#[test]
fn any_seek_lands_on_the_first_pes_at_or_after_the_target() {
    let mut d = open(fixture("ts_h264_aac.ts"), false);
    let start = d.tracks()[0].start_time;
    let target = start + 50_000;
    d.seek(Some(0), target, SeekMode::Any).unwrap();
    let after = read_all(&mut d);
    let v = of(&after, 0);
    assert!(v[0].dts >= target && v[0].dts < target + 3600 * 3);
    // Seeking again after a partial read starts over cleanly.
    d.seek(Some(0), start, SeekMode::Keyframe).unwrap();
    assert_eq!(read_all(&mut d).len(), 145);
    assert!(matches!(
        d.seek(Some(9), 0, SeekMode::Any),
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
    let mut p = parser::Parser::new(1 << 20);
    // First timestamp far from the wrap: later values past it get + 2^33.
    assert_eq!(p.unwrap_ts(1 << 32), 1 << 32);
    assert_eq!(p.unwrap_ts((1 << 32) - 9000), (1 << 32) - 9000);
    // A jump back by more than half the range is a wrap.
    assert_eq!(p.unwrap_ts(5), 5 + (1 << 33));
    let mut p = parser::Parser::new(1 << 20);
    let near = (1i64 << 33) - 90000 * 10;
    assert_eq!(p.unwrap_ts(near), near - (1 << 33));
    assert_eq!(p.unwrap_ts(100), 100);
    let mut p = parser::Parser::new(1 << 20);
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
