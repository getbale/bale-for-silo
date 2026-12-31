//! What a film is opened with: everything about it that follows from its plan, its file, the attempt and the console, in
//! one function without side effects ([`Question::answer`]). Whoever opens the film does what it says.
//!
//! What only the mount itself knows is added while it opens ([`MediaOptions::draw_subtitles`],
//! [`Question::hand_subtitle_packets`], [`MediaOptions::hand_captions`], [`MediaOptions::read_packets`]).

#[cfg(any(test, feature = "debug-probes"))]
mod debug_route;
#[cfg(any(test, feature = "debug-probes"))]
pub mod overrides;
mod picture;
mod settings;
mod sound;
mod start;
mod subtitles;
#[cfg(not(any(test, feature = "debug-probes")))]
mod viewer_build;

use serde::{Deserialize, Serialize};

#[cfg(any(test, feature = "debug-probes"))]
pub use debug_route::DebugFileRoute;
#[cfg(any(test, feature = "debug-probes"))]
pub use overrides::Overrides;
pub use picture::{EngineTarget, Guard, StageGuard};
pub use settings::{DecoderMode, MediaOptions, ReadAhead, Settings};
pub use sound::{DolbyRoute, OwnDecoders, is_dolby, reopens_for_dolby};
pub use start::{StartWindow, rest_of};
#[cfg(not(any(test, feature = "debug-probes")))]
pub use viewer_build::Overrides;

use crate::models::{DecodeClaim, FileVersion, PlaybackPlan};
use crate::route::{self, RouteDecision};
use crate::{av1_decoder, dolby_vision7, tone_map};

/// How the film's bytes come.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum StreamKind {
    /// A file with a length that can be read anywhere.
    File,
    /// One response, forwards only.
    Progressive,
    Hls,
}

impl StreamKind {
    pub fn is_forward_only(self) -> bool {
        self != Self::File
    }
}

/// What the attempt has settled for this film so far.
#[derive(Clone, Debug, Deserialize)]
pub struct AttemptFacts {
    pub ffmpeg_enabled: bool,
    pub force_ffmpeg: bool,
    pub hls_through_ffmpeg: bool,
    pub hardware_only_above_1080p: bool,
    /// The start asked for HDR: the display takes it.
    pub has_hdr_output: bool,
    pub hardware_decode: Vec<DecodeClaim>,
    /// The software decoders it claims now, after any new plan withdrew some.
    pub software_decode: Vec<DecodeClaim>,
    /// A mount with the console's downscale failed.
    pub sdr_downscale_declined: bool,
    /// "rav1g" or "dav1d".
    pub av1_decoder: String,
    /// A mount with rav1g failed.
    pub rav1g_withdrawn: bool,
    /// Settings › Playback › SDR Brightness.
    pub sdr_white_nits: i32,
}

/// The current HDMI mode. 0 is a size that isn't known.
#[derive(Clone, Copy, Debug, Default, Deserialize)]
pub struct DisplayFacts {
    pub width: i64,
    pub height: i64,
    pub bits_per_pixel: Option<i32>,
}

/// What the package's libraries can do on this console.
#[derive(Clone, Debug, Deserialize)]
pub struct ConsoleFacts {
    /// FFmpegInteropX's version, such as "2.1.0-bale.157".
    pub wrapper: String,
    /// bale_gpu has the stage that maps HDR and scales down.
    pub stage: bool,
    pub stage_p010: bool,
    pub stage_downscale: bool,
    pub stage_sdr_downscale: bool,
    pub stage_dithered_nv12: bool,
    pub rav1g_usable: bool,
    /// `bale_gpu_dolby_output`'s last answer.
    pub dolby_output: Option<i32>,
}

#[derive(Clone, Deserialize)]
pub struct Question {
    pub plan: PlaybackPlan,
    /// The file that plays, one of the title's.
    pub file: Option<String>,
    pub stream: StreamKind,
    /// Where the mount plays from, in player seconds.
    pub place: f64,
    /// The place is where the viewer stopped, so that a keyframe near it will do.
    pub resumes: bool,
    pub paused: bool,
    pub attempt: AttemptFacts,
    pub display: DisplayFacts,
    pub console: ConsoleFacts,
    /// The debug server's switches. Always `None` in release builds, which have none.
    #[serde(default)]
    #[cfg_attr(not(any(test, feature = "debug-probes")), serde(skip))]
    pub overrides: Option<Overrides>,
}

#[derive(Debug, Serialize)]
pub struct Opening {
    pub route: RouteDecision,
    /// The route in words for the log.
    pub route_words: &'static str,
    pub window: StartWindow,
    /// Why this film can't be opened at all. No reader is opened for it.
    pub refused: Option<&'static str>,
    pub engine: EngineTarget,
    /// `None`: Windows' own reader plays the file.
    pub source: Option<FfmpegSource>,
}

/// How FFmpegInteropX opens the film, and what is expected of it.
#[derive(Debug, Serialize)]
pub struct FfmpegSource {
    /// The log's line about rav1g.
    pub decoder_line: Option<String>,
    /// The log's lines while the settings are made; a refusal has them too.
    pub settings_lines: Vec<String>,
    /// The log's lines after that.
    pub lines: Vec<String>,
    /// Why these settings can't play the film. Its reader is open by then.
    pub refused: Option<&'static str>,
    pub settings: Settings,
    /// The decoder the film's AV1 takes; of other films only its facts about the source count.
    pub av1: av1_decoder::RouteDecision,
    /// rav1g decodes this film, or dav1d if the open can't have rav1g.
    pub rav1g: bool,
    pub software_video: bool,
    /// The source gives its first picture from the place on, so that nobody has to seek there.
    pub opens_at_start: bool,
    /// The film's audio tracks can be fed into the one that plays.
    pub audio_switch_in_place: bool,
    pub own_decoders: OwnDecoders,
    /// How far ahead the renderer asks for samples. `None`: as FFmpegInteropX has it.
    pub buffer_ms: Option<i32>,
    /// What its decoded frames are checked for.
    pub guard: Option<Guard>,
}

impl Question {
    pub fn answer(&self, files: &[FileVersion]) -> Opening {
        let route = route::decide(self.route_args(), files);
        let source = route.use_ffmpeg.then(|| self.ffmpeg_source(&route, files));
        let output = match &source {
            Some((_, output)) => output.clone(),
            None => self.engine_output(&route, false, false, files),
        };
        Opening {
            route_words: route_words(&route),
            window: self.window(),
            refused: self.refusal(&route),
            engine: self.engine_target(&output),
            source: source.map(|(source, _)| source),
            route,
        }
    }

    fn route_args(&self) -> route::DecideArgs {
        let (attempt, console) = (&self.attempt, &self.console);
        route::DecideArgs {
            plan: self.plan.clone(),
            is_hls: self.stream == StreamKind::Hls,
            ffmpeg_enabled: attempt.ffmpeg_enabled,
            force_ffmpeg: attempt.force_ffmpeg,
            sdr_output: !attempt.has_hdr_output,
            hls_through_ffmpeg: attempt.hls_through_ffmpeg,
            hardware_decode: attempt.hardware_decode.clone(),
            display_width: self.display.width,
            display_height: self.display.height,
            sdr_downscale: !attempt.sdr_downscale_declined
                && tone_map::sdr_downscale_wrapper_supported(&console.wrapper)
                && console.stage_sdr_downscale,
            software_decode: attempt.software_decode.clone(),
            software_stage: tone_map::software_stage_wrapper_supported(&console.wrapper)
                && console.stage,
            hardware_only_above_1080p: attempt.hardware_only_above_1080p,
        }
    }

    fn refusal(&self, route: &RouteDecision) -> Option<&'static str> {
        if route.console_tone_map && !route.use_ffmpeg {
            return Some("An HDR original on SDR requires the FFmpeg tone-map route.");
        }
        if route.dolby_vision7_base_layer {
            if !route.use_ffmpeg {
                return Some("DV7 requires FFmpeg base-layer decoding.");
            }
            if let Err(unproven) = dolby_vision7::validate_plan(&self.plan) {
                return Some(unproven);
            }
        }
        if route.use_ffmpeg {
            return None;
        }
        match self.stream {
            StreamKind::File => None,
            StreamKind::Hls => Some("HLS requires the FFmpeg route."),
            StreamKind::Progressive => Some("A progressive remux requires the FFmpeg route."),
        }
    }
}

/// Never an address.
fn route_words(route: &RouteDecision) -> &'static str {
    // rav1g has a display pass of its own, and its films keep the words of the console's stage.
    let software = route.software_video && route.video_codec.as_deref() != Some("av1");
    if !route.use_ffmpeg {
        "Windows reader (direct)"
    } else if route.console_tone_map {
        if software {
            "ffmpeg software + console tone map"
        } else {
            "ffmpeg d3d11va + console tone map"
        }
    } else if route.console_downscale {
        if software {
            "ffmpeg software + console downscale"
        } else {
            "ffmpeg d3d11va + console downscale"
        }
    } else if route.dolby_vision7_base_layer {
        "ffmpeg DV7 base layer"
    } else if route.software_video {
        "ffmpeg software decode"
    } else if route.dolby_vision_base_layer {
        "ffmpeg system decoder, DV8 base layer"
    } else {
        "ffmpeg system decoder passthrough"
    }
}

#[cfg(test)]
mod tests;
