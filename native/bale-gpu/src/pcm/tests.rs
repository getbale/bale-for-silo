//! Container fixtures `tests/data/pcm_<codec>.raw` are 144 stereo frames of FFmpeg's `sine` source encoded with
//! `-c:a pcm_<codec> -f <codec>`; the matching `.ref` is FFmpeg's decode of them in its output sample format
//! (u8, s16le, s32le, f32le or f64le). `pcm_bluray_*.packets` is the first demuxed packet of an M2TS written by
//! FFmpeg's `pcm_bluray` encoder from a synthetic source, `pcm_dvd_*.packets` every packet of a hand-written MPEG-PS
//! with random LPCM payload in small packs (sample groups straddle packets); packets are prefixed with their
//! length (u32 LE). The `.ref` files are FFmpeg's decode of the same packets.

use super::*;

fn packets(mut data: &[u8]) -> Vec<&[u8]> {
    let mut out = Vec::new();
    while data.len() >= 4 {
        let n = u32::from_le_bytes(data[..4].try_into().unwrap()) as usize;
        out.push(&data[4..4 + n]);
        data = &data[4 + n..];
    }
    out
}

fn create(codec: u32, channels: u32, mask: u64) -> *mut c_void {
    let h = bale_pcm_create(codec, channels, mask);
    assert!(!h.is_null());
    h
}

fn empty_block() -> BalePcmBlock {
    BalePcmBlock {
        data: core::ptr::null(),
        channel_mask: 0,
        format: 0,
        bits_per_raw_sample: 0,
        channels: 0,
        frames: 0,
        sample_rate: 0,
        bytes: 0,
        reserved: [7; 2],
    }
}

fn decode(h: *mut c_void, pkt: &[u8], block: &mut BalePcmBlock) -> i32 {
    // SAFETY: live handle, readable packet, writable block.
    unsafe { bale_pcm_decode(h, pkt.as_ptr(), pkt.len(), block) }
}

fn block_bytes(block: &BalePcmBlock) -> &[u8] {
    // SAFETY: the block was just filled; `data` holds `bytes` bytes until the next call on the handle.
    unsafe { core::slice::from_raw_parts(block.data.cast::<u8>(), block.bytes as usize) }
}

fn destroy(h: *mut c_void) {
    // SAFETY: handle from `bale_pcm_create`, not used again.
    unsafe { bale_pcm_destroy(h) }
}

/// Native-endian i32 samples of a block.
fn s32(block: &BalePcmBlock) -> Vec<i32> {
    assert_eq!(block.format, FORMAT_S32);
    block_bytes(block)
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| i32::from_ne_bytes(*b))
        .collect()
}

fn s16(block: &BalePcmBlock) -> Vec<i16> {
    assert_eq!(block.format, FORMAT_S16);
    block_bytes(block)
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| i16::from_ne_bytes(*b))
        .collect()
}

/// (codec, encoded, FFmpeg's decode, format, bits, input bytes per sample)
type ContainerCase = (u32, &'static [u8], &'static [u8], u32, u32, usize);

// The references are little-endian.
#[cfg(target_endian = "little")]
#[test]
fn container_codecs_match_ffmpeg() {
    let cases: [ContainerCase; 12] = [
        (
            CODEC_U8,
            include_bytes!("../../tests/data/pcm_u8.raw"),
            include_bytes!("../../tests/data/pcm_u8.ref"),
            FORMAT_U8,
            8,
            1,
        ),
        (
            CODEC_S8,
            include_bytes!("../../tests/data/pcm_s8.raw"),
            include_bytes!("../../tests/data/pcm_s8.ref"),
            FORMAT_U8,
            8,
            1,
        ),
        (
            CODEC_S16LE,
            include_bytes!("../../tests/data/pcm_s16le.raw"),
            include_bytes!("../../tests/data/pcm_s16le.ref"),
            FORMAT_S16,
            16,
            2,
        ),
        (
            CODEC_S16BE,
            include_bytes!("../../tests/data/pcm_s16be.raw"),
            include_bytes!("../../tests/data/pcm_s16be.ref"),
            FORMAT_S16,
            16,
            2,
        ),
        (
            CODEC_S24LE,
            include_bytes!("../../tests/data/pcm_s24le.raw"),
            include_bytes!("../../tests/data/pcm_s24le.ref"),
            FORMAT_S32,
            24,
            3,
        ),
        (
            CODEC_S24BE,
            include_bytes!("../../tests/data/pcm_s24be.raw"),
            include_bytes!("../../tests/data/pcm_s24be.ref"),
            FORMAT_S32,
            24,
            3,
        ),
        (
            CODEC_S32LE,
            include_bytes!("../../tests/data/pcm_s32le.raw"),
            include_bytes!("../../tests/data/pcm_s32le.ref"),
            FORMAT_S32,
            32,
            4,
        ),
        (
            CODEC_S32BE,
            include_bytes!("../../tests/data/pcm_s32be.raw"),
            include_bytes!("../../tests/data/pcm_s32be.ref"),
            FORMAT_S32,
            32,
            4,
        ),
        (
            CODEC_F32LE,
            include_bytes!("../../tests/data/pcm_f32le.raw"),
            include_bytes!("../../tests/data/pcm_f32le.ref"),
            FORMAT_FLT,
            32,
            4,
        ),
        (
            CODEC_F32BE,
            include_bytes!("../../tests/data/pcm_f32be.raw"),
            include_bytes!("../../tests/data/pcm_f32be.ref"),
            FORMAT_FLT,
            32,
            4,
        ),
        (
            CODEC_F64LE,
            include_bytes!("../../tests/data/pcm_f64le.raw"),
            include_bytes!("../../tests/data/pcm_f64le.ref"),
            FORMAT_DBL,
            64,
            8,
        ),
        (
            CODEC_F64BE,
            include_bytes!("../../tests/data/pcm_f64be.raw"),
            include_bytes!("../../tests/data/pcm_f64be.ref"),
            FORMAT_DBL,
            64,
            8,
        ),
    ];
    for (codec, raw, reference, format, bits, width) in cases {
        let h = create(codec, 2, 0x3);
        let mut out = Vec::new();
        // 7-frame packets plus the remainder.
        for pkt in raw.chunks(7 * 2 * width) {
            let mut block = empty_block();
            assert_eq!(decode(h, pkt, &mut block), BLOCK, "codec {codec}");
            assert_eq!(block.format, format);
            assert_eq!(block.bits_per_raw_sample, bits);
            assert_eq!(block.channels, 2);
            assert_eq!(block.channel_mask, 0x3);
            assert_eq!(block.sample_rate, 0);
            assert_eq!(block.frames as usize, pkt.len() / (2 * width));
            assert_eq!(block.reserved, [0; 2]);
            out.extend_from_slice(block_bytes(&block));
        }
        assert_eq!(out, reference, "codec {codec}");
        destroy(h);
    }
}

#[test]
fn container_drops_partial_frame_and_refuses_short_packet() {
    let h = create(CODEC_S24LE, 2, 0);
    let mut block = empty_block();
    assert_eq!(decode(h, &[1, 2, 3, 4, 5], &mut block), E_DATA);
    assert_eq!(decode(h, &[0, 0, 0x80, 1, 0, 0, 9], &mut block), BLOCK);
    assert_eq!(block.frames, 1);
    assert_eq!(block.bytes, 8);
    assert_eq!(block.channel_mask, 0);
    assert_eq!(s32(&block), [i32::MIN, 1 << 8]);
    destroy(h);

    let h = create(CODEC_S8, 1, 0);
    assert_eq!(decode(h, &[0x80, 0x7f, 0], &mut block), BLOCK);
    assert_eq!(block_bytes(&block), [0, 0xff, 0x80]);
    destroy(h);
}

#[test]
fn create_validates_arguments() {
    for (codec, channels, mask) in [
        (0, 2, 0),
        (15, 2, 0),
        (CODEC_S16LE, 0, 0),
        (CODEC_S16LE, MAX_CHANNELS + 1, 0),
        (CODEC_S16LE, 2, 0x7),
        (CODEC_BLURAY, 2, 0),
        (CODEC_DVD, 0, 0x3),
    ] {
        assert!(
            bale_pcm_create(codec, channels, mask).is_null(),
            "{codec} {channels} {mask}"
        );
    }
    for codec in CODEC_U8..=CODEC_F64BE {
        destroy(create(codec, MAX_CHANNELS, 0));
    }
    destroy(create(CODEC_BLURAY, 0, 0));
    destroy(create(CODEC_DVD, 0, 0));
}

#[test]
fn null_and_empty_arguments() {
    let h = create(CODEC_S16LE, 1, 0);
    let mut block = empty_block();
    let pkt = [0u8; 2];
    // SAFETY: every pointer is null or valid.
    unsafe {
        assert_eq!(
            bale_pcm_decode(core::ptr::null_mut(), pkt.as_ptr(), 2, &mut block),
            E_ARG
        );
        assert_eq!(bale_pcm_decode(h, core::ptr::null(), 2, &mut block), E_ARG);
        assert_eq!(bale_pcm_decode(h, pkt.as_ptr(), 0, &mut block), E_ARG);
        assert_eq!(
            bale_pcm_decode(h, pkt.as_ptr(), 2, core::ptr::null_mut()),
            E_ARG
        );
        bale_pcm_reset(core::ptr::null_mut());
        bale_pcm_destroy(core::ptr::null_mut());
    }
    assert_eq!(bale_pcm_abi_version(), 1);
    destroy(h);
}

#[test]
fn bluray_fixtures_match_ffmpeg() {
    for (packets_bin, reference, mask, bits, format) in [
        (
            &include_bytes!("../../tests/data/pcm_bluray_7.1_24bit.packets")[..],
            &include_bytes!("../../tests/data/pcm_bluray_7.1_24bit.ref")[..],
            0x63F,
            24,
            FORMAT_S32,
        ),
        (
            &include_bytes!("../../tests/data/pcm_bluray_5.1_16bit.packets")[..],
            &include_bytes!("../../tests/data/pcm_bluray_5.1_16bit.ref")[..],
            0x60F,
            16,
            FORMAT_S16,
        ),
    ] {
        let h = create(CODEC_BLURAY, 0, 0);
        let pkt = packets(packets_bin)[0];
        let mut block = empty_block();
        assert_eq!(decode(h, pkt, &mut block), FORMAT_CHANGED);
        assert_eq!(block_bytes(&block), reference);
        assert_eq!(
            (block.channel_mask, block.bits_per_raw_sample, block.format),
            (mask, bits, format)
        );
        assert_eq!(block.sample_rate, 48000);
        // The same header again is no change.
        assert_eq!(decode(h, pkt, &mut block), BLOCK);
        assert_eq!(block_bytes(&block), reference);
        destroy(h);
    }
}

/// A Blu-ray packet: header for `code`/rate 48 kHz/16-bit, one frame whose coded slot `i` holds `i + 1`.
fn bluray_one_frame(code: u8, coded: usize) -> Vec<u8> {
    let mut p = vec![0, 0, code << 4 | 1, 0x40];
    for i in 0..coded {
        p.extend_from_slice(&(i as i16 + 1).to_be_bytes());
    }
    p
}

#[test]
fn bluray_layouts_and_reorders() {
    // (code, coded channels, mask, output = coded slot + 1 in output order)
    let cases: [(u8, usize, u64, &[i16]); 10] = [
        (1, 2, 0x4, &[1]),
        (3, 2, 0x3, &[1, 2]),
        (4, 4, 0x7, &[1, 2, 3]),
        (5, 4, 0x103, &[1, 2, 3]),
        (6, 4, 0x107, &[1, 2, 3, 4]),
        (7, 4, 0x603, &[1, 2, 3, 4]),
        (8, 6, 0x607, &[1, 2, 3, 4, 5]),
        // L R C Ls Rs LFE -> L R C LFE Ls Rs
        (9, 6, 0x60F, &[1, 2, 3, 6, 4, 5]),
        // L R C Ls Lb Rb Rs (pad) -> L R C Lb Rb Ls Rs
        (10, 8, 0x637, &[1, 2, 3, 5, 6, 4, 7]),
        // L R C Ls Lb Rb Rs LFE -> L R C LFE Lb Rb Ls Rs
        (11, 8, 0x63F, &[1, 2, 3, 8, 5, 6, 4, 7]),
    ];
    for (code, coded, mask, expected) in cases {
        let h = create(CODEC_BLURAY, 0, 0);
        let mut block = empty_block();
        assert_eq!(
            decode(h, &bluray_one_frame(code, coded), &mut block),
            FORMAT_CHANGED
        );
        assert_eq!(block.channel_mask, mask, "code {code}");
        assert_eq!(block.channels as usize, expected.len());
        assert_eq!(block.frames, 1);
        assert_eq!(s16(&block), expected, "code {code}");
        destroy(h);
    }
}

#[test]
fn bluray_refusals_and_changes() {
    let h = create(CODEC_BLURAY, 0, 0);
    let mut block = empty_block();
    assert_eq!(
        decode(h, &[0, 0, 0x31, 0x80, 0, 0, 0, 0, 0, 0], &mut block),
        E_FORMAT
    ); // 20-bit
    assert_eq!(
        decode(h, &[0, 0, 0x32, 0x40, 0, 0, 0, 0], &mut block),
        E_FORMAT
    ); // rate code 2
    assert_eq!(
        decode(h, &[0, 0, 0x21, 0x40, 0, 0, 0, 0], &mut block),
        E_FORMAT
    ); // layout code 2
    assert_eq!(decode(h, &[0, 0, 0x31], &mut block), E_DATA);
    // A header with no whole frame yields nothing.
    assert_eq!(decode(h, &[0, 0, 0x31, 0x40, 0, 0], &mut block), NO_OUTPUT);
    assert_eq!(block.reserved, [7; 2], "not filled");

    assert_eq!(
        decode(h, &[0, 0, 0x31, 0x40, 0, 1, 0, 2], &mut block),
        FORMAT_CHANGED
    );
    assert_eq!(
        decode(h, &[0, 0, 0x31, 0x40, 0, 1, 0, 2], &mut block),
        BLOCK
    );
    // Rate 96 kHz.
    assert_eq!(
        decode(h, &[0, 0, 0x34, 0x40, 0, 1, 0, 2], &mut block),
        FORMAT_CHANGED
    );
    assert_eq!(block.sample_rate, 96000);
    // Reset keeps the last format.
    // SAFETY: live handle.
    unsafe { bale_pcm_reset(h) };
    assert_eq!(
        decode(h, &[0, 0, 0x34, 0x40, 0, 1, 0, 2], &mut block),
        BLOCK
    );
    // 24-bit: S32 left-justified.
    assert_eq!(
        decode(h, &[0, 0, 0x34, 0xC0, 0x80, 0, 0, 0, 0, 1], &mut block),
        FORMAT_CHANGED
    );
    assert_eq!(s32(&block), [i32::MIN, 1 << 8]);
    // Stereo -> 5.1.
    assert_eq!(
        decode(h, &bluray_one_frame(9, 6), &mut block),
        FORMAT_CHANGED
    );
    destroy(h);
}

#[test]
fn dvd_fixtures_match_ffmpeg() {
    for (packets_bin, reference, channels, bits, mask) in [
        (
            &include_bytes!("../../tests/data/pcm_dvd_8ch_20bit.packets")[..],
            &include_bytes!("../../tests/data/pcm_dvd_8ch_20bit.ref")[..],
            8,
            20,
            0x63F,
        ),
        (
            &include_bytes!("../../tests/data/pcm_dvd_7ch_24bit.packets")[..],
            &include_bytes!("../../tests/data/pcm_dvd_7ch_24bit.ref")[..],
            7,
            24,
            0x70F,
        ),
    ] {
        let h = create(CODEC_DVD, 0, 0);
        let mut out = Vec::new();
        let (mut changes, mut carried) = (0, 0);
        for pkt in packets(packets_bin) {
            let mut block = empty_block();
            match decode(h, pkt, &mut block) {
                NO_OUTPUT => {}
                code @ (BLOCK | FORMAT_CHANGED) => {
                    changes += i32::from(code == FORMAT_CHANGED);
                    assert_eq!(block.channels, channels);
                    assert_eq!(block.bits_per_raw_sample, bits);
                    assert_eq!(block.channel_mask, mask);
                    assert_eq!(block.format, FORMAT_S32);
                    out.extend_from_slice(block_bytes(&block));
                }
                code => panic!("unexpected {code}"),
            }
            // SAFETY: live handle from `bale_pcm_create`.
            carried += usize::from(unsafe { (*h.cast::<PcmDecoder>()).dvd.carry_len } > 0);
        }
        assert_eq!(changes, 1);
        assert!(carried > 0, "the fixture exercises the carry");
        assert_eq!(out, reference);
        destroy(h);
    }
}

#[test]
fn dvd_carry_across_packets_and_reset_clears_it() {
    // 2 ch 20-bit, 48 kHz: one block is one 10-byte group = 2 sample frames.
    let h = create(CODEC_DVD, 0, 0);
    let hdr = [0u8, 0x41, 0x80];
    let mut p1 = hdr.to_vec();
    p1.extend([0x7f, 0xff, 0x80, 0x00]);
    let mut p2 = hdr.to_vec();
    p2.extend([0, 1, 0, 2, 0xf1, 0x2e]);
    let mut block = empty_block();
    assert_eq!(decode(h, &p1, &mut block), NO_OUTPUT);
    assert_eq!(decode(h, &p2, &mut block), FORMAT_CHANGED);
    assert_eq!(block.frames, 2);
    assert_eq!((block.sample_rate, block.channel_mask), (48000, 0x3));
    let v: Vec<i32> = [0x7fff * 16 + 15, -32768 * 16 + 1, 16 + 2, 32 + 14]
        .iter()
        .map(|v| v << 12)
        .collect();
    assert_eq!(s32(&block), v);

    // After a reset the first packet's bytes are gone: the second packet alone is less than a block.
    assert_eq!(decode(h, &p1, &mut block), NO_OUTPUT);
    // SAFETY: live handle.
    unsafe { bale_pcm_reset(h) };
    assert_eq!(decode(h, &p2, &mut block), NO_OUTPUT);
    // 6 carried + 4 = one block, starting with p2's bytes.
    let mut p3 = hdr.to_vec();
    p3.extend([0, 0, 0, 0]);
    assert_eq!(decode(h, &p3, &mut block), BLOCK);
    assert_eq!(
        s32(&block),
        [
            16 << 12,
            32 << 12,
            (i32::from(0xf12e_u16 as i16) << 4) << 12,
            0
        ]
    );
    destroy(h);
}

#[test]
fn dvd_header_change_and_refusal() {
    let h = create(CODEC_DVD, 0, 0);
    let mut block = empty_block();
    // 16-bit stereo 48 kHz, frame number 1, half a frame carried.
    assert_eq!(decode(h, &[1, 0x01, 0x80, 0, 1], &mut block), NO_OUTPUT);
    // Same header with another frame number keeps the carry.
    assert_eq!(
        decode(h, &[2, 0x01, 0x80, 0, 2], &mut block),
        FORMAT_CHANGED
    );
    assert_eq!(s16(&block), [1, 2]);
    // Mono 44.1 kHz: the carried byte is dropped.
    assert_eq!(decode(h, &[0, 0x01, 0x80, 0], &mut block), NO_OUTPUT);
    assert_eq!(
        decode(h, &[0, 0x20, 0x80, 0, 5], &mut block),
        FORMAT_CHANGED
    );
    assert_eq!(
        (block.channels, block.sample_rate, block.channel_mask),
        (1, 44100, 0x4)
    );
    assert_eq!(s16(&block), [5]);
    // 28-bit is refused; short packets are E_DATA.
    assert_eq!(
        decode(h, &[0, 0xC1, 0x80, 0, 0, 0, 0], &mut block),
        E_FORMAT
    );
    assert_eq!(decode(h, &[0, 0x01], &mut block), E_DATA);
    // 3 ch is FFmpeg's 2.1 (FL FR LFE); 24-bit mono uses 6-byte pairs.
    assert_eq!(
        decode(h, &[0, 0x02, 0x80, 0, 1, 0, 2, 0, 3], &mut block),
        FORMAT_CHANGED
    );
    assert_eq!(block.channel_mask, 0xB);
    let mono24 = [
        0, 0x80, 0x80, 0xff, 0xff, 0, 1, 0x80, 0x01, 0, 2, 0, 3, 4, 5,
    ];
    assert_eq!(decode(h, &mono24, &mut block), FORMAT_CHANGED);
    assert_eq!(s32(&block), [-128 << 8, 257 << 8, 516 << 8, 773 << 8]);
    destroy(h);
}

#[test]
fn reset_after_panic_keeps_the_create_arguments() {
    let mut d = PcmDecoder::new(CODEC_S16BE, 1, 0x4);
    d.reset_after_panic();
    let mut block = empty_block();
    assert_eq!(d.decode(&[0x01, 0x02], &mut block), BLOCK);
    assert_eq!((block.channels, block.channel_mask), (1, 0x4));
    assert_eq!(s16(&block), [0x0102]);
}

#[test]
fn mutated_packets_never_panic() {
    let seeds: [(u32, u32, &[u8]); 4] = [
        (
            CODEC_DVD,
            0,
            include_bytes!("../../tests/data/pcm_dvd_8ch_20bit.packets"),
        ),
        (
            CODEC_DVD,
            0,
            include_bytes!("../../tests/data/pcm_dvd_7ch_24bit.packets"),
        ),
        (
            CODEC_BLURAY,
            0,
            include_bytes!("../../tests/data/pcm_bluray_5.1_16bit.packets"),
        ),
        (
            CODEC_S24LE,
            3,
            include_bytes!("../../tests/data/pcm_s24le.raw"),
        ),
    ];
    let mut state = 0x9e37_79b9_7f4a_7c15u64;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    for (codec, channels, data) in seeds {
        let base: Vec<&[u8]> = if codec == CODEC_S24LE {
            vec![data]
        } else {
            packets(data)
        };
        let h = create(codec, channels, 0);
        let mut block = empty_block();
        for _ in 0..1500 {
            let src = base[next() as usize % base.len()];
            let len = 1 + next() as usize % (src.len() + 8);
            let mut pkt: Vec<u8> = (0..len).map(|i| src.get(i).copied().unwrap_or(0)).collect();
            for _ in 0..1 + next() % 6 {
                let i = next() as usize % pkt.len();
                pkt[i] ^= 1 << (next() % 8);
            }
            if next() % 4 == 0 {
                // Header bytes fully random.
                for b in pkt.iter_mut().take(4) {
                    *b = next() as u8;
                }
            }
            let code = decode(h, &pkt, &mut block);
            assert!(matches!(
                code,
                NO_OUTPUT | BLOCK | FORMAT_CHANGED | E_DATA | E_FORMAT
            ));
            if code > 0 {
                assert_eq!(block_bytes(&block).len(), block.bytes as usize);
            }
            if next() % 50 == 0 {
                // SAFETY: live handle.
                unsafe { bale_pcm_reset(h) };
            }
        }
        destroy(h);
    }
}
