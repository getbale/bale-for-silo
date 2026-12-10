//! Compile the public audio tap header as C and C++, checking it against Rust's actual layout and constants
//! (the FFmpegInteropX fork includes it). Linux CI has cc/c++.
#![cfg(not(windows))]
use bale_gpu::audio_tap::*;
use std::mem::{align_of, offset_of, size_of};
use std::process::Command;

#[test]
fn c_and_cpp_header_match_rust() {
    let mut source = String::from("#include <stddef.h>\n#include \"bale_audio_tap.h\"\n");
    macro_rules! record {
        ($ty:ty, $($field:ident),+ $(,)?) => {{
            source.push_str(&format!(
                "CHECK(sizeof({}) == {});\nCHECK(ALIGN({}) == {});\n",
                stringify!($ty),
                size_of::<$ty>(),
                stringify!($ty),
                align_of::<$ty>()
            ));
            $(source.push_str(&format!(
                "CHECK(offsetof({}, {}) == {});\n",
                stringify!($ty),
                stringify!($field),
                offset_of!($ty, $field)
            ));)+
        }};
    }
    record!(
        BaleAudioTapState,
        armed,
        status,
        channels,
        sample_rate,
        channel_mask,
        frames,
        capacity_frames,
        requested_seconds,
        blocks,
        gaps,
        discontinuities,
        switches,
        errors,
        events,
        events_lost,
        first_pts_100ns,
        last_pts_100ns
    );
    record!(
        BaleAudioTapEffectInfo,
        requested,
        insert_hr,
        attempts,
        input_format,
        channels,
        sample_rate,
        samples,
        frames,
        last_error_hr,
        type_refusals
    );
    // Function pointer assignments check every export's C declaration (the fork's four exactly as ABI 1 fixed them).
    source.push_str(
        "static uint32_t (*abi_version)(void) = &bale_audio_tap_abi_version;\n\
         static int32_t (*is_armed)(uint32_t) = &bale_audio_tap_armed;\n\
         static int32_t (*write_pcm)(uint32_t, const float*, uint32_t, uint32_t, uint32_t, uint64_t, int64_t, uint32_t) = &bale_audio_tap_write;\n\
         static int32_t (*write_event)(uint32_t, uint32_t, int64_t, uint32_t) = &bale_audio_tap_event;\n\
         static int32_t (*arm)(uint32_t, uint32_t) = &bale_audio_tap_arm;\n\
         static int32_t (*get_state)(uint32_t, BaleAudioTapState*) = &bale_audio_tap_state;\n\
         static int32_t (*stop)(uint32_t) = &bale_audio_tap_stop;\n\
         static int32_t (*take_wav)(uint32_t, uint8_t*, uint64_t, uint64_t*) = &bale_audio_tap_take_wav;\n\
         static int32_t (*take_log)(uint32_t, uint8_t*, uint64_t, uint64_t*) = &bale_audio_tap_take_log;\n\
         static int32_t (*disarm)(uint32_t) = &bale_audio_tap_disarm;\n\
         static int32_t (*effect)(int32_t, BaleAudioTapEffectInfo*) = &bale_audio_tap_effect;\n",
    );
    let unsigned = [
        ("BALE_AUDIO_TAP_PRE", PRE),
        ("BALE_AUDIO_TAP_POST", POST),
        ("BALE_AUDIO_TAP_EVENT_DISCONTINUITY", EVENT_DISCONTINUITY),
        ("BALE_AUDIO_TAP_EVENT_SWITCH", EVENT_SWITCH),
        ("BALE_AUDIO_TAP_STREAM_UNKNOWN", STREAM_UNKNOWN),
        ("BALE_AUDIO_TAP_STATUS_IDLE", STATUS_IDLE),
        ("BALE_AUDIO_TAP_STATUS_ARMED", STATUS_ARMED),
        ("BALE_AUDIO_TAP_STATUS_FULL", STATUS_FULL),
        ("BALE_AUDIO_TAP_STATUS_STOPPED", STATUS_STOPPED),
        (
            "BALE_AUDIO_TAP_STATUS_FORMAT_CHANGED",
            STATUS_FORMAT_CHANGED,
        ),
        ("BALE_AUDIO_TAP_MAX_SECONDS", MAX_SECONDS),
        ("BALE_AUDIO_TAP_EFFECT_FORMAT_NONE", EFFECT_FORMAT_NONE),
        (
            "BALE_AUDIO_TAP_EFFECT_FORMAT_FLOAT32",
            EFFECT_FORMAT_FLOAT32,
        ),
        ("BALE_AUDIO_TAP_EFFECT_FORMAT_PCM16", EFFECT_FORMAT_PCM16),
        ("BALE_AUDIO_TAP_EFFECT_FORMAT_PCM24", EFFECT_FORMAT_PCM24),
        ("BALE_AUDIO_TAP_EFFECT_FORMAT_PCM32", EFFECT_FORMAT_PCM32),
    ];
    for (name, value) in unsigned {
        source.push_str(&format!("CHECK({name} == {value}u);\n"));
    }
    for (name, value) in [
        ("BALE_AUDIO_TAP_E_NOT_ARMED", E_NOT_ARMED),
        ("BALE_AUDIO_TAP_E_ARG", E_ARG),
        ("BALE_AUDIO_TAP_E_FORMAT", E_FORMAT),
        ("BALE_AUDIO_TAP_E_FULL", E_FULL),
        ("BALE_AUDIO_TAP_E_EMPTY", E_EMPTY),
        ("BALE_AUDIO_TAP_E_SPACE", E_SPACE),
        ("BALE_AUDIO_TAP_E_MEMORY", E_MEMORY),
        ("BALE_AUDIO_TAP_EFFECT_NOT_TRIED", EFFECT_NOT_TRIED),
    ] {
        source.push_str(&format!("CHECK({name} == ({value}));\n"));
    }
    // The fixed ABI 1 values the fork was built against.
    source.push_str(
        "CHECK(BALE_AUDIO_TAP_PRE == 1u && BALE_AUDIO_TAP_POST == 2u);\n\
         CHECK(BALE_AUDIO_TAP_EVENT_DISCONTINUITY == 1u && BALE_AUDIO_TAP_EVENT_SWITCH == 2u);\n\
         CHECK(BALE_AUDIO_TAP_PTS_NONE == INT64_MIN);\n",
    );
    assert_eq!(PTS_NONE, i64::MIN);
    assert_eq!(bale_audio_tap_abi_version(), 1);

    let dir = std::env::temp_dir().join(format!("bale-audio-tap-header-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (compiler, extension, standard, prefix) in [
        (
            "cc",
            "c",
            "-std=c11",
            "#define CHECK(x) _Static_assert(x, #x)\n#define ALIGN(x) _Alignof(x)\n",
        ),
        (
            "c++",
            "cpp",
            "-std=c++11",
            "#define CHECK(x) static_assert(x, #x)\n#define ALIGN(x) alignof(x)\n",
        ),
    ] {
        let path = dir.join(format!("layout.{extension}"));
        std::fs::write(&path, format!("{prefix}{source}")).unwrap();
        let result = Command::new(compiler)
            .args([standard, "-Werror", "-fsyntax-only", "-I"])
            .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/include"))
            .arg(&path)
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "header layout ({compiler}): {}",
            String::from_utf8_lossy(&result.stderr)
        );
    }
    std::fs::remove_dir_all(dir).unwrap();
}
