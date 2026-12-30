//! FFmpegInteropX's settings for a film: who decodes its video, the console's stage and rav1g.

use serde::{Serialize, Serializer};

use super::{Overrides, Question};
use crate::av1_decoder;
use crate::route::RouteDecision;
use crate::software_decode::{SYSTEM_VIDEO_CODECS, VIDEO_CODECS, contains};
use crate::tone_map::{
    downscale_to_display, downscale_wrapper_supported, software_stage_wrapper_supported,
};

/// The options FFmpegInteropX hands to its fork's `bale_*` switches and to FFmpeg, in the order they were set.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MediaOptions(Vec<(String, String)>);

impl MediaOptions {
    pub fn set(&mut self, key: &str, value: impl Into<String>) {
        let value = value.into();
        match self.0.iter_mut().find(|(name, _)| name == key) {
            Some(option) => option.1 = value,
            None => self.0.push((key.to_owned(), value)),
        }
    }

    pub fn remove(&mut self, key: &str) {
        self.0.retain(|(name, _)| name != key);
    }

    pub fn has(&self, key: &str) -> bool {
        self.get(key).is_some()
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        let option = self.0.iter().find(|(name, _)| name == key);
        option.map(|(_, value)| value.as_str())
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.0
            .iter()
            .map(|(key, value)| (key.as_str(), value.as_str()))
    }

    /// The pictures of this one subtitle stream go to what draws subtitles, by its token. 0 is no token.
    pub fn draw_subtitles(&mut self, stream: Option<i32>, token: u64) {
        let Some(stream) = stream.filter(|_| token != 0) else {
            return;
        };
        self.set("bale_subtitle_stream", stream.to_string());
        self.set("bale_subtitle_sink", token.to_string());
    }

    /// Every packet of the playing H.264, HEVC or MPEG-2 video goes to the closed-caption decoder with this token.
    pub fn hand_captions(&mut self, token: u64) {
        const LAST_TOKEN: u64 = 999_999_999;
        if (1..=LAST_TOKEN).contains(&token) {
            self.set("bale_cc_sink", token.to_string());
        }
    }

    /// The packets come from a source of Bale's instead of a stream: the addresses of its functions and of itself. Never
    /// log them.
    pub fn read_packets(&mut self, functions: u64, source: u64) {
        self.set("bale_packet_source_api", functions.to_string());
        self.set("bale_packet_source", source.to_string());
    }
}

/// A list of pairs: a map wouldn't say in which order they were set.
impl Serialize for MediaOptions {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(serializer)
    }
}

/// FFmpegInteropX's `VideoDecoderMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DecoderMode {
    /// FFmpeg with the graphics processor, or in software where it can't.
    Automatic,
    /// Windows' decoder.
    System,
    Software,
}

/// FFmpegInteropX reads the file ahead itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct ReadAhead {
    pub enabled: bool,
    pub bytes: i64,
    pub seconds: i64,
}

/// What Bale changes of FFmpegInteropX's configuration. `None` leaves it as the wrapper has it. For every film, Windows
/// decodes MP3, and forced subtitles aren't chosen by the wrapper.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Settings {
    pub decoder: DecoderMode,
    /// HDR metadata is handed on or not. `None`: as the display takes it.
    pub hdr: Option<bool>,
    /// A seek lands on the nearest keyframe.
    pub fast_seek: bool,
    /// The wrapper may guess a forward-only film's length as it goes.
    pub auto_extend_duration: bool,
    pub read_ahead: Option<ReadAhead>,
    pub read_size: Option<u32>,
    pub decoder_threads: Option<u32>,
    /// Windows' AAC decoder takes no more than 5.1, so FFmpeg decodes all AAC of a film that has more.
    #[serde(skip_serializing_if = "is_true")]
    pub windows_decodes_aac: bool,
    pub options: MediaOptions,
}

/// The usual value is left out of the recorded answers.
fn is_true(value: &bool) -> bool {
    *value
}

/// Decoded frames kept, and how far behind dav1d may be, for software video. At 4K a frame has about 25 MB: fewer of both
/// hold some 650 MB less, with no late frames and seeks as fast.
pub(super) fn decode_tuning(software: bool, width: Option<i64>, height: Option<i64>) -> Tuning {
    match (software, above_1080p(width, height)) {
        (false, _) => Tuning::default(),
        (true, false) => Tuning {
            ahead_frames: Some(16),
            dav1d_delay: None,
        },
        (true, true) => Tuning {
            ahead_frames: Some(8),
            dav1d_delay: Some(6),
        },
    }
}

/// An unknown size counts as 1080p at most.
pub(super) fn above_1080p(width: Option<i64>, height: Option<i64>) -> bool {
    width.is_some_and(|width| width > 1920) || height.is_some_and(|height| height > 1080)
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Tuning {
    pub ahead_frames: Option<i32>,
    pub dav1d_delay: Option<i32>,
}

impl Tuning {
    pub fn apply(self, options: &mut MediaOptions) {
        if let Some(frames) = self.ahead_frames {
            options.set("bale_decode_ahead_frames", frames.to_string());
        }
        if let Some(delay) = self.dav1d_delay {
            options.set("bale_dav1d_max_frame_delay", delay.to_string());
        }
    }
}

/// The hardware codecs whose decoder pool the wrapper sizes from the stream instead of FFmpeg's 20 pictures.
pub(super) fn sizes_its_pool(codec: Option<&str>) -> bool {
    matches!(codec, Some("hevc" | "h264" | "vp9"))
}

impl Settings {
    /// A refused film's: nobody uses them.
    pub(super) fn untouched() -> Self {
        Self {
            decoder: DecoderMode::Automatic,
            hdr: None,
            fast_seek: false,
            auto_extend_duration: true,
            read_ahead: None,
            read_size: None,
            decoder_threads: None,
            windows_decodes_aac: true,
            options: MediaOptions::default(),
        }
    }
}

impl Question {
    /// The settings that follow from the film's video, and the log's lines for them.
    pub(super) fn video_settings(
        &self,
        route: &RouteDecision,
        av1: &av1_decoder::RouteDecision,
        lines: &mut Vec<String>,
    ) -> Result<Settings, &'static str> {
        self.log_software_video(route, lines)?;
        let codec = route.video_codec.as_deref();
        if route.dolby_vision7_base_layer && codec != Some("hevc") {
            return Err("DV7 base-layer playback requires HEVC.");
        }
        // rav1g owns AV1's tone map and downscale: an HDR original in AV1 plays only there.
        let rav1g_stage = av1.rav1g && route.software_video && codec == Some("av1");
        if route.console_stage() && !self.has_stage_for(route, rav1g_stage) {
            return Err("Console tone mapping is unavailable for this source.");
        }
        let mut settings = Settings {
            decoder: decoder_mode(route),
            hdr: (route.dolby_vision7_base_layer && !route.console_tone_map).then_some(true),
            // The normal seek lands on the target. The fast one jumps to the nearest keyframe, 4.5 to 10 s off. Software
            // video keeps it: decoding from the keyframe on fills the graphics memory at 4K.
            fast_seek: route.software_video,
            // The engine ends at the length it read when it loaded, so a forward-only film gets its real one.
            auto_extend_duration: !self.stream.is_forward_only(),
            read_ahead: None,
            read_size: None,
            decoder_threads: None,
            windows_decodes_aac: true,
            options: MediaOptions::default(),
        };
        if route.console_stage() {
            settings.options.set("bale_tonemap", "1");
        }
        if !route.software_video && sizes_its_pool(codec) {
            settings.options.set("bale_d3d11va_pool_from_stream", "1");
        }
        let debug = self.overrides.as_ref();
        if let Some(debug) = debug {
            settings.decoder = debug.decoder_mode(settings.decoder);
        }
        let software = self.is_software_video(route);
        self.route_dolby(&mut settings, lines);
        // FFmpeg gives up a read after 10 s.
        settings.options.set("rw_timeout", "10000000");
        decode_tuning(software, route.video_width, route.video_height).apply(&mut settings.options);
        if software && codec == Some("av1") {
            grain_on_gpu(&mut settings.options);
            if av1.rav1g {
                use_rav1g(&mut settings.options, av1);
            }
        }
        if let Some(debug) = debug {
            debug.settle(&mut settings, self, software && av1.rav1g, software, codec);
        }
        self.set_sdr_white(&mut settings.options, lines);
        if software && codec == Some("av1") {
            lines.push(grain_line(&settings.options).into());
        }
        Ok(settings)
    }

    /// A debug choice of decoder takes the film off software video or puts it there.
    pub(super) fn is_software_video(&self, route: &RouteDecision) -> bool {
        let of_route = route.software_video;
        let debug = self.overrides.as_ref();
        debug.map_or(of_route, |debug| debug.software_video(of_route))
    }

    /// A hardware codec's software route plays only as the bounded fallback that the attempt claims; otherwise the open
    /// fails and the new plan withdraws the codec.
    fn log_software_video(
        &self,
        route: &RouteDecision,
        lines: &mut Vec<String>,
    ) -> Result<(), &'static str> {
        let codec = route.video_codec.as_deref();
        let stage = if route.console_tone_map {
            "; console tone map"
        } else if route.console_downscale {
            "; console downscale"
        } else {
            ""
        };
        let film = || {
            let number = |size: Option<i64>| size.map_or_else(String::new, |size| size.to_string());
            let (width, height) = (number(route.video_width), number(route.video_height));
            format!("codec={} {width}x{height}", codec.unwrap_or_default())
        };
        let admitted = |debug: &Overrides| debug.admits_software_fallback(route);
        if !route.software_fallback && self.overrides.as_ref().is_some_and(admitted) {
            lines.push(format!(
                "player: debug software fallback {} (past the release bounds{stage})",
                film()
            ));
        } else if !can_decode(route) {
            return Err("The video codec cannot use the local fallback.");
        }
        if route.software_preferred {
            lines.push(format!(
                "player: software decode {} (Hardware Decoding 4K Only{stage})",
                film()
            ));
        } else if route.software_fallback {
            lines.push(format!(
                "player: software fallback {} (past the hardware decoder{stage})",
                film()
            ));
        }
        Ok(())
    }

    fn has_stage_for(&self, route: &RouteDecision, rav1g_stage: bool) -> bool {
        self.console.stage
            && (rav1g_stage
                || sizes_its_pool(route.video_codec.as_deref())
                    && (!route.software_video
                        || software_stage_wrapper_supported(&self.console.wrapper)))
    }

    /// Settings › Playback › SDR Brightness: the white that the tone map maps HDR to, for Bale's stage and rav1g's. The
    /// default and what the fork wouldn't take leave its 100 nits, so that it can never fail an open.
    fn set_sdr_white(&self, options: &mut MediaOptions, lines: &mut Vec<String>) {
        let debug = self.overrides.as_ref().and_then(Overrides::sdr_white);
        let nits = debug.unwrap_or(self.attempt.sdr_white_nits);
        if nits != 100 && (80..=400).contains(&nits) && options.has("bale_tonemap") {
            options.set("bale_tonemap_white_nits", nits.to_string());
            lines.push(format!("player: tone map SDR white={nits} nits"));
        }
    }

    /// Hands Media Foundation a picture of the display's size: its own scaler loses driver memory with every 4K film in
    /// SDR and ends the app after some 23 of them.
    pub(super) fn fit_display(
        &self,
        route: &RouteDecision,
        options: &mut MediaOptions,
        lines: &mut Vec<String>,
    ) {
        let (width, height) = (self.display.width, self.display.height);
        let (film_width, film_height) = (
            route.video_width.unwrap_or(0),
            route.video_height.unwrap_or(0),
        );
        if !route.console_stage()
            || options.has("bale_tonemap_output_width")
            || !options.has("bale_tonemap")
            || !downscale_to_display(film_width, film_height, width, height)
            || !downscale_wrapper_supported(&self.console.wrapper)
            || !self.console.stage_downscale
        {
            return;
        }
        options.set("bale_tonemap_output_width", width.to_string());
        options.set("bale_tonemap_output_height", height.to_string());
        lines.push(format!(
            "player: tone map output fits {width}x{height} (video {film_width}x{film_height})"
        ));
    }
}

fn can_decode(route: &RouteDecision) -> bool {
    let codec = route.video_codec.as_deref();
    if route.software_video {
        contains(VIDEO_CODECS, codec) || route.software_fallback
    } else {
        codec.is_none() || contains(SYSTEM_VIDEO_CODECS, codec)
    }
}

/// d3d11va decodes the base layer of a DV7 film and what the stage maps; Windows' decoder takes everything else. The stage
/// of a software route runs on FFmpeg's own pictures, so software stays forced there.
fn decoder_mode(route: &RouteDecision) -> DecoderMode {
    if route.software_video {
        DecoderMode::Software
    } else if route.console_stage() || route.dolby_vision7_base_layer {
        DecoderMode::Automatic
    } else {
        DecoderMode::System
    }
}

/// bale_gpu puts the film grain on dav1d's pictures (the fork's mode 3).
fn grain_on_gpu(options: &mut MediaOptions) {
    options.set("bale_film_grain_mode", "3");
}

/// The fork opens dav1d when rav1g can't, up to 1080 lines: a taller film fails then and gets a new plan, because dav1d
/// doesn't play 4K smoothly.
fn use_rav1g(options: &mut MediaOptions, rav1g: &av1_decoder::RouteDecision) {
    options.set("bale_av1_fallback_max_height", "1080");
    options.set("bale_av1_decoder", "1");
    if let Some(frames) = rav1g.decode_ahead_frames {
        options.set("bale_decode_ahead_frames", frames.to_string());
    }
    if let Some(textures) = rav1g.output_textures {
        options.set("bale_gpu_output_textures", textures.to_string());
    }
    if rav1g.tone_map {
        options.set("bale_tonemap", "1");
    }
    if let (Some(width), Some(height)) = (rav1g.output_width, rav1g.output_height) {
        options.set("bale_tonemap_output_width", width.to_string());
        options.set("bale_tonemap_output_height", height.to_string());
    }
    // rav1g writes the picture as the display shows it. The fork's stage would drop 3 to 13 % of a film at 4K60.
    options.set("bale_rav1g_display", "1");
}

/// What was asked for in the end; the fork reports what it then does.
fn grain_line(options: &MediaOptions) -> &'static str {
    if options.has("bale_dav1d_export_film_grain") {
        "player: dav1d grain request=off"
    } else if options.get("bale_film_grain_mode") == Some("3") {
        "player: dav1d grain request=gpu-d3d11"
    } else {
        "player: dav1d grain request=cpu"
    }
}
