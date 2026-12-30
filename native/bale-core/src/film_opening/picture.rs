//! The film's picture after its decoder: the source's options that depend on the display, the engine's output, how far
//! ahead frames are kept, and what is checked of them.

use serde::Serialize;

use super::settings::above_1080p;
use super::sound::choose_aac_decoder;
use super::{FfmpegSource, Overrides, Question, Settings};
use crate::av1_decoder::{self, SourceFacts};
use crate::engine_output::{self, EngineOutput, EngineRoute};
use crate::models::FileVersion;
use crate::route::RouteDecision;

/// The format of the engine's own surfaces.
#[derive(Debug, Serialize)]
pub struct EngineTarget {
    /// bale_gpu's number for it.
    pub code: u32,
    pub lines: Vec<String>,
}

/// What a film's decoded frames are checked for. An unexpected one is never shown: the mount fails.
#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Guard {
    Rav1g(Rav1gGuard),
    Stage(StageGuard),
}

/// Direct output has rav1g's mark and the source's depth and colours; output of the stage is marked as that is. Unmarked
/// output is dav1d's, which the open fell back to, and is accepted.
#[derive(Debug, PartialEq, Serialize)]
pub struct Rav1gGuard {
    pub source: SourceFacts,
    pub sdr_display: bool,
    /// bale_gpu can't write P010.
    pub nv12_only: bool,
    /// NV12 was asked for.
    pub nv12_requested: bool,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct StageGuard {
    /// The stage's mark is needed. Without it only the base layer's stream is checked.
    pub tone_map: bool,
    pub base_layer: bool,
    pub nv12_only: bool,
    pub nv12_requested: bool,
    pub software_stage: bool,
}

impl Question {
    /// The whole of what FFmpegInteropX is told, and the engine's output with it.
    pub(super) fn ffmpeg_source(
        &self,
        route: &RouteDecision,
        files: &[FileVersion],
    ) -> (FfmpegSource, EngineOutput) {
        let software_video = self.is_software_video(route);
        let av1 = av1_decoder::route(&self.av1_args(route), files);
        let rav1g = av1.rav1g && software_video;
        let mut settings_lines = Vec::new();
        let settings = self.video_settings(route, &av1, &mut settings_lines);
        let refused = settings.as_ref().err().copied();
        let mut settings = settings.unwrap_or_else(|_| Settings::untouched());
        let mut lines = Vec::new();
        let options = &mut settings.options;
        self.fit_display(route, options, &mut lines);
        let downscales = rav1g && av1.downscale_stage;
        let (output, stage_is_8_bit) =
            self.choose_stage_depth(route, downscales, options, &mut lines, files);
        // The engine gives FFmpegInteropX no playback session, without which it wouldn't seek to keyframes.
        options.set("bale_fast_seek_without_session", "1");
        let opens_at_start = self.open_at_start(&mut settings);
        let file = self.file_in_catalog(files);
        let count = file.map(|file| file.audio_tracks.as_ref().map_or(0, Vec::len));
        self.open_with_audio(count, &mut settings, &mut lines);
        choose_aac_decoder(file, &mut settings, &mut lines);
        let (audio_switch_in_place, own_decoders) =
            self.choose_audio_decoders(&mut settings, &mut lines);
        if refused.is_some() {
            lines.clear();
        }
        let source = FfmpegSource {
            decoder_line: rav1g.then(|| rav1g_line(&av1)),
            settings_lines,
            lines,
            refused,
            opens_at_start,
            audio_switch_in_place,
            own_decoders,
            buffer_ms: self.buffer_ms(route, &av1, rav1g, software_video),
            guard: self.guard(route, &av1, rav1g, stage_is_8_bit),
            settings,
            av1,
            rav1g,
            software_video,
        };
        (source, output)
    }

    fn av1_args(&self, route: &RouteDecision) -> av1_decoder::RouteArgs {
        av1_decoder::RouteArgs {
            selected: self.attempt.av1_decoder.clone(),
            library_usable: self.console.rav1g_usable,
            software_video: route.software_video,
            video_codec: route.video_codec.clone(),
            video_width: route.video_width,
            video_height: route.video_height,
            display_width: self.display.width,
            display_height: self.display.height,
            sdr_display: !self.attempt.has_hdr_output,
            withdrawn: self.attempt.rav1g_withdrawn,
            plan: self.plan.clone(),
        }
    }

    fn file_in_catalog<'a>(&self, files: &'a [FileVersion]) -> Option<&'a FileVersion> {
        let id = self.file.as_deref()?;
        files
            .iter()
            .find(|file| file.file_id.as_deref() == Some(id))
    }

    /// The engine's output and the depth of the stage are one decision. On an 8-bit SDR display the stage, or rav1g's own
    /// pass, is asked for dithered NV12; where no stage is set up after all, the output is decided again without it.
    fn choose_stage_depth(
        &self,
        route: &RouteDecision,
        rav1g_downscales: bool,
        options: &mut super::MediaOptions,
        lines: &mut Vec<String>,
        files: &[FileVersion],
    ) -> (EngineOutput, bool) {
        let output = self.engine_output(
            route,
            rav1g_downscales,
            self.console.stage_dithered_nv12,
            files,
        );
        let wants_8_bit = output.stage_output_depth == 8;
        let has_stage = route.console_stage() || rav1g_downscales;
        let is_set_up = options.has("bale_tonemap")
            || rav1g_downscales && options.has("bale_tonemap_output_width");
        let asks = has_stage && wants_8_bit && is_set_up;
        if has_stage {
            if asks {
                options.set("bale_tonemap_output_depth", "8");
            }
            lines.push(format!(
                "player: stage 8-bit output {} ({})",
                if asks { "requested" } else { "not requested" },
                if wants_8_bit && !asks {
                    "stage not configured"
                } else {
                    output.stage_reason
                }
            ));
        }
        if wants_8_bit && !asks {
            return (
                self.engine_output(route, rav1g_downscales, false, files),
                false,
            );
        }
        (output, asks)
    }

    pub(super) fn engine_output(
        &self,
        route: &RouteDecision,
        rav1g_downscales: bool,
        stage_dithers: bool,
        files: &[FileVersion],
    ) -> EngineOutput {
        let ceiling = self.overrides.as_ref().map(Overrides::output_depth);
        let args = engine_output::DecideArgs {
            plan: self.plan.clone(),
            route: EngineRoute::from(route),
            stage_p010: self.console.stage_p010,
            stage_nv12_dithered: stage_dithers,
            rav1g_downscale: rav1g_downscales,
            display_bits_per_pixel: self.display.bits_per_pixel,
            ceiling: ceiling.unwrap_or_default(),
        };
        engine_output::decide(&args, files)
    }

    pub(super) fn engine_target(&self, output: &EngineOutput) -> EngineTarget {
        let mut lines = Vec::new();
        if output.frames == "unknown" {
            lines.push("player: engine output depth unknown; bgra kept".to_owned());
        }
        let debug = self.overrides.as_ref();
        let forced = debug.and_then(Overrides::engine_target);
        let (code, name) = match forced {
            Some(forced) => forced,
            None => (
                if output.target == "rgb10" { 2 } else { 0 },
                output.target.to_owned(),
            ),
        };
        let display = self
            .display
            .bits_per_pixel
            .map_or_else(|| "unknown".to_owned(), |bits| format!("{bits}bpp"));
        lines.push(format!(
            "player: engine output={name} frames={} display={display} reason={}",
            output.frames, output.reason
        ));
        EngineTarget { code, lines }
    }

    /// The renderer otherwise asks only about 0.3 s ahead, too little for a software decoder's slow pictures.
    fn buffer_ms(
        &self,
        route: &RouteDecision,
        av1: &av1_decoder::RouteDecision,
        rav1g: bool,
        software_video: bool,
    ) -> Option<i32> {
        let debug = self.overrides.as_ref().and_then(Overrides::buffer_ms);
        let software = || {
            let large = above_1080p(route.video_width, route.video_height);
            software_video.then_some(if large { 500 } else { 1000 })
        };
        debug.or(av1.buffer_ms.filter(|_| rav1g)).or_else(software)
    }

    fn guard(
        &self,
        route: &RouteDecision,
        av1: &av1_decoder::RouteDecision,
        rav1g: bool,
        nv12_requested: bool,
    ) -> Option<Guard> {
        let nv12_only = !self.console.stage_p010;
        if rav1g {
            return Some(Guard::Rav1g(Rav1gGuard {
                source: av1.source.clone(),
                sdr_display: !self.attempt.has_hdr_output,
                nv12_only,
                nv12_requested,
            }));
        }
        let base_layer = route.dolby_vision7_base_layer;
        let removed = Overrides::removes_stage;
        let tone_map =
            route.console_stage() && (base_layer || !self.overrides.as_ref().is_some_and(removed));
        (tone_map || base_layer).then_some(Guard::Stage(StageGuard {
            tone_map,
            base_layer,
            nv12_only,
            nv12_requested,
            software_stage: route.software_video,
        }))
    }
}

fn rav1g_line(rav1g: &av1_decoder::RouteDecision) -> String {
    let output = match (rav1g.output_width, rav1g.output_height) {
        (Some(width), Some(height)) => format!("{width}x{height}"),
        _ => "source".into(),
    };
    let buffer = rav1g
        .buffer_ms
        .map_or_else(String::new, |ms| ms.to_string());
    let tone_map = if rav1g.tone_map { "True" } else { "False" };
    format!("player: AV1 decoder rav1g buffer={buffer} ms output={output} tonemap={tone_map}")
}
