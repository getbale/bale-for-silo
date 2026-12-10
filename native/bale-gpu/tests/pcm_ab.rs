//! Opt-in A/B against FFmpeg's PCM decoders: `BALE_PCM_AB_DIR=<dir> cargo nextest run --run-ignored all pcm_ab`,
//! where `<dir>` holds one sub-directory per fixture with `meta.json` (ffprobe stream), `packets.bin` (demuxed
//! packets, each prefixed with its u32 LE length), `ref.raw` (FFmpeg's decoded frames in its sample format) and
//! `ref_frames.txt` (per frame: samples, channels, rate, layout name). Each fixture must match byte for byte,
//! with the same samples and channels per frame and, for Blu-ray/DVD, FFmpeg's layout per frame.
use bale_gpu::pcm::*;
use std::fs;

fn json_str<'a>(meta: &'a str, key: &str) -> &'a str {
    let at = meta.find(&format!("\"{key}\":")).unwrap() + key.len() + 3;
    let rest = meta[at..].trim_start().trim_start_matches('"');
    &rest[..rest.find(['"', ',', '}']).unwrap()]
}

fn layout_name(mask: u64) -> &'static str {
    match mask {
        0x4 => "mono",
        0x3 => "stereo",
        0xB => "2.1",
        0x7 => "3.0",
        0x103 => "3.0(back)",
        0x107 => "4.0",
        0x603 => "quad(side)",
        0x607 => "5.0(side)",
        0x37 => "5.0",
        0x60F => "5.1(side)",
        0x3F => "5.1",
        0x70F => "6.1",
        0x637 => "7.0",
        0x63F => "7.1",
        _ => "?",
    }
}

#[test]
#[ignore = "needs BALE_PCM_AB_DIR with FFmpeg reference output"]
fn pcm_ab() {
    let root = std::env::var("BALE_PCM_AB_DIR").expect("BALE_PCM_AB_DIR");
    let mut dirs: Vec<_> = fs::read_dir(&root)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    dirs.sort();
    let mut failed = Vec::new();
    for dir in &dirs {
        let meta = fs::read_to_string(dir.join("meta.json")).unwrap();
        let codec = match json_str(&meta, "codec_name") {
            "pcm_u8" => CODEC_U8,
            "pcm_s8" => CODEC_S8,
            "pcm_s16le" => CODEC_S16LE,
            "pcm_s16be" => CODEC_S16BE,
            "pcm_s24le" => CODEC_S24LE,
            "pcm_s24be" => CODEC_S24BE,
            "pcm_s32le" => CODEC_S32LE,
            "pcm_s32be" => CODEC_S32BE,
            "pcm_f32le" => CODEC_F32LE,
            "pcm_f32be" => CODEC_F32BE,
            "pcm_f64le" => CODEC_F64LE,
            "pcm_f64be" => CODEC_F64BE,
            "pcm_bluray" => CODEC_BLURAY,
            "pcm_dvd" => CODEC_DVD,
            other => panic!("{other}"),
        };
        let header = codec == CODEC_BLURAY || codec == CODEC_DVD;
        let channels: u32 = json_str(&meta, "channels").parse().unwrap();
        let rate: u32 = json_str(&meta, "sample_rate").parse().unwrap();
        let reference = fs::read(dir.join("ref.raw")).unwrap();
        let ref_frames: Vec<(u32, u32, String)> = fs::read_to_string(dir.join("ref_frames.txt"))
            .unwrap()
            .lines()
            .map(|l| {
                let v: Vec<&str> = l.split(' ').collect();
                (
                    v[0].parse().unwrap(),
                    v[1].parse().unwrap_or(0),
                    v.get(3).unwrap_or(&"").to_string(),
                )
            })
            .filter(|f| f.0 > 0)
            .collect();
        let pk = fs::read(dir.join("packets.bin")).unwrap();
        let h = bale_pcm_create(codec, if header { 0 } else { channels }, 0);
        assert!(!h.is_null());
        let (mut out, mut frames, mut pos) = (Vec::new(), Vec::new(), 0);
        while pos + 4 <= pk.len() {
            let n = u32::from_le_bytes(pk[pos..pos + 4].try_into().unwrap()) as usize;
            let p = &pk[pos + 4..pos + 4 + n];
            pos += 4 + n;
            let mut block = std::mem::MaybeUninit::<BalePcmBlock>::zeroed();
            // SAFETY: live handle, readable packet, writable block.
            let code = unsafe { bale_pcm_decode(h, p.as_ptr(), p.len(), block.as_mut_ptr()) };
            if code > 0 {
                // SAFETY: filled on a positive result.
                let b = unsafe { block.assume_init() };
                // SAFETY: `data` holds `bytes` bytes until the next call.
                out.extend_from_slice(unsafe {
                    std::slice::from_raw_parts(b.data.cast::<u8>(), b.bytes as usize)
                });
                frames.push((b.frames, b.channels, b.sample_rate, b.channel_mask));
            }
        }
        // SAFETY: handle from create, not used again.
        unsafe { bale_pcm_destroy(h) };
        let counts = ref_frames.len() == frames.len()
            && ref_frames
                .iter()
                .zip(&frames)
                .all(|(r, m)| r.0 == m.0 && r.1 == m.1);
        let layout = !header
            || ref_frames
                .iter()
                .zip(&frames)
                .all(|(r, m)| m.2 == rate && r.2 == layout_name(m.3));
        let name = dir.file_name().unwrap().to_string_lossy().into_owned();
        let pass = out == reference && counts && layout;
        println!(
            "{} {name} frames={}/{} bytes={}/{}",
            if pass { "PASS" } else { "FAIL" },
            frames.len(),
            ref_frames.len(),
            out.len(),
            reference.len()
        );
        if !pass {
            failed.push(name);
        }
    }
    println!("{}/{} pass", dirs.len() - failed.len(), dirs.len());
    assert!(failed.is_empty(), "{failed:?}");
}
