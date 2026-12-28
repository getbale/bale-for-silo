//! What a file of the debug server's is told: PlayerPage.DebugUrl.cs had these words.

use serde_json::json;

use super::question;
use crate::film_opening::{DebugFileRoute, Opening, Overrides, Question};

const LIBRARY: &str = "rav1g.dll loaded";

struct Case {
    question: Question,
    opening: Opening,
    overrides: Overrides,
    has_subtitle: bool,
}

/// A film with this codec that FFmpeg plays without a stage.
fn case(codec: &str) -> Case {
    let question: Question = serde_json::from_value(question()).unwrap();
    let mut opening = question.answer(&[]);
    let route = &mut opening.route;
    route.use_ffmpeg = true;
    route.software_video = false;
    route.software_fallback = false;
    route.console_tone_map = false;
    route.console_downscale = false;
    route.video_codec = Some(codec.to_owned());
    Case {
        question,
        opening,
        overrides: Overrides::default(),
        has_subtitle: false,
    }
}

impl Case {
    fn route(&self) -> DebugFileRoute<'_> {
        DebugFileRoute {
            question: &self.question,
            opening: &self.opening,
            overrides: &self.overrides,
            has_subtitle: self.has_subtitle,
            rav1g: LIBRARY,
        }
    }

    fn refused(&self) -> String {
        self.route().refused().unwrap_or_default()
    }

    fn software(mut self) -> Self {
        self.opening.route.software_video = true;
        self
    }

    fn mapped(mut self) -> Self {
        self.opening.route.console_tone_map = true;
        self
    }

    fn tuned(mut self, overrides: serde_json::Value) -> Self {
        self.overrides = serde_json::from_value(overrides).unwrap();
        self
    }
}

#[test]
fn a_file_the_hardware_takes_plays() {
    let film = case("hevc");
    assert_eq!(film.route().refused(), None);
    assert_eq!(film.route().words(), "route=system codec=hevc stage=False");
    assert_eq!(case("hevc").mapped().route().refused(), None);
}

#[test]
fn a_codec_past_the_hardware_says_why_nothing_else_takes_it() {
    let no_decoder = "wmv9 at this size/rate exceeds the console's hardware decoder and Bale does not software-decode wmv9; no server here to transcode";
    assert_eq!(case("wmv9").software().refused(), no_decoder);

    let outside = case("h264").software();
    assert!(outside.refused().starts_with(
        "h264 is past the console's hardware decoder and outside Bale's software envelope ("
    ));
    let mut old = case("h264").software().mapped();
    old.question.console.wrapper = "2.1.0-bale.79".to_owned();
    assert!(
        (old.refused())
            .starts_with("h264 past the console's hardware decoder needs FFmpeg software, and")
    );
}

#[test]
fn a_software_fallback_plays_and_is_named() {
    let mut inside = case("h264").software();
    inside.opening.route.software_fallback = true;
    assert_eq!(inside.route().refused(), None);
    let words = "route=software codec=h264 stage=False; software fallback (past the hardware decoder, inside the release envelope)";
    assert_eq!(inside.route().words(), words);
    let inside = inside.mapped();
    let words = "route=software codec=h264 stage=True; software fallback (past the hardware decoder, inside the release envelope, through the console stage)";
    assert_eq!(inside.route().words(), words);

    let tuned = case("vp9")
        .software()
        .tuned(json!({ "software_fallback": true }));
    assert_eq!(tuned.route().refused(), None);
    let words = "route=software codec=vp9 stage=False; debug software fallback (past the release envelope; release builds refuse it)";
    assert_eq!(tuned.route().words(), words);
}

#[test]
fn a_subtitle_stream_needs_ffmpeg() {
    let mut film = case("hevc");
    film.has_subtitle = true;
    assert_eq!(film.route().refused(), None);
    film.opening.route.use_ffmpeg = false;
    let refused = "sub= needs the FFmpeg route; this file takes the system route (debug: scripts/bale-debug.sh ffmpeg direct forces it)";
    assert_eq!(film.refused(), refused);
}

#[test]
fn a_tone_map_needs_ffmpeg_a_stage_and_frames_it_takes() {
    let mut film = case("hevc").mapped();
    film.opening.route.use_ffmpeg = false;
    let refused = "tone map declined: FFmpeg is disabled or the codec is unsupported";
    assert_eq!(film.refused(), refused);

    let mut film = case("hevc").mapped();
    film.question.console.stage = false;
    let refused = "console stage declined: runtime is unavailable";
    assert_eq!(film.refused(), refused);

    let refused = "tone map declined: requires HEVC/VP9, software H.264 or rav1g AV1";
    assert_eq!(case("h264").mapped().refused(), refused);

    let mut film = case("av1").software().mapped();
    assert_eq!(film.route().refused(), None);
    film.question.console.rav1g_usable = false;
    let library = "tone map declined: AV1 needs rav1g (rav1g.dll loaded)";
    assert_eq!(film.refused(), library);
    film.question.attempt.av1_decoder = "dav1d".to_owned();
    assert_eq!(film.refused(), refused);
}

#[test]
fn av1_says_what_became_of_rav1g() {
    let ends = |film: &Case, end: &str| {
        let words = film.route().words();
        assert!(words.ends_with(end), "{words}");
    };
    let mut film = case("av1").software();
    ends(
        &film,
        "; rav1g declined: route is not software AV1 or decoder was withdrawn",
    );
    let mut source = film.question.clone();
    source.plan.source.as_mut().unwrap().video_codec = Some("av1".to_owned());
    film.opening.source = source.answer(&[]).source;
    ends(&film, "; rav1g requested (no server fps/size claim gate)");
    film.question.console.rav1g_usable = false;
    ends(&film, "; rav1g unavailable (rav1g.dll loaded); dav1d");
    film.question.attempt.av1_decoder = "dav1d".to_owned();
    ends(&film, "; rav1g not selected (av1-decoder dav1d)");
    let film = film.tuned(json!({ "decoder": "auto" }));
    ends(&film, "; rav1g not applied: ffmpeg-tune decoder override");
}
