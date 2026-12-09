//! Integration A/B test comparing `bale_truehd_*` against host `ffmpeg` on local `.thd` samples.
//! Reads the sample directory from `BALE_TRUEHD_SAMPLES` and skips when unset.
#![cfg(not(windows))]
use bale_gpu::truehd::*;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

struct DecodeStats {
    pcm: Vec<u8>,
    channels: u32,
    channel_mask: u64,
    sample_rate: u32,
    total_samples: u64,
    elapsed_secs: f64,
}

fn decode_with_c_abi(path: &Path, max_channels: u32, collect_pcm: bool) -> DecodeStats {
    let input = std::fs::read(path).expect("read .thd sample");
    let handle = bale_truehd_create(max_channels);
    assert!(!handle.is_null(), "bale_truehd_create({max_channels})");

    let mut pcm = Vec::new();
    let mut channels = 0u32;
    let mut channel_mask = 0u64;
    let mut sample_rate = 0u32;
    let mut total_samples = 0u64;

    let mut block = BaleTrueHdBlock {
        pcm: core::ptr::null(),
        channel_mask: 0,
        channels: 0,
        sample_rate: 0,
        samples: 0,
        skipped_units: 0,
        samples_per_unit: 0,
        reserved: [0; 3],
    };

    let start = Instant::now();
    for chunk in input.chunks(64 * 1024) {
        // SAFETY: `handle` is live and `chunk` is a valid byte slice.
        let rc = unsafe { bale_truehd_push(handle, chunk.as_ptr(), chunk.len()) };
        assert_eq!(rc, 0, "bale_truehd_push failed");
        loop {
            // SAFETY: `handle` is live and `block` is writable.
            let rc = unsafe { bale_truehd_pull(handle, &mut block) };
            match rc {
                NEED_INPUT => break,
                BLOCK => {
                    assert!(!block.pcm.is_null());
                    assert!(block.samples > 0);
                    assert_eq!(block.channel_mask.count_ones(), block.channels);
                    assert_eq!(block.reserved, [0; 3]);
                    if channels == 0 {
                        channels = block.channels;
                        channel_mask = block.channel_mask;
                        sample_rate = block.sample_rate;
                    } else {
                        assert_eq!(channels, block.channels);
                        assert_eq!(channel_mask, block.channel_mask);
                        assert_eq!(sample_rate, block.sample_rate);
                    }
                    total_samples += u64::from(block.samples);
                    if collect_pcm {
                        let count = (block.samples as usize) * (block.channels as usize);
                        // SAFETY: `block.pcm` points to `samples * channels` valid `i32`s.
                        let slice = unsafe { core::slice::from_raw_parts(block.pcm, count) };
                        for &s in slice {
                            pcm.extend_from_slice(&s.to_le_bytes());
                        }
                    }
                }
                other => panic!("unexpected bale_truehd_pull result {other} for {path:?}"),
            }
        }
    }
    let elapsed_secs = start.elapsed().as_secs_f64();

    // SAFETY: `handle` was created by `bale_truehd_create` and is not used again.
    unsafe { bale_truehd_destroy(handle) };

    assert!(total_samples > 0, "decoded zero samples from {path:?}");
    DecodeStats {
        pcm,
        channels,
        channel_mask,
        sample_rate,
        total_samples,
        elapsed_secs,
    }
}

#[test]
fn truehd_ab_matches_ffmpeg_and_downmixes() {
    let Some(dir) = std::env::var_os("BALE_TRUEHD_SAMPLES") else {
        eprintln!("BALE_TRUEHD_SAMPLES not set; skipped");
        return;
    };
    let mut samples: Vec<PathBuf> = std::fs::read_dir(&dir)
        .expect("read BALE_TRUEHD_SAMPLES")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|ext| ext == "thd"))
        .collect();
    samples.sort();
    assert!(!samples.is_empty(), "no .thd files in {dir:?}");

    let tmp_dir = std::env::temp_dir().join(format!("bale-truehd-ab-{}", std::process::id()));
    std::fs::create_dir_all(&tmp_dir).unwrap();

    for path in &samples {
        let name = path.file_name().unwrap().to_string_lossy();

        // 1. max_channels = 8: byte-for-byte comparison with FFmpeg.
        let stats8 = decode_with_c_abi(path, 8, true);
        assert_eq!(stats8.channels, 8);
        assert_eq!(stats8.channel_mask, 0x63f);

        let raw_path = tmp_dir.join(format!("{name}.raw"));
        let status = Command::new("ffmpeg")
            .args(["-v", "error", "-y", "-i"])
            .arg(path)
            .args(["-f", "s32le", "-c:a", "pcm_s32le"])
            .arg(&raw_path)
            .status()
            .expect("run ffmpeg");
        assert!(status.success(), "ffmpeg failed on {name}");
        let expected = std::fs::read(&raw_path).expect("read ffmpeg raw output");
        std::fs::remove_file(&raw_path).unwrap();

        assert_eq!(
            stats8.pcm.len(),
            expected.len(),
            "{name}: byte length mismatch (bale={} ffmpeg={})",
            stats8.pcm.len(),
            expected.len()
        );
        assert_eq!(stats8.pcm, expected, "{name}: PCM differs from ffmpeg");

        let audio_secs = stats8.total_samples as f64 / f64::from(stats8.sample_rate);
        let speed_x = audio_secs / stats8.elapsed_secs;
        eprintln!(
            "truehd-ab {name}: bit-exact=yes ch=8 rate={} audio={audio_secs:.2}s decode={:.3}s speed={speed_x:.1}x",
            stats8.sample_rate, stats8.elapsed_secs
        );

        // 2. max_channels = 6 (5.1) and 2 (stereo) decode without error.
        let stats6 = decode_with_c_abi(path, 6, false);
        assert_eq!(stats6.channels, 6);
        assert_eq!(stats6.channel_mask, 0x60f);
        assert_eq!(stats6.total_samples, stats8.total_samples);

        let stats2 = decode_with_c_abi(path, 2, false);
        assert_eq!(stats2.channels, 2);
        assert_eq!(stats2.channel_mask, 0x3);
        assert_eq!(stats2.total_samples, stats8.total_samples);
    }

    std::fs::remove_dir_all(&tmp_dir).unwrap();
}
