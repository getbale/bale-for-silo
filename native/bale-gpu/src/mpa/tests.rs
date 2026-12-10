//! Layer II fixtures in `tests/data/mpa_*` were made with FFmpeg's `mp2` encoder from its `sine` source
//! (48 kHz stereo 192 kb/s, 24 kHz mono 64 kb/s, 44.1 kHz stereo 128 kb/s; `-f mp2`, bitexact flags); the
//! matching `.f32` files are FFmpeg's `mp2float` decode of them (f32le, interleaved). `mpa_48k_layer3.mp3` is one
//! libmp3lame frame. Layer I frames come from a small in-test writer (FFmpeg has no Layer I encoder).

use super::*;

const STEREO_48K: &[u8] = include_bytes!("../../tests/data/mpa_48k_stereo.mp2");
const STEREO_48K_REF: &[u8] = include_bytes!("../../tests/data/mpa_48k_stereo.f32");
const MONO_24K: &[u8] = include_bytes!("../../tests/data/mpa_24k_mono.mp2");
const MONO_24K_REF: &[u8] = include_bytes!("../../tests/data/mpa_24k_mono.f32");
const STEREO_44K: &[u8] = include_bytes!("../../tests/data/mpa_44k_stereo.mp2");
const LAYER3_48K: &[u8] = include_bytes!("../../tests/data/mpa_48k_layer3.mp3");

/// Splits a raw Layer II stream into frames from each header's bitrate, rate and padding.
fn layer2_frames(mut data: &[u8]) -> Vec<&[u8]> {
    const MPEG1_KBPS: [u32; 15] = [
        0, 32, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384,
    ];
    const LSF_KBPS: [u32; 15] = [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160];
    let mut frames = Vec::new();
    while !data.is_empty() {
        assert_eq!(data[0], 0xFF);
        assert_eq!(data[1] & 0xE6, 0xE4, "not a Layer II header");
        let mpeg1 = data[1] & 0x08 != 0;
        let kbps = if mpeg1 { MPEG1_KBPS } else { LSF_KBPS }[usize::from(data[2] >> 4)];
        let rate = [[22050, 24000, 16000], [44100, 48000, 32000]][usize::from(mpeg1)]
            [usize::from((data[2] >> 2) & 3)];
        let size = (144_000 * kbps / rate + u32::from((data[2] >> 1) & 1)) as usize;
        frames.push(&data[..size]);
        data = &data[size..];
    }
    frames
}

fn f32s(bytes: &[u8]) -> Vec<f32> {
    bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| f32::from_le_bytes(*b))
        .collect()
}

fn create(channels: u32, rate: u32, layers: u32) -> *mut c_void {
    let h = bale_mpa_create(channels, rate, layers);
    assert!(!h.is_null());
    h
}

fn empty_block() -> BaleMpaBlock {
    BaleMpaBlock {
        pcm: core::ptr::null(),
        channels: 0,
        sample_rate: 0,
        samples: 0,
        layer: 0,
        reserved: [7; 2],
    }
}

fn decode(h: *mut c_void, packet: &[u8]) -> (i32, BaleMpaBlock, Vec<f32>) {
    let mut block = empty_block();
    // SAFETY: live handle, valid packet and block.
    let rc = unsafe { bale_mpa_decode(h, packet.as_ptr(), packet.len(), &mut block) };
    let pcm = if rc == BLOCK {
        // SAFETY: the block points at samples * channels floats owned by the handle.
        unsafe { core::slice::from_raw_parts(block.pcm, (block.samples * block.channels) as usize) }
            .to_vec()
    } else {
        Vec::new()
    };
    (rc, block, pcm)
}

fn destroy(h: *mut c_void) {
    // SAFETY: handle from bale_mpa_create, not used again.
    unsafe { bale_mpa_destroy(h) };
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

/// One mono MPEG-1 Layer I frame at 48 kHz, 32 kb/s (32 bytes, no CRC). With `tone`, subband 2 carries
/// 4-bit samples alternating between its extremes; otherwise every allocation is zero (silence).
fn layer1_mono_frame(tone: bool) -> Vec<u8> {
    let mut w = BitWriter::default();
    w.put(0xFFF, 12); // sync
    w.put(1, 1); // MPEG-1
    w.put(0b11, 2); // Layer I
    w.put(1, 1); // no CRC
    w.put(1, 4); // 32 kb/s
    w.put(1, 2); // 48 kHz
    w.put(0, 2); // no padding, private bit
    w.put(0b11, 2); // mono
    w.put(0, 6); // mode extension, copyright, original, emphasis
    for sb in 0..32 {
        w.put(if tone && sb == 2 { 3 } else { 0 }, 4);
    }
    if tone {
        w.put(10, 6); // scalefactor
        for i in 0..12 {
            w.put(if i % 2 == 0 { 0b1111 } else { 0b0001 }, 4);
        }
    }
    while w.bytes.len() < 32 {
        w.put(0, 8);
    }
    assert_eq!(w.bytes.len(), 32);
    w.bytes
}

fn check_against_reference(stream: &[u8], reference: &[u8], channels: u32, rate: u32) {
    let reference = f32s(reference);
    let h = create(channels, rate, LAYER_2);
    let mut out = Vec::new();
    for frame in layer2_frames(stream) {
        let (rc, block, pcm) = decode(h, frame);
        assert_eq!(rc, BLOCK);
        assert_eq!(block.channels, channels);
        assert_eq!(block.sample_rate, rate);
        assert_eq!(block.samples, 1152);
        assert_eq!(block.layer, 2);
        assert_eq!(block.reserved, [0; 2]);
        out.extend_from_slice(&pcm);
    }
    destroy(h);
    assert_eq!(out.len(), reference.len());
    let max = out
        .iter()
        .zip(&reference)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0f32, f32::max);
    // The Linux A/B measured at most 2.25e-6 against FFmpeg's float decoder.
    assert!(max < 1e-5, "max difference {max}");
    assert!(
        reference.iter().any(|&s| s.abs() > 0.05),
        "reference is silent"
    );
}

#[test]
fn abi_version_is_one() {
    assert_eq!(bale_mpa_abi_version(), 1);
}

#[test]
fn stereo_48k_matches_ffmpeg() {
    check_against_reference(STEREO_48K, STEREO_48K_REF, 2, 48000);
}

#[test]
fn mono_24k_lsf_matches_ffmpeg() {
    check_against_reference(MONO_24K, MONO_24K_REF, 1, 24000);
}

#[test]
fn stereo_44k_decodes_including_a_padded_frame() {
    let frames = layer2_frames(STEREO_44K);
    assert!(frames.iter().any(|f| f.len() == 418) && frames.iter().any(|f| f.len() == 417));
    let h = create(2, 44100, LAYER_1 | LAYER_2);
    for frame in frames {
        let (rc, block, _) = decode(h, frame);
        assert_eq!((rc, block.samples, block.sample_rate), (BLOCK, 1152, 44100));
    }
    destroy(h);
}

#[test]
fn layer1_frames_decode_384_samples() {
    let h = create(1, 48000, LAYER_1);
    let (rc, block, pcm) = decode(h, &layer1_mono_frame(false));
    assert_eq!(rc, BLOCK);
    assert_eq!((block.layer, block.samples, block.channels), (1, 384, 1));
    assert!(pcm.iter().all(|&s| s == 0.0));
    let (rc, block, pcm) = decode(h, &layer1_mono_frame(true));
    assert_eq!((rc, block.layer, block.samples), (BLOCK, 1, 384));
    assert!(pcm.iter().all(|s| s.is_finite() && s.abs() <= 1.5));
    assert!(
        pcm.iter().any(|&s| s.abs() > 1e-3),
        "tone frame decoded silent"
    );
    destroy(h);

    // A Layer II-only handle refuses Layer I.
    let h = create(1, 48000, LAYER_2);
    assert_eq!(decode(h, &layer1_mono_frame(true)).0, E_FORMAT);
    destroy(h);
}

#[test]
fn format_changes_return_e_format_and_the_handle_stays_usable() {
    let frame = layer2_frames(STEREO_48K)[1];
    // Rate change, channel change, layer not enabled.
    for (h, packet) in [
        (create(2, 48000, LAYER_2), layer2_frames(STEREO_44K)[0]),
        (create(2, 48000, LAYER_2), layer2_frames(MONO_24K)[0]),
        (create(1, 48000, LAYER_2), frame),
        (create(2, 44100, LAYER_2), frame),
        (create(2, 48000, LAYER_1), frame),
        (create(2, 48000, LAYER_1 | LAYER_2), LAYER3_48K),
    ] {
        let (rc, block, _) = decode(h, packet);
        assert_eq!(rc, E_FORMAT);
        assert_eq!(block.reserved, [7; 2], "block was written");
        destroy(h);
    }
    let h = create(2, 48000, LAYER_2);
    assert_eq!(decode(h, LAYER3_48K).0, E_FORMAT);
    assert_eq!(decode(h, frame).0, BLOCK);
    destroy(h);
}

#[test]
fn create_rejects_each_bad_argument() {
    for rate in SAMPLE_RATES {
        for channels in [1, 2] {
            for layers in [LAYER_1, LAYER_2, LAYER_1 | LAYER_2] {
                destroy(create(channels, rate, layers));
            }
        }
    }
    for channels in [0, 3, 6, u32::MAX] {
        assert!(bale_mpa_create(channels, 48000, LAYER_2).is_null());
    }
    for rate in [0, 8000, 11025, 12000, 96000, u32::MAX] {
        assert!(bale_mpa_create(2, rate, LAYER_2).is_null());
    }
    for layers in [0, 4, 6, 7, 8, u32::MAX] {
        assert!(bale_mpa_create(2, 48000, layers).is_null());
    }
}

#[test]
fn decode_rejects_null_and_empty() {
    let h = create(2, 48000, LAYER_2);
    let mut block = empty_block();
    let frame = layer2_frames(STEREO_48K)[0];
    // SAFETY: argument validation with null/empty inputs.
    unsafe {
        assert_eq!(
            bale_mpa_decode(
                core::ptr::null_mut(),
                frame.as_ptr(),
                frame.len(),
                &mut block
            ),
            E_ARG
        );
        assert_eq!(
            bale_mpa_decode(h, core::ptr::null(), frame.len(), &mut block),
            E_ARG
        );
        assert_eq!(bale_mpa_decode(h, frame.as_ptr(), 0, &mut block), E_ARG);
        assert_eq!(
            bale_mpa_decode(h, frame.as_ptr(), frame.len(), core::ptr::null_mut()),
            E_ARG
        );
        bale_mpa_destroy(core::ptr::null_mut());
    }
    assert_eq!(decode(h, frame).0, BLOCK);
    destroy(h);
}

#[test]
fn bad_packets_return_e_data_and_the_handle_stays_usable() {
    let h = create(2, 48000, LAYER_2);
    let frame = layer2_frames(STEREO_48K)[2];
    let garbage: Vec<u8> = (0..600u32).map(|i| (i * 37 + 11) as u8).collect();
    for packet in [
        &frame[..frame.len() / 2],
        &frame[..4],
        &[0u8; 576][..],
        &garbage[..],
        &[0xFF][..],
    ] {
        assert_eq!(
            decode(h, packet).0,
            E_DATA,
            "{:02x?}",
            &packet[..packet.len().min(8)]
        );
    }
    assert_eq!(decode(h, frame).0, BLOCK);
    destroy(h);
}

#[test]
fn mutated_packets_never_panic() {
    // Calls the decoder directly, not the export, so a panic fails the test instead of being caught.
    let mut decoder = MpaDecoder::new(2, 48000, LAYER_1 | LAYER_2);
    let sources: Vec<Vec<u8>> = layer2_frames(STEREO_48K)
        .into_iter()
        .chain(layer2_frames(MONO_24K))
        .chain(layer2_frames(STEREO_44K))
        .map(<[u8]>::to_vec)
        .chain([LAYER3_48K.to_vec(), layer1_mono_frame(true)])
        .collect();
    let mut state = 0x9E37_79B9_7F4A_7C15u64;
    let mut next = move |n: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % n as u64) as usize
    };
    let mut counts = [0usize; 3];
    for _ in 0..3000 {
        let mut packet = sources[next(sources.len())].clone();
        match next(4) {
            0 => {
                for _ in 0..1 + next(8) {
                    let bit = next(packet.len() * 8);
                    packet[bit / 8] ^= 1 << (bit % 8);
                }
            }
            1 => packet.truncate(1 + next(packet.len())),
            2 => {
                for byte in &mut packet[4..] {
                    *byte = next(256) as u8;
                }
            }
            _ => {
                let i = next(4);
                packet[i] = next(256) as u8;
            }
        }
        let mut block = empty_block();
        let rc = decoder.decode(&packet, &mut block);
        match rc {
            BLOCK => {
                counts[0] += 1;
                assert!(matches!(block.samples, 384 | 1152));
            }
            E_DATA => counts[1] += 1,
            E_FORMAT => counts[2] += 1,
            other => panic!("unexpected result {other}"),
        }
    }
    assert!(counts.iter().all(|&c| c > 0), "{counts:?}");
}

#[test]
fn decode_after_reset_matches_a_fresh_handle() {
    for (stream, channels, rate) in [(STEREO_48K, 2, 48000), (MONO_24K, 1, 24000)] {
        let frames = layer2_frames(stream);
        let n = frames.len() - 1;
        let fresh = create(channels, rate, LAYER_2);
        let (rc, _, expected) = decode(fresh, frames[n]);
        assert_eq!(rc, BLOCK);
        destroy(fresh);

        let h = create(channels, rate, LAYER_2);
        for frame in &frames[..n] {
            assert_eq!(decode(h, frame).0, BLOCK);
        }
        // Without a reset, frame N carries the earlier frames' filterbank state.
        let (_, _, carried) = decode(h, frames[n]);
        assert_ne!(carried, expected, "the filterbank carried no state");
        // SAFETY: live handle; null is a no-op.
        unsafe {
            bale_mpa_reset(h);
            bale_mpa_reset(core::ptr::null_mut());
        }
        let (rc, _, after_reset) = decode(h, frames[n]);
        assert_eq!(rc, BLOCK);
        let bits = |pcm: &[f32]| pcm.iter().map(|s| s.to_bits()).collect::<Vec<_>>();
        assert_eq!(bits(&after_reset), bits(&expected));
        destroy(h);
    }
}

#[test]
fn reset_after_panic_keeps_the_create_arguments() {
    let mut decoder = MpaDecoder::new(1, 24000, LAYER_2);
    decoder.reset_after_panic();
    let mut block = empty_block();
    assert_eq!(
        decoder.decode(layer2_frames(MONO_24K)[0], &mut block),
        BLOCK
    );
    assert_eq!((block.channels, block.sample_rate), (1, 24000));
}
