//! Frames come from a small in-test encoder (ALAC's uncompressed "escape" element mode) and from two
//! compressed frames FFmpeg's `alac` encoder made from a 440 Hz sine (expected PCM from FFmpeg's decoder).

use super::*;

const SCE: u8 = 0;
const CPE: u8 = 1;
const LFE: u8 = 3;
const END: u8 = 7;

/// ALAC element layout by channel count (FFmpeg's `ff_alac_channel_elements`).
fn elements(channels: usize) -> &'static [u8] {
    match channels {
        1 => &[SCE],
        2 => &[CPE],
        3 => &[SCE, CPE],
        4 => &[SCE, CPE, SCE],
        5 => &[SCE, CPE, CPE],
        6 => &[SCE, CPE, CPE, LFE],
        7 => &[SCE, CPE, CPE, SCE, SCE],
        8 => &[SCE, CPE, CPE, CPE, SCE],
        _ => unreachable!(),
    }
}

#[derive(Default)]
struct BitWriter {
    bytes: Vec<u8>,
    bits: usize,
}

impl BitWriter {
    fn put(&mut self, value: u32, count: u32) {
        for bit in (0..count).rev() {
            if self.bits.is_multiple_of(8) {
                self.bytes.push(0);
            }
            if (value >> bit) & 1 != 0 {
                *self.bytes.last_mut().unwrap() |= 0x80 >> (self.bits % 8);
            }
            self.bits += 1;
        }
    }
}

/// Encodes one escape-mode frame. `alac[ch][i]` is channel `ch` in ALAC order; a frame shorter than
/// `frame_length` carries the partial-frame sample count.
fn escape_frame(alac: &[Vec<i32>], bits: u32, frame_length: u32) -> Vec<u8> {
    let samples = alac[0].len() as u32;
    let mut w = BitWriter::default();
    let mut ch = 0;
    for &tag in elements(alac.len()) {
        let count = if tag == CPE { 2 } else { 1 };
        w.put(u32::from(tag), 3);
        w.put(0, 4); // instance tag
        w.put(0, 12); // unused
        let partial = samples != frame_length;
        w.put(u32::from(partial), 1);
        w.put(0, 2); // shift
        w.put(1, 1); // escape (uncompressed)
        if partial {
            w.put(samples, 32);
        }
        let mask = if bits == 32 {
            u32::MAX
        } else {
            (1 << bits) - 1
        };
        let element = &alac[ch..ch + count];
        for i in 0..samples as usize {
            for channel in element {
                w.put(channel[i] as u32 & mask, bits);
            }
        }
        ch += count;
    }
    w.put(u32::from(END), 3);
    w.bytes
}

fn config(frame_length: u32, bits: u8, channels: u8, rate: u32) -> [u8; CONFIG_SIZE] {
    let mut c = [0u8; CONFIG_SIZE];
    c[0..4].copy_from_slice(&frame_length.to_be_bytes());
    c[5] = bits;
    c[6] = 40; // pb
    c[7] = 10; // mb
    c[8] = 14; // kb
    c[9] = channels;
    c[10..12].copy_from_slice(&255u16.to_be_bytes());
    c[20..24].copy_from_slice(&rate.to_be_bytes());
    c
}

fn create(cfg: &[u8]) -> *mut c_void {
    // SAFETY: `cfg` is a readable slice.
    unsafe { bale_alac_create(cfg.as_ptr(), cfg.len()) }
}

fn empty_block() -> BaleAlacBlock {
    BaleAlacBlock {
        pcm: core::ptr::null(),
        channel_mask: 0,
        channels: 0,
        bits_per_sample: 0,
        sample_rate: 0,
        samples: 0,
        reserved: [7; 2],
    }
}

fn decode(h: *mut c_void, packet: &[u8]) -> (i32, BaleAlacBlock, Vec<i32>) {
    let mut block = empty_block();
    // SAFETY: live handle, readable packet, writable block.
    let rc = unsafe { bale_alac_decode(h, packet.as_ptr(), packet.len(), &mut block) };
    let pcm = if rc == BLOCK {
        // SAFETY: `pcm` holds `samples * channels` values until the next decode.
        unsafe { core::slice::from_raw_parts(block.pcm, (block.samples * block.channels) as usize) }
            .to_vec()
    } else {
        Vec::new()
    };
    (rc, block, pcm)
}

fn destroy(h: *mut c_void) {
    // SAFETY: `h` came from `bale_alac_create`.
    unsafe { bale_alac_destroy(h) };
}

/// Test signal: distinct per channel and sample, with the depth's extremes in the first samples.
fn signal(channels: usize, samples: usize, bits: u32) -> Vec<Vec<i32>> {
    let max = if bits == 32 {
        i32::MAX
    } else {
        (1 << (bits - 1)) - 1
    };
    let min = if bits == 32 {
        i32::MIN
    } else {
        -(1 << (bits - 1))
    };
    (0..channels)
        .map(|c| {
            (0..samples)
                .map(|i| match i {
                    0 => max - c as i32,
                    1 => min + c as i32,
                    _ => {
                        let v = (c as i32 + 1) * 1000 + i as i32;
                        if i % 2 == 0 { v } else { -v }
                    }
                })
                .collect()
        })
        .collect()
}

fn check_round_trip(channels: usize, bits: u32, frame_length: u32, samples: usize) {
    let cfg = config(frame_length, bits as u8, channels as u8, 48000);
    let h = create(&cfg);
    assert!(!h.is_null(), "{channels} ch {bits} bit");
    let alac = signal(channels, samples, bits);
    let packet = escape_frame(&alac, bits, frame_length);
    let (rc, block, pcm) = decode(h, &packet);
    assert_eq!(rc, BLOCK, "{channels} ch {bits} bit");
    assert_eq!(block.channels, channels as u32);
    assert_eq!(block.bits_per_sample, bits);
    assert_eq!(block.sample_rate, 48000);
    assert_eq!(block.samples, samples as u32);
    assert_eq!(block.channel_mask, CHANNEL_MASK[channels - 1]);
    assert_eq!(block.reserved, [0; 2]);
    let map = CHANNEL_MAP[channels - 1];
    let mut expected = vec![0; samples * channels];
    for (c, data) in alac.iter().enumerate() {
        for (i, &v) in data.iter().enumerate() {
            expected[i * channels + map[c] as usize] = v;
        }
    }
    assert_eq!(pcm, expected, "{channels} ch {bits} bit");
    destroy(h);
}

#[test]
fn abi_version_is_one() {
    assert_eq!(bale_alac_abi_version(), 1);
}

#[test]
fn escape_frames_round_trip_every_depth_and_layout() {
    for channels in 1..=8 {
        for bits in [16, 20, 24, 32] {
            check_round_trip(channels, bits, 16, 16);
        }
    }
}

#[test]
fn short_last_frame_reports_its_samples() {
    check_round_trip(2, 16, 4096, 37);
    check_round_trip(6, 24, 4096, 5);
    check_round_trip(1, 32, 64, 1);
}

#[test]
fn surround_channel_order_and_mask() {
    // 5.1: ALAC C L R Ls Rs LFE -> WAVE L R C LFE Ls Rs (mask 0x3F).
    let cfg = config(1, 16, 6, 48000);
    let h = create(&cfg);
    let alac: Vec<Vec<i32>> = (0..6).map(|c| vec![10 + c]).collect();
    let (rc, block, pcm) = decode(h, &escape_frame(&alac, 16, 1));
    assert_eq!(rc, BLOCK);
    assert_eq!(block.channel_mask, 0x3F);
    assert_eq!(pcm, [11, 12, 10, 15, 13, 14]);
    destroy(h);

    // 7.1: ALAC C Lc Rc L R Ls Rs LFE -> WAVE L R C LFE Ls Rs Lc Rc (mask 0xFF).
    let cfg = config(1, 24, 8, 48000);
    let h = create(&cfg);
    let alac: Vec<Vec<i32>> = (0..8).map(|c| vec![-(20 + c)]).collect();
    let (rc, block, pcm) = decode(h, &escape_frame(&alac, 24, 1));
    assert_eq!(rc, BLOCK);
    assert_eq!(block.channel_mask, 0xFF);
    assert_eq!(pcm, [-23, -24, -20, -27, -25, -26, -21, -22]);
    destroy(h);
}

const FFMPEG_S16_STEREO_CONFIG: [u8; 24] = [
    0x00, 0x00, 0x10, 0x00, 0x00, 0x10, 0x28, 0x0a, 0x0e, 0x02, 0x00, 0x00, 0x00, 0x00, 0x40, 0x04,
    0x00, 0x15, 0x88, 0x80, 0x00, 0x00, 0xac, 0x44,
];
/// 110 samples (a short last frame), both channels equal.
const FFMPEG_S16_STEREO_PACKET: [u8; 115] = [
    0x20, 0x00, 0x10, 0x00, 0x00, 0x00, 0xdc, 0x00, 0x02, 0x0d, 0x0c, 0x01, 0x77, 0xfe, 0x56, 0x01,
    0x2b, 0xff, 0x3e, 0x00, 0x5f, 0xff, 0xee, 0x0f, 0x08, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x0f, 0xf8, 0x05, 0xa7, 0xfe, 0x01, 0x68, 0xff, 0x80, 0x5a, 0x3e, 0xa3, 0xe8, 0xbe, 0x70,
    0x0c, 0x10, 0x00, 0x61, 0x01, 0x09, 0x1c, 0x24, 0x80, 0x93, 0x83, 0x08, 0x21, 0xca, 0x0c, 0x03,
    0x06, 0x24, 0x02, 0x0c, 0xc0, 0x52, 0x63, 0x6c, 0xad, 0x20, 0x15, 0x87, 0xaa, 0xbf, 0x12, 0xe1,
    0xee, 0x98, 0xad, 0x27, 0x68, 0xb4, 0xf3, 0x9e, 0x23, 0x08, 0xad, 0x9d, 0xcc, 0x13, 0x90, 0x55,
    0x7b, 0x11, 0x3d, 0xe9, 0xa5, 0xb6, 0x94, 0x3a, 0x22, 0x92, 0x90, 0x7c, 0x9f, 0x49, 0x64, 0xad,
    0x27, 0xf2, 0xf0,
];
const FFMPEG_S16_EXPECTED: [i32; 110] = [
    0, 181, 361, 541, 718, 892, 1063, 1230, 1392, 1548, 1698, 1842, 1978, 2107, 2227, 2339, 2441,
    2534, 2617, 2689, 2751, 2802, 2843, 2872, 2889, 2896, 2891, 2874, 2847, 2808, 2758, 2697, 2626,
    2544, 2453, 2351, 2241, 2121, 1994, 1858, 1715, 1566, 1410, 1249, 1083, 913, 739, 561, 383,
    202, 21, -161, -342, -520, -698, -873, -1044, -1211, -1374, -1531, -1682, -1826, -1964, -2093,
    -2214, -2326, -2430, -2524, -2608, -2681, -2745, -2797, -2838, -2869, -2888, -2896, -2892,
    -2876, -2850, -2813, -2764, -2705, -2635, -2554, -2464, -2363, -2254, -2135, -2009, -1874,
    -1732, -1583, -1428, -1268, -1102, -932, -759, -583, -404, -223, -42, 140, 321, 501, 678, 853,
    1025, 1193, 1355, 1513,
];

const FFMPEG_S24_MONO_CONFIG: [u8; 24] = [
    0x00, 0x00, 0x10, 0x00, 0x00, 0x18, 0x28, 0x0a, 0x0e, 0x01, 0x00, 0x00, 0x00, 0x00, 0x30, 0x04,
    0x00, 0x11, 0x94, 0x00, 0x00, 0x00, 0xbb, 0x80,
];
/// 38 samples, compressed with an 8-bit sample shift.
const FFMPEG_S24_MONO_PACKET: [u8; 100] = [
    0x00, 0x00, 0x14, 0x00, 0x00, 0x00, 0x4c, 0x00, 0x00, 0x0d, 0x0c, 0x01, 0x57, 0xfe, 0x80, 0x01,
    0x21, 0xff, 0x42, 0x00, 0x5d, 0xff, 0xea, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x0f, 0xf8, 0x0e,
    0xaf, 0xfc, 0x07, 0x5b, 0xf9, 0xcf, 0xe5, 0xba, 0x57, 0x46, 0x3d, 0x1b, 0x06, 0x00, 0x0a, 0x30,
    0x68, 0xa0, 0x60, 0x02, 0x08, 0x1c, 0x80, 0x21, 0xd4, 0x08, 0x21, 0x85, 0x38, 0x62, 0x0c, 0x32,
    0xba, 0xef, 0x54, 0x7c,
];
const FFMPEG_S24_EXPECTED: [i32; 38] = [
    0, 60160, 120320, 180224, 239360, 297472, 355072, 411136, 465920, 519424, 570880, 620544,
    668160, 713472, 756736, 797184, 834816, 870144, 902400, 931584, 957696, 980480, 1000448,
    1016832, 1029632, 1039360, 1045504, 1048320, 1047552, 1043200, 1035520, 1024256, 1009664,
    991744, 970752, 946176, 918784, 888064,
];

#[test]
fn ffmpeg_compressed_frames_match_ffmpeg_decode() {
    let h = create(&FFMPEG_S16_STEREO_CONFIG);
    assert!(!h.is_null());
    let (rc, block, pcm) = decode(h, &FFMPEG_S16_STEREO_PACKET);
    assert_eq!(rc, BLOCK);
    assert_eq!(
        (block.channels, block.bits_per_sample, block.sample_rate),
        (2, 16, 44100)
    );
    assert_eq!(block.samples, 110);
    assert_eq!(block.channel_mask, 0x3);
    let expected: Vec<i32> = FFMPEG_S16_EXPECTED.iter().flat_map(|&v| [v, v]).collect();
    assert_eq!(pcm, expected);
    destroy(h);

    let h = create(&FFMPEG_S24_MONO_CONFIG);
    assert!(!h.is_null());
    let (rc, block, pcm) = decode(h, &FFMPEG_S24_MONO_PACKET);
    assert_eq!(rc, BLOCK);
    assert_eq!(
        (block.channels, block.bits_per_sample, block.sample_rate),
        (1, 24, 48000)
    );
    assert_eq!(block.channel_mask, 0x4);
    assert_eq!(pcm, FFMPEG_S24_EXPECTED);
    destroy(h);
}

#[test]
fn create_rejects_each_bad_config_value() {
    let good = config(4096, 16, 2, 44100);
    let h = create(&good);
    assert!(!h.is_null());
    destroy(h);
    let h = create(&config(MAX_FRAME_LENGTH, 32, 8, 1));
    assert!(!h.is_null());
    destroy(h);

    let mut bad: Vec<[u8; CONFIG_SIZE]> = Vec::new();
    for frame_length in [0, MAX_FRAME_LENGTH + 1, 16 * 1024 * 1024, u32::MAX] {
        bad.push(config(frame_length, 16, 2, 44100));
    }
    for channels in [0, 9, 255] {
        bad.push(config(4096, 16, channels, 44100));
    }
    for bits in [0, 8, 15, 17, 21, 31, 33, 255] {
        bad.push(config(4096, bits, 2, 44100));
    }
    for kb in [0, 32, 255] {
        let mut c = good;
        c[8] = kb;
        bad.push(c);
    }
    bad.push(config(4096, 16, 2, 0));
    for c in &bad {
        assert!(create(c).is_null(), "{c:?}");
    }

    // Wrong sizes and null pointers.
    assert!(create(&good[..23]).is_null());
    let mut long = good.to_vec();
    long.push(0);
    assert!(create(&long).is_null());
    // SAFETY: null pointer checks.
    unsafe {
        assert!(bale_alac_create(core::ptr::null(), CONFIG_SIZE).is_null());
        assert!(bale_alac_create(good.as_ptr(), 0).is_null());
    }
}

#[test]
fn decode_rejects_null_and_empty() {
    let h = create(&config(16, 16, 2, 44100));
    let mut block = empty_block();
    let dummy = [0u8; 4];
    // SAFETY: argument validation with null/empty inputs.
    unsafe {
        assert_eq!(
            bale_alac_decode(core::ptr::null_mut(), dummy.as_ptr(), 4, &mut block),
            E_ARG
        );
        assert_eq!(bale_alac_decode(h, core::ptr::null(), 4, &mut block), E_ARG);
        assert_eq!(
            bale_alac_decode(h, dummy.as_ptr(), 4, core::ptr::null_mut()),
            E_ARG
        );
        assert_eq!(bale_alac_decode(h, dummy.as_ptr(), 0, &mut block), E_ARG);
        bale_alac_destroy(core::ptr::null_mut());
    }
    destroy(h);
}

#[test]
fn bad_frames_return_e_data_and_the_handle_stays_usable() {
    let cfg = config(16, 16, 2, 44100);
    let h = create(&cfg);
    let good = escape_frame(&signal(2, 16, 16), 16, 16);
    // Truncated, wrong channel count, and an element the decoder doesn't take (CCE).
    let truncated = &good[..good.len() / 2];
    let mono = escape_frame(&signal(1, 16, 16), 16, 16);
    let cce = [0x40u8, 0, 0, 0];
    for packet in [truncated, &mono[..], &cce[..]] {
        let (rc, block, _) = decode(h, packet);
        assert_eq!(rc, E_DATA);
        assert_eq!(block.reserved, [7; 2], "block untouched on error");
    }
    let (rc, _, pcm) = decode(h, &good);
    assert_eq!(rc, BLOCK);
    assert_eq!(pcm.len(), 32);
    destroy(h);
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

fn mutate(rng: &mut Rng, base: &[u8]) -> Vec<u8> {
    let mut out = base.to_vec();
    match rng.below(4) {
        0 => {
            for _ in 0..1 + rng.below(8) {
                let i = rng.below(out.len());
                out[i] ^= 1 << rng.below(8);
            }
        }
        1 => {
            let i = rng.below(out.len());
            out[i] = rng.next() as u8;
        }
        2 => out.truncate(1 + rng.below(out.len())),
        _ => {
            for b in &mut out {
                *b = rng.next() as u8;
            }
        }
    }
    if out.is_empty() {
        out.push(0);
    }
    out
}

#[test]
fn seeded_mutations_never_panic() {
    let mut rng = Rng(0x0a1a_c5ee_d000_0001);
    let mut bases: Vec<([u8; CONFIG_SIZE], Vec<u8>)> = vec![
        (FFMPEG_S16_STEREO_CONFIG, FFMPEG_S16_STEREO_PACKET.to_vec()),
        (FFMPEG_S24_MONO_CONFIG, FFMPEG_S24_MONO_PACKET.to_vec()),
    ];
    for (channels, bits) in [(1, 16), (2, 24), (6, 20), (8, 32)] {
        let cfg = config(32, bits as u8, channels as u8, 48000);
        bases.push((cfg, escape_frame(&signal(channels, 32, bits), bits, 32)));
    }

    let mut decoded = 0;
    for round in 0..4000 {
        let (cfg, packet) = &bases[round % bases.len()];
        // A quarter of the rounds also corrupt the config.
        let cfg: Vec<u8> = if rng.below(4) == 0 {
            mutate(&mut rng, cfg)
        } else {
            cfg.to_vec()
        };
        // The inner functions, not the exports: a panic must fail this test, not hide behind catch_unwind.
        let Some(mut decoder) = AlacDecoder::new(&cfg) else {
            continue;
        };
        for _ in 0..4 {
            let p = mutate(&mut rng, packet);
            let mut block = empty_block();
            let rc = decoder.decode(&p, &mut block);
            assert!(rc == BLOCK || rc == E_DATA);
            if rc == BLOCK {
                decoded += 1;
                assert!(block.samples >= 1);
                let bits = block.bits_per_sample;
                let n = (block.samples * block.channels) as usize;
                if bits < 32 {
                    let limit = 1i64 << (bits - 1);
                    assert!(
                        decoder.pcm[..n]
                            .iter()
                            .all(|&v| (-limit..limit).contains(&i64::from(v)))
                    );
                }
            }
        }
        // The original packet still decodes after the corrupt ones when the config is intact.
        if cfg[..] == bases[round % bases.len()].0[..] {
            assert_eq!(decoder.decode(packet, &mut empty_block()), BLOCK);
        }
    }
    assert!(decoded > 0);
}
