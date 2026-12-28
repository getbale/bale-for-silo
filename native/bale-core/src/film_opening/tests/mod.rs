mod debug_route;
mod recorded;
mod rule_cases;
mod rules;
mod settings_cases;

use serde_json::{Value, json};

use super::{Opening, Question};
use crate::formatting::test_files::files;
use crate::models::FileVersion;

/// The answer to a question written as C# writes it.
fn open(question: Value, files: &[FileVersion]) -> Opening {
    let question: Question = serde_json::from_value(question).expect("a question");
    question.answer(files)
}

/// An H.264 original at 1080p with these audio tracks, on a 1080p television, in a release build.
fn question() -> Value {
    json!({
        "plan": {
            "delivery": "original_http",
            "source": {"media_file_id": "film", "video_codec": "h264", "width": 1920, "height": 1080, "bit_depth": 8, "dynamic_range": "sdr"},
            "selected_tracks": {"audio": {"id": "audio", "index": 1}},
        },
        "file": "film",
        "stream": "file",
        "place": 0.0,
        "resumes": false,
        "paused": false,
        "attempt": {
            "ffmpeg_enabled": true,
            "force_ffmpeg": false,
            "hls_through_ffmpeg": true,
            "hardware_only_above_1080p": false,
            "has_hdr_output": false,
            "hardware_decode": [],
            "software_decode": [],
            "sdr_downscale_declined": false,
            "av1_decoder": "rav1g",
            "rav1g_withdrawn": false,
            "sdr_white_nits": 100,
        },
        "display": {"width": 1920, "height": 1080, "bits_per_pixel": 24},
        "console": {
            "wrapper": "2.1.0-bale.148",
            "stage": true,
            "stage_p010": true,
            "stage_downscale": true,
            "stage_sdr_downscale": true,
            "stage_dithered_nv12": true,
            "rav1g_usable": true,
            "dolby_output": 0,
        },
    })
}

fn film(audio_tracks: usize) -> Vec<FileVersion> {
    let tracks = vec![json!({"codec": "aac"}); audio_tracks];
    files(json!([{"file_id": "film", "codec_video": "h264", "audio_tracks": tracks}]))
}

/// A question that differs in these fields, each by its place in it.
fn changed(changes: &[(&str, Value)]) -> Value {
    let mut question = question();
    for (place, value) in changes {
        *question
            .pointer_mut(place)
            .expect("a field of the question") = value.clone();
    }
    question
}
