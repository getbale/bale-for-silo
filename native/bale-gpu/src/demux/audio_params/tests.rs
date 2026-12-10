//! Unit tests of the audio header parsers on synthetic headers, and of `Handle::audio_params`.

use super::super::io::Limits;
use super::super::tests::{MemSource, cluster, drain, el, file, open, open_with, simple_block};
use super::super::tests::{str_el, uint_el};
use super::*;

/// MSB-first bit writer: (value, bits) pairs.
fn bits(fields: &[(u32, u32)]) -> Vec<u8> {
    let mut v = Vec::new();
    let mut at = 0;
    for &(x, n) in fields {
        for i in (0..n).rev() {
            if at % 8 == 0 {
                v.push(0);
            }
            *v.last_mut().unwrap() |= ((x as u64 >> i & 1) as u8) << (7 - at % 8);
            at += 1;
        }
    }
    v
}

fn padded(mut v: Vec<u8>, size: usize) -> Vec<u8> {
    assert!(v.len() <= size);
    v.resize(size, 0);
    v
}

struct Case {
    name: &'static str,
    codec: u32,
    codec_name: &'static str,
    extradata: Vec<u8>,
    frame: Vec<u8>,
    /// Shorter prefixes of the frame must give the same values or none.
    whole: usize,
    want: AudioParams,
}

impl Case {
    fn container(&self) -> Container<'_> {
        Container {
            codec: self.codec,
            codec_name: self.codec_name,
            extradata: &self.extradata,
            sample_rate: 8000,
            channels: 1,
            ..Default::default()
        }
    }
}

fn case(name: &'static str, codec: u32, extradata: &[u8], frame: Vec<u8>, w: AudioParams) -> Case {
    Case {
        name,
        codec,
        codec_name: "",
        extradata: extradata.to_vec(),
        whole: frame.len(),
        frame,
        want: AudioParams {
            codec: Some(codec),
            ..w
        },
    }
}

fn sound(rate: u32, mask: u64) -> AudioParams {
    AudioParams {
        sample_rate: Some(rate),
        channels: Some(mask.count_ones()),
        channel_mask: Some(mask),
        ..Default::default()
    }
}

const M51_SIDE: u64 = 0x60F;
const M51_BACK: u64 = 0x3F;

fn ac3_frame() -> Vec<u8> {
    // sync, crc1, 48 kHz, 192 kbit/s, bsid 8, bsmod, 3/2, mix levels, LFE.
    let h = [
        (0x0B77, 16),
        (0, 16),
        (0, 2),
        (20, 6),
        (8, 5),
        (0, 3),
        (7, 3),
        (0, 4),
        (1, 1),
    ];
    padded(bits(&h), 768)
}

/// A 768-byte frame of 6 blocks at 48 kHz, 3/2 with LFE.
fn eac3_frame(dependent: bool, joc: bool) -> Vec<u8> {
    let mut h = vec![
        (0x0B77, 16),
        (dependent as u32, 2),
        (0, 3),
        (383, 11),
        (0, 2),
        (3, 2),
        (7, 3),
        (1, 1),
        (16, 5),
        (0, 5),
        (0, 1),
    ];
    if dependent {
        h.extend([(1, 1), (0x0200, 16)]); // channel map: the back pair
    }
    h.extend([(0, 1), (0, 1), (joc as u32, 1), (1, 6), (joc as u32, 8)]);
    padded(bits(&h), 768)
}

/// An access unit with a TrueHD (5.1, Atmos) or MLP (2.1, 24-bit) major sync.
fn mlp_unit(truehd: bool, substreams: u32) -> Vec<u8> {
    let mut h = vec![(0, 32), (0xF872_6FBB - truehd as u32, 32)];
    if truehd {
        h.extend([(0, 4), (0, 8), (0, 5), (0, 2), (0xF, 13)]);
    } else {
        h.extend([(2, 4), (15, 4), (0, 4), (15, 4), (0, 11), (4, 5)]);
    }
    h.extend([
        (0, 32),
        (0, 16),
        (0, 1),
        (160, 15),
        (substreams, 4),
        (0, 4),
        (0x80, 8),
    ]);
    let mut v = padded(bits(&h), 32);
    let crc = mlp_crc(&v[4..28]);
    v[30..32].copy_from_slice(&crc.to_be_bytes());
    padded(v, 100)
}

/// A 1006-byte core frame: 48 kHz, 5.1, 1536 kbit/s, 512 samples.
fn dts_core_frame() -> Vec<u8> {
    let h = [
        (SYNC_CORE, 32),
        (1, 1),
        (31, 5),
        (0, 1),
        (15, 7),
        (1005, 14),
        (9, 6),
        (13, 4),
        (24, 5),
        (0, 1),
        (0, 4),
        (0, 3),
        (0, 1),
        (0, 1),
        (2, 2),
        (0, 1),
        (0, 1),
        (0, 4),
        (0, 2),
        (6, 3),
    ];
    padded(bits(&h), 1006)
}

/// An extension substream with a lossless 24-bit 48 kHz 5.1 asset, ending in the DTS:X sync word when `x`.
fn dts_xll_substream(x: bool) -> Vec<u8> {
    let mut set = vec![
        (11, 10),
        (5, 4),
        (0x3F, 6),
        (23, 5),
        (23, 5),
        (12, 4),
        (0, 4),
        (1, 1),
        (0, 1),
        (1, 1),
        (1, 1),
        (0x3F, 16),
    ];
    let used: u32 = set.iter().map(|f| f.1).sum();
    set.push((0, 12 * 8 - used));
    let asset = 44u32;
    let mut xll = padded(
        bits(&[
            (SYNC_XLL, 32),
            (0, 4),
            (15, 8),
            (15, 5),
            (asset - 1, 16),
            (0, 4),
            (1, 4),
            (8, 4),
            (15, 5),
            (0, 3),
            (15, 5),
        ]),
        16,
    );
    xll.extend(bits(&set));
    xll.extend(bits(&[(1, 16), (1, 16), (0, 16), (0, 32)]));
    let mut xll = padded(xll, 40);
    xll.extend(if x { 0x0200_0850u32 } else { 0 }.to_be_bytes());
    let head = bits(&[
        (SYNC_EXSS, 32),
        (0, 8),
        (0, 2),
        (0, 1),
        (23, 8),
        (24 + asset - 1, 16),
        (1, 1),
        (0, 5),
        (0, 1),
        (0, 3),
        (0, 3),
        (0, 1),
        (0, 1),
        (asset - 1, 16),
        // Asset descriptor.
        (7, 9),
        (0, 3),
        (0, 3),
        (0, 9),
        (5, 8),
        (1, 1),
        (0, 1),
        (0, 1),
        (0, 3),
        (0, 1),
        (0, 1),
        (1, 2),
        (asset - 1, 16),
        (0, 1),
    ]);
    let mut v = padded(head, 24);
    v.extend(xll);
    v
}

/// The core frame, padded to a word, with the lossless substream behind it.
fn dts_ma_frame(x: bool) -> Vec<u8> {
    let mut v = padded(dts_core_frame(), 1008);
    v.extend(dts_xll_substream(x));
    v
}

/// A stereo raw_data_block: a channel pair of zero bits, then a fill element (extension type `fill`) and END.
fn aac_frame(fill: Option<u32>) -> Vec<u8> {
    let mut h = vec![(1, 3), (0, 32), (0, 32)];
    if let Some(t) = fill {
        h.extend([(6, 3), (2, 4), (t, 4), (0, 12)]);
    }
    h.push((7, 3));
    bits(&h)
}

const ASC_LC: [u8; 2] = [0x11, 0x90]; // LC, 48 kHz, stereo
const ASC_LC_24K: [u8; 2] = [0x13, 0x10];

fn flac_extradata() -> Vec<u8> {
    let info = bits(&[
        (4096, 16),
        (4096, 16),
        (0, 24),
        (0, 24),
        (96000, 20),
        (1, 3),
        (23, 5),
        (0, 4),
        (0, 32),
    ]);
    [b"fLaC\x80\0\0\x22".to_vec(), padded(info, 34)].concat()
}

fn cases() -> Vec<Case> {
    let with = |p: AudioParams, f: fn(&mut AudioParams)| {
        let mut p = p;
        f(&mut p);
        p
    };
    let eac3_71 = [eac3_frame(false, false), eac3_frame(true, true)].concat();
    let aac = |rate| AudioParams {
        profile: Some(1),
        frame_size: Some(1024),
        ..sound(rate, STEREO)
    };
    let opus_head = b"OpusHead\x01\x06\0\0\x80\xBB\0\0\0\0\x01\x04\x02\0\x04\x01\x02\x03\x05";
    let mut vorbis_id = b"\x01vorbis\0\0\0\0\x02\x44\xAC\0\0".to_vec();
    vorbis_id.resize(30, 1);
    let vorbis = [vec![2, 30, 4], vorbis_id, vec![3; 4], vec![5; 4]].concat();
    let mut alac = b"\0\0\0\x24alac\0\0\0\0\0\0\x10\0\0\x18\x28\x0A\x0E\x06\0\xFF".to_vec();
    alac.resize(32, 0);
    alac.extend(48000u32.to_be_bytes());
    let ma = AudioParams {
        profile: Some(PROFILE_DTS_HD_MA),
        bits_per_raw_sample: Some(24),
        ..sound(48000, M51_SIDE)
    };
    let mlp_like = |mask| AudioParams {
        bits_per_raw_sample: Some(24),
        bit_rate: Some(480_000),
        frame_size: Some(40),
        ..sound(48000, mask)
    };
    let mut v = vec![
        case(
            "ac3",
            ids::AC3,
            &[],
            ac3_frame(),
            with(sound(48000, M51_SIDE), |p| p.bit_rate = Some(192_000)),
        ),
        case(
            "eac3",
            ids::EAC3,
            &[],
            eac3_frame(false, false),
            with(sound(48000, M51_SIDE), |p| p.bit_rate = Some(192_000)),
        ),
        case(
            "eac3 atmos",
            ids::EAC3,
            &[],
            eac3_frame(false, true),
            with(sound(48000, M51_SIDE), |p| {
                p.bit_rate = Some(192_000);
                p.profile = Some(PROFILE_EAC3_ATMOS);
            }),
        ),
        Case {
            whole: 768,
            ..case(
                "eac3 7.1 dependent",
                ids::EAC3,
                &[],
                eac3_71,
                with(sound(48000, 0x63F), |p| {
                    p.bit_rate = Some(384_000);
                    p.profile = Some(PROFILE_EAC3_ATMOS);
                }),
            )
        },
        case(
            "truehd atmos",
            ids::TRUEHD,
            &[],
            mlp_unit(true, 4),
            with(mlp_like(M51_SIDE), |p| {
                p.profile = Some(PROFILE_TRUEHD_ATMOS)
            }),
        ),
        case(
            "truehd",
            ids::TRUEHD,
            &[],
            mlp_unit(true, 3),
            mlp_like(M51_SIDE),
        ),
        case(
            "dts core",
            ids::DTS,
            &[],
            dts_core_frame(),
            with(sound(48000, M51_SIDE), |p| {
                p.profile = Some(PROFILE_DTS);
                p.bits_per_raw_sample = Some(0);
                p.bit_rate = Some(1_536_000);
            }),
        ),
        Case {
            whole: 1006,
            ..case("dts-hd ma", ids::DTS, &[], dts_ma_frame(false), ma)
        },
        Case {
            whole: 1006,
            ..case(
                "dts:x",
                ids::DTS,
                &[],
                dts_ma_frame(true),
                with(ma, |p| p.profile = Some(PROFILE_DTS_HD_MA_X)),
            )
        },
        case(
            "dts-hd ma without core",
            ids::DTS,
            &[],
            dts_xll_substream(false),
            ma,
        ),
        Case {
            whole: 0,
            ..case("aac", ids::AAC, &ASC_LC, aac_frame(None), aac(48000))
        },
        Case {
            whole: 0,
            ..case(
                "aac adts",
                ids::AAC,
                &[],
                [
                    bits(&[(0xFFF1_4C80, 32), (16, 11), (0x7FF, 11), (0, 2)]),
                    aac_frame(None),
                ]
                .concat(),
                aac(48000),
            )
        },
        case(
            "flac",
            ids::FLAC,
            &flac_extradata(),
            vec![],
            with(sound(96000, STEREO), |p| p.bits_per_raw_sample = Some(24)),
        ),
        case(
            "alac",
            ids::ALAC,
            &alac,
            vec![],
            with(sound(48000, M51_BACK), |p| p.bits_per_raw_sample = Some(24)),
        ),
        case("opus", ids::OPUS, opus_head, vec![], sound(48000, M51_BACK)),
        case("vorbis", ids::VORBIS, &vorbis, vec![], sound(44100, STEREO)),
        case(
            "pcm",
            ids::PCM_S24LE,
            &[],
            vec![],
            AudioParams {
                bits_per_raw_sample: Some(24),
                bits_per_coded_sample: Some(24),
                bit_rate: Some(192_000),
                sample_rate: Some(8000),
                channels: Some(1),
                channel_mask: Some(0),
                ..Default::default()
            },
        ),
    ];
    for (name, codec, header, rate, kbps, samples, mask) in [
        ("mp1", ids::MP1, 0xFFFF_1400u32, 48000, 32, 384, STEREO),
        ("mp2", ids::MP2, 0xFFFD_1400, 48000, 32, 1152, STEREO),
        ("mp3", ids::MP3, 0xFFFB_90C0, 44100, 128, 1152, MONO),
        ("mp3 lsf", ids::MP3, 0xFFF3_4400, 24000, 32, 576, STEREO),
    ] {
        v.push(Case {
            whole: 4,
            ..case(
                name,
                codec,
                &[],
                padded(header.to_be_bytes().to_vec(), 96),
                AudioParams {
                    bit_rate: Some(kbps * 1000),
                    frame_size: Some(samples),
                    ..sound(rate, mask)
                },
            )
        });
    }
    v.push(Case {
        codec_name: "mlp",
        want: AudioParams {
            codec: None,
            ..mlp_like(STEREO | LFE)
        },
        ..case("mlp", 0, &[], mlp_unit(false, 2), AudioParams::default())
    });
    v
}

/// Every value in `got` is none or the same as in `want`.
fn within(got: &AudioParams, want: &AudioParams) -> bool {
    fn ok<T: PartialEq>(g: &Option<T>, w: &Option<T>) -> bool {
        g.is_none() || g == w
    }
    ok(&got.profile, &want.profile)
        && ok(&got.sample_rate, &want.sample_rate)
        && ok(&got.channels, &want.channels)
        && ok(&got.channel_mask, &want.channel_mask)
        && ok(&got.bits_per_raw_sample, &want.bits_per_raw_sample)
        && ok(&got.bit_rate, &want.bit_rate)
        && ok(&got.frame_size, &want.frame_size)
}

#[test]
fn headers_give_ffmpegs_values() {
    for c in cases() {
        assert_eq!(resolve(&c.container(), &[&c.frame]), c.want, "{}", c.name);
    }
}

#[test]
fn truncated_frames_give_nothing_wrong() {
    for c in cases() {
        for n in 0..=c.frame.len() {
            // A copy of exactly n bytes, so that a read behind it is caught.
            let f: Box<[u8]> = c.frame[..n].into();
            let got = resolve(&c.container(), &[&f]);
            if n < c.whole {
                assert!(within(&got, &c.want), "{} {n}: {got:?}", c.name);
            }
        }
    }
}

#[test]
fn truncated_extradata_gives_nothing_wrong() {
    for c in cases().iter().filter(|c| c.codec != ids::AAC) {
        for n in 0..c.extradata.len() {
            let x: Box<[u8]> = c.extradata[..n].into();
            let got = resolve(
                &Container {
                    extradata: &x,
                    ..c.container()
                },
                &[&c.frame],
            );
            // Opus without its header plays as FFmpeg's default, so n = 0 is not compared.
            assert!(n == 0 || within(&got, &c.want), "{} {n}: {got:?}", c.name);
        }
    }
}

#[test]
fn zero_length_frames_settle_nothing_the_frame_decides() {
    for c in cases().iter().filter(|c| !c.frame.is_empty()) {
        let got = resolve(&c.container(), &[&[]]);
        assert_eq!(
            AudioParams { codec: None, ..got },
            AudioParams::default(),
            "{}",
            c.name
        );
    }
}

/// Damaged and random input: any result, no panic.
#[test]
fn damaged_input_does_not_panic() {
    let mut seed = 1u64;
    let mut next = move || {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (seed >> 33) as usize
    };
    for c in cases() {
        for _ in 0..4000 {
            let mut f = c.frame.clone();
            let mut x = c.extradata.clone();
            for v in [&mut f, &mut x] {
                for _ in 0..1 + next() % 4 {
                    if !v.is_empty() {
                        let at = match next() % 3 {
                            0 => next() % v.len(),
                            1 => next() % v.len().min(48),
                            _ => v.len() - 1 - next() % v.len().min(72),
                        };
                        v[at] = next() as u8;
                    }
                }
                v.truncate(
                    v.len()
                        - if next() % 4 == 0 {
                            next() % (v.len() + 1)
                        } else {
                            0
                        },
                );
            }
            let c = Container {
                extradata: &x,
                ..c.container()
            };
            resolve(&c, &[&f]);
        }
    }
    for codec in 0..64 {
        for n in 0..200 {
            let f: Vec<u8> = (0..n).map(|_| next() as u8).collect();
            let c = Container {
                codec,
                codec_name: "mlp",
                extradata: &f,
                ..Default::default()
            };
            resolve(&c, &[&f, &f]);
            resolve(&c, &[]);
        }
    }
}

#[test]
fn aac_is_ambiguous_only_where_the_frame_can_hold_sbr() {
    let run = |asc: &[u8], frame: &[u8]| {
        let c = Container {
            codec: ids::AAC,
            extradata: asc,
            sample_rate: 48000,
            channels: 2,
            ..Default::default()
        };
        resolve(&c, &[frame])
    };
    let rate = |asc: &[u8], frame: &[u8]| run(asc, frame).sample_rate;
    // No SBR in the config: the frame's last elements decide.
    assert_eq!(rate(&ASC_LC_24K, &aac_frame(None)), Some(24000));
    assert_eq!(rate(&ASC_LC_24K, &aac_frame(Some(0))), Some(24000));
    for t in [13, 14] {
        let p = run(&ASC_LC_24K, &aac_frame(Some(t)));
        assert_eq!((p.sample_rate, p.profile, p.frame_size), (None, None, None));
        assert_eq!((p.channels, p.channel_mask), (Some(2), Some(STEREO)));
    }
    // A frame without an END element: not settled.
    assert_eq!(rate(&ASC_LC_24K, &[0x20, 0, 0x40, 0, 0x80]), None);
    // The config says no SBR, or SBR (sync extension; object types 5 and 29).
    let sync = |asc: [u8; 2], rest: &[u8]| [&asc[..], rest].concat();
    let sbr = aac_frame(Some(13));
    assert_eq!(rate(&sync(ASC_LC, &[0x56, 0xE5, 0]), &sbr), Some(48000));
    for asc in [
        sync(ASC_LC_24K, &[0x56, 0xE5, 0x98]),
        bits(&[(5, 5), (6, 4), (2, 4), (3, 4), (2, 5), (0, 3)]),
        bits(&[(29, 5), (6, 4), (2, 4), (3, 4), (2, 5), (0, 3)]),
    ] {
        let p = run(&asc, &sbr);
        assert_eq!((p.sample_rate, p.frame_size), (Some(48000), Some(2048)));
    }
    // 5.1 ends in an LFE, so SBR cannot be seen: a fast core has none, a slow one is ambiguous.
    assert_eq!(rate(&[0x11, 0xB0], &aac_frame(None)), Some(48000));
    assert_eq!(rate(&[0x13, 0x30], &aac_frame(None)), None);
    // Object types FFmpeg decodes differently, and no config: nothing.
    assert_eq!(rate(&[0x89, 0x90], &aac_frame(None)), None);
    assert_eq!(rate(&[], &aac_frame(None)), None);
}

fn audio_file(codec_id: &str, private: &[u8], channels: u64, frames: &[&[u8]]) -> Vec<u8> {
    let t = [
        uint_el(0xD7, 1),
        uint_el(0x83, 2),
        str_el(0x86, codec_id),
        el(0x63A2, private),
        el(
            0xE1,
            &[el(0xB5, &48000f64.to_be_bytes()), uint_el(0x9F, channels)].concat(),
        ),
    ]
    .concat();
    let blocks: Vec<_> = frames
        .iter()
        .enumerate()
        .map(|(i, f)| simple_block(1, i as i16 * 32, true, f))
        .collect();
    let seg = [
        el(0x1549A966, &uint_el(0x2AD7B1, 1_000_000)),
        el(0x1654AE6B, &el(0xAE, &t)),
        cluster(0, &blocks),
    ]
    .concat();
    [
        el(0x1A45DFA3, &str_el(0x4282, "matroska")),
        el(0x18538067, &seg),
    ]
    .concat()
}

#[test]
fn flac_mask_comes_from_the_vorbis_comment() {
    let private = |comment: &str| {
        let info = bits(&[
            (4096, 16),
            (4096, 16),
            (0, 24),
            (0, 24),
            (48000, 20),
            (5, 3),
            (15, 5),
            (0, 4),
            (0, 32),
        ]);
        let mut x = [b"fLaC\0\0\0\x22".to_vec(), padded(info, 34)].concat();
        let n = comment.len() as u32;
        let body = [
            &0u32.to_le_bytes()[..],
            &2u32.to_le_bytes(),
            &3u32.to_le_bytes(),
            b"A=b",
            &n.to_le_bytes(),
            comment.as_bytes(),
        ]
        .concat();
        x.extend([0x84, 0, 0, body.len() as u8]);
        x.extend(body);
        x
    };
    for (comment, want) in [
        ("WAVEFORMATEXTENSIBLE_CHANNEL_MASK=0x003F", M51_BACK),
        ("waveformatextensible_channel_mask=63", M51_BACK),
        ("WAVEFORMATEXTENSIBLE_CHANNEL_MASK=0x60F", M51_SIDE),
        // Not 6 channels, no speaker mask, not a number: RFC 9639's order.
        ("WAVEFORMATEXTENSIBLE_CHANNEL_MASK=0x3", M51_SIDE),
        ("WAVEFORMATEXTENSIBLE_CHANNEL_MASK=0x4003F", M51_SIDE),
        ("WAVEFORMATEXTENSIBLE_CHANNEL_MASK=x", M51_SIDE),
        ("TITLE=t", M51_SIDE),
    ] {
        let x = private(comment);
        let (mut h, _) = open(audio_file("A_FLAC", &x, 6, &[&[0; 8]]), false);
        assert_eq!(
            h.audio_params(0).unwrap().channel_mask,
            Some(want),
            "{comment}"
        );
        for n in 0..x.len() {
            super::super::mkv::codec::flac_channel_mask(&x[..n]);
        }
    }
}

#[test]
fn a_track_without_packets_keeps_the_containers_values() {
    let (mut h, _) = open(audio_file("A_AC3", &[], 6, &[]), false);
    let p = h.audio_params(0).unwrap();
    assert_eq!(p.codec, Some(ids::AC3));
    assert_eq!((p.sample_rate, p.channels), (Some(48000), Some(6)));
    assert_eq!((p.bit_rate, p.profile), (None, None));
}

#[test]
fn packets_are_unchanged_after_audio_params() {
    let f = ac3_frame();
    for data in [file(&[], 40), audio_file("A_AC3", &[], 6, &[&f, &f, &f])] {
        for forward in [false, true] {
            let (mut a, la) = open(data.clone(), forward);
            let (mut b, lb) = open(data.clone(), forward);
            let track = b.tracks().len() - 1;
            assert!(b.audio_params(track).is_some());
            assert!(b.audio_params(track).is_some());
            let want = drain(&mut a, &la);
            assert!(!want.0.is_empty());
            assert_eq!(drain(&mut b, &lb), want);
            // Nothing was read twice.
            assert_eq!(a.ctx.reader.stats.read_bytes, b.ctx.reader.stats.read_bytes);
            b.close();
            assert_eq!(lb.get(), 0);
        }
    }
}

#[test]
fn read_ahead_is_bounded() {
    // Audio that starts behind more packets than may be queued.
    let video: Vec<_> = (0..40u8)
        .map(|i| simple_block(1, 0, true, &[i; 1000]))
        .collect();
    let extra: Vec<u8> = (0..4u64).flat_map(|c| cluster(c, &video)).collect();
    let limits = Limits {
        max_packet_bytes: 20_000,
        ..Default::default()
    };
    let (mut h, live) = open_with(MemSource::new(file(&extra, 1), false), limits);
    assert!(h.audio_params(1).is_some());
    assert!(live.get() < 100, "{} packets queued", live.get());
    assert_eq!(h.audio_params(0), None, "a video track");
    assert_eq!(h.audio_params(9), None);
}

#[test]
fn varying_mpeg_audio_gives_the_first_rate() {
    let frame = |header: u32| padded(header.to_be_bytes().to_vec(), 96);
    let c = case(
        "mp3 vbr",
        ids::MP3,
        &[],
        frame(0xFFFB_90C0),
        AudioParams::default(),
    );
    let got = resolve(&c.container(), &[&c.frame, &frame(0xFFFB_A0C0)]);
    assert_eq!(got.bit_rate, Some(128_000));
}
