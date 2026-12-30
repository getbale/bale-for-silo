//! What the debug server's switches change of an opening (`ffmpeg-tune`, `rav1g-tune`, `tonemap-debug`, `output-depth`
//! and `engine-target`), each captured with its attempt. Without any of them a debug build still differs from a release
//! in what [`Overrides::settle`] says.

use serde::Deserialize;

use super::settings::{DecoderMode, MediaOptions, ReadAhead, Tuning, sizes_its_pool};
use super::{DolbyRoute, OwnDecoders, Question, Settings};
use crate::engine_output::Ceiling;
use crate::film_streams::DecodedBy;
use crate::route::RouteDecision;
use crate::software_decode::{SOFTWARE_FALLBACK_VIDEO_CODECS, contains};

/// `decoder=`
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Decoder {
    Auto,
    System,
    Software,
}

/// `tonemap=`; the numbers are the wrapper's.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ToneMap {
    Off = 0,
    Bt2390 = 1,
    Hable = 2,
}

/// `grain=`
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum FilmGrain {
    Dav1d,
    Off,
    GpuD3d11,
}

/// `demux=`
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Demux {
    /// Bale's own demuxer reads Matroska; debug builds have it without being asked.
    #[default]
    Play,
    /// FFmpeg reads the file, and Bale's demuxer is compared with it at the open.
    Shadow,
    /// Its packets as well.
    Packets,
    Off,
}

/// `openat=`: where a direct play opens, against the release's rule.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum OpenAt {
    /// In a resume's window, whatever the start.
    Window,
    Exact,
    /// Like the release, but only once the engine seeks there: the source first opens at 0.
    Seek,
    /// At 0, and the engine seeks exactly.
    Off,
}

/// `engine-target=`
#[derive(Clone, Debug, Deserialize)]
pub struct ForcedTarget {
    pub code: u32,
    pub name: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Overrides {
    pub decoder: Option<Decoder>,
    pub tone_map: Option<ToneMap>,
    pub color_info: Option<bool>,
    pub fast_seek: Option<bool>,
    pub open_at: Option<OpenAt>,
    pub pool_from_stream: Option<bool>,
    pub sdr_white_nits: Option<i32>,
    pub read_ahead: Option<bool>,
    pub read_size: Option<u32>,
    pub buffer_ms: Option<i32>,
    pub decode_ahead_frames: Option<i32>,
    pub dav1d_max_frame_delay: Option<i32>,
    pub decode_thread_priority: Option<i32>,
    pub decoder_threads: Option<u32>,
    pub decoder_max_resolution: Option<i32>,
    pub decoder_max_dpb: Option<i32>,
    pub film_grain: Option<FilmGrain>,
    pub hdr: Option<bool>,
    pub software_fallback: bool,
    pub d3d12_probe: bool,
    pub start_stack: Option<i32>,
    pub codec_par: bool,
    pub demux: Demux,
    /// The wrapper's number.
    pub dolby_route: Option<i32>,
    pub dolby_level_match: Option<bool>,
    pub audio_switch_in_place_off: bool,
    /// 0 is off.
    pub dolby_uniform_type: Option<i32>,
    pub pcm_uniform_type_off: bool,
    pub truehd_off: bool,
    pub flac_off: bool,
    pub swr_off: bool,
    pub sub_packets_off: bool,
    /// The words that turn on one of bale_gpu's other decoders: opus, vorbis, alac, mp2 and pcm.
    pub decoders_on: Vec<String>,
    /// `rav1g-tune`, as the fork's options.
    pub rav1g: Vec<(String, String)>,
    /// `tonemap-debug`'s words.
    pub tone_map_words: Vec<String>,
    /// The stage's size instead of the display's; 0 by 0 is none.
    pub stage_output: (u32, u32),
    pub output_depth: Ceiling,
    pub engine_target: Option<ForcedTarget>,
}

/// The words of `decoders_on` with their options, in the order the log has them.
const EXTRA_DECODERS: [(&str, &str); 5] = [
    ("opus", "bale_opus_decoder"),
    ("vorbis", "bale_vorbis_decoder"),
    ("alac", "bale_alac_decoder"),
    ("mp2", "bale_mp2_decoder"),
    ("pcm", "bale_pcm_decoder"),
];

impl Overrides {
    /// Whether a film may open beside its place. None: as in a viewer's build.
    pub fn opens_near(&self) -> Option<bool> {
        match self.open_at {
            Some(OpenAt::Window) => Some(true),
            Some(OpenAt::Exact) => Some(false),
            _ => None,
        }
    }

    /// `openat=seek` and `openat=off`: the engine seeks to the film's place. False: the source opens there.
    pub(super) fn starts_by_seeking(&self, options: &mut MediaOptions) -> bool {
        match self.open_at {
            Some(OpenAt::Seek) => options.set("bale_start_mode", "1"),
            Some(OpenAt::Off) => {
                for key in ["bale_start_ms", "bale_start_from_ms", "bale_start_to_ms"] {
                    options.remove(key);
                }
            }
            _ => return false,
        }
        true
    }

    pub(super) fn matches_level(&self) -> Option<bool> {
        self.dolby_level_match
    }

    pub(super) fn sdr_white(&self) -> Option<i32> {
        self.sdr_white_nits
    }

    pub(super) fn buffer_ms(&self) -> Option<i32> {
        self.buffer_ms
    }

    pub(super) fn output_depth(&self) -> Ceiling {
        self.output_depth
    }

    /// The engine's format and its name for the log.
    pub(super) fn engine_target(&self) -> Option<(u32, String)> {
        let forced = self.engine_target.as_ref()?;
        let name = format!("{} (debug engine-target)", forced.name);
        Some((forced.code, name))
    }

    /// Picks of audio tracks aren't fed into the stream that plays.
    pub(super) fn keeps_from_switching(&self, lines: &mut Vec<String>) -> bool {
        if self.audio_switch_in_place_off {
            lines.push("player: ffmpeg-tune switchinplace=off leaves bale_audio_switch_in_place unset (no feed switch)".into());
        }
        self.audio_switch_in_place_off
    }

    pub(super) fn dolby_type(&self, lines: &mut Vec<String>) -> Option<i32> {
        let kind = self.dolby_uniform_type?;
        let word = if kind > 0 {
            kind.to_string()
        } else {
            "off".into()
        };
        lines.push(format!("player: ffmpeg-tune dolbytype={word}"));
        Some(kind)
    }

    pub(super) fn has_many_pcm_types(&self, lines: &mut Vec<String>) -> bool {
        if self.pcm_uniform_type_off {
            lines.push("player: ffmpeg-tune pcmtype=off leaves bale_pcm_uniform_type unset".into());
        }
        self.pcm_uniform_type_off
    }

    /// Decoded sound is converted by FFmpeg's swresample.
    pub(super) fn keeps_swresample(&self, lines: &mut Vec<String>) -> bool {
        if self.swr_off {
            lines.push(
                "player: ffmpeg-tune swr=off leaves bale_swr unset (FFmpeg's swresample)".into(),
            );
        }
        self.swr_off
    }

    pub(super) fn keeps_ffmpegs_subtitles(&self) -> bool {
        self.sub_packets_off
    }

    pub(super) fn dolby_route(&self) -> Option<DolbyRoute> {
        self.dolby_route.map(|route| match route {
            0 => DolbyRoute::Ffmpeg,
            2 => DolbyRoute::SystemForAtmos,
            _ => DolbyRoute::System,
        })
    }

    pub(super) fn decoder_mode(&self, release: DecoderMode) -> DecoderMode {
        match self.decoder {
            Some(Decoder::Auto) => DecoderMode::Automatic,
            Some(Decoder::System) => DecoderMode::System,
            Some(Decoder::Software) => DecoderMode::Software,
            None => release,
        }
    }

    /// A forced decoder has no stage, and `tonemap=off` takes it away.
    pub fn removes_stage(&self) -> bool {
        self.tone_map == Some(ToneMap::Off) || self.forces_a_decoder()
    }

    /// The console maps HDR as the server is promised.
    pub fn maps_range(&self) -> bool {
        !self.removes_stage()
    }

    /// The same for a Dolby Vision 7 film's base layer, which the comparison curves don't take.
    pub fn maps_base_layer(&self) -> bool {
        let compares = matches!(self.tone_map, Some(ToneMap::Bt2390 | ToneMap::Hable));
        !self.forces_a_decoder() && self.hdr != Some(false) && !compares
    }

    fn forces_a_decoder(&self) -> bool {
        matches!(self.decoder, Some(Decoder::System | Decoder::Software))
    }

    /// The decoders that `decoder=` allows this film, if that has the last word. `auto` may start with either of FFmpeg's.
    pub fn takes(&self, route: &RouteDecision) -> Option<&'static [DecodedBy]> {
        let decoder = self.decoder?;
        if route.console_stage() && !self.removes_stage() {
            return None;
        }
        Some(match decoder {
            Decoder::Auto => &[DecodedBy::D3d11, DecodedBy::Software],
            Decoder::System => &[DecodedBy::System],
            Decoder::Software => &[DecodedBy::Software],
        })
    }

    /// Whether FFmpeg's software decoder is sure to have the film. `auto` may still end with it.
    pub fn software_video(&self, of_route: bool) -> bool {
        self.decoder
            .map_or(of_route, |decoder| decoder == Decoder::Software)
    }

    /// H.264, HEVC and VP9 past the console's decoder play in software here even beyond what a release takes, to measure it
    /// (docs/software-decode.md).
    pub fn admits_software_fallback(&self, route: &RouteDecision) -> bool {
        (self.software_fallback || self.decoder == Some(Decoder::Software))
            && route.use_ffmpeg
            && route.software_video
            && contains(SOFTWARE_FALLBACK_VIDEO_CODECS, route.video_codec.as_deref())
    }

    /// Bale's other decoders that were asked for.
    pub(super) fn turn_on_decoders(&self, options: &mut MediaOptions) {
        for (word, option) in EXTRA_DECODERS {
            if self.has_decoder(word) {
                options.set(option, "1");
            }
        }
    }

    fn has_decoder(&self, word: &str) -> bool {
        self.decoders_on.iter().any(|on| on == word)
    }

    pub(super) fn choose_decoders(&self, own: &mut OwnDecoders, lines: &mut Vec<String>) {
        for (word, option) in EXTRA_DECODERS {
            if self.has_decoder(word) {
                lines.push(format!("player: ffmpeg-tune {word}=on sets {option}=1"));
            }
        }
        own.opus = self.has_decoder("opus");
        own.vorbis = self.has_decoder("vorbis");
        own.alac = self.has_decoder("alac");
        own.mp2 = self.has_decoder("mp2");
        own.pcm = self.has_decoder("pcm");
        if self.flac_off {
            own.flac = false;
            lines.push("player: ffmpeg-tune flac=off leaves bale_flac_decoder unset (FFmpeg's FLAC decoder)".into());
        }
        if self.truehd_off {
            own.truehd = false;
            lines.push("player: ffmpeg-tune truehd=off leaves bale_truehd_decoder unset (FFmpeg's TrueHD decoder)".into());
        }
    }

    /// The last word on the video's settings, once the release's are made.
    pub(super) fn settle(
        &self,
        settings: &mut Settings,
        question: &Question,
        rav1g: bool,
        software: bool,
        codec: Option<&str>,
    ) {
        let options = &mut settings.options;
        if rav1g && codec == Some("av1") {
            for (key, value) in &self.rav1g {
                options.set(key, value.as_str());
            }
        }
        self.settle_stage(options, question);
        match self.color_info {
            Some(on) => options.set("bale_compressed_color_info", flag(on)),
            None => options.remove("bale_compressed_color_info"),
        }
        self.settle_reading(settings);
        self.settle_probes(&mut settings.options, codec);
        if software {
            self.settle_software(settings, codec);
        } else if settings.decoder == DecoderMode::System {
            let options = &mut settings.options;
            if let Some(largest) = self.decoder_max_resolution {
                options.set("bale_decoder_use_max_resolution", largest.to_string());
            }
            if let Some(pictures) = self.decoder_max_dpb {
                options.set("bale_decoder_max_dpb_count", pictures.to_string());
            }
        }
    }

    fn settle_stage(&self, options: &mut MediaOptions, question: &Question) {
        if self.forces_a_decoder() {
            options.remove("bale_tonemap");
        }
        if let Some(curve) = self.tone_map {
            options.set("bale_tonemap", (curve as i32).to_string());
        }
        let (width, height) = self.stage_output;
        if options.has("bale_tonemap")
            && width != 0
            && crate::tone_map::downscale_wrapper_supported(&question.console.wrapper)
        {
            options.set("bale_tonemap_output_width", width.to_string());
            options.set("bale_tonemap_output_height", height.to_string());
        }
        // rav1g keeps these two for the whole process, so both are always sent.
        if options.has("bale_rav1g_display") {
            let has = |word: &str| flag(self.tone_map_words.iter().any(|given| given == word));
            options.set("bale_rav1g_display_fixed_peak", has("fixedpeak"));
            options.set("bale_rav1g_display_bilinear_chroma", has("bilinearchroma"));
        }
    }

    fn settle_reading(&self, settings: &mut Settings) {
        // Below FFmpegInteropX's own 100 MB and 60 s, for the console's memory.
        settings.read_ahead = self.read_ahead.map(|enabled| ReadAhead {
            enabled,
            bytes: 64 * 1024 * 1024,
            seconds: 30,
        });
        settings.read_size = self.read_size;
        settings.hdr = self.hdr.or(settings.hdr);
        settings.fast_seek = self.fast_seek.unwrap_or(settings.fast_seek);
    }

    fn settle_probes(&self, options: &mut MediaOptions, codec: Option<&str>) {
        let pool = self.pool_from_stream.unwrap_or(sizes_its_pool(codec));
        options.set("bale_d3d11va_pool_from_stream", flag(pool));
        if self.d3d12_probe {
            options.set("bale_d3d12va_probe", "1");
        }
        if let Some(starts) = self.start_stack {
            options.set("bale_debug_start_stack", starts.to_string());
        }
        if self.codec_par {
            options.set("bale_codecpar", "1");
        }
        match self.demux {
            Demux::Off => {}
            Demux::Play => {
                options.set("bale_demux", "2");
                options.set("bale_demux_formats", "1");
            }
            Demux::Shadow | Demux::Packets => {
                options.set("bale_demux", "1");
                // Matroska and MPEG-TS.
                options.set("bale_demux_formats", "9");
                if self.demux == Demux::Packets {
                    options.set("bale_demux_packets", "2000");
                }
            }
        }
    }

    fn settle_software(&self, settings: &mut Settings, codec: Option<&str>) {
        let options = &mut settings.options;
        let tuning = Tuning {
            ahead_frames: self.decode_ahead_frames,
            dav1d_delay: self.dav1d_max_frame_delay,
        };
        tuning.apply(options);
        if let Some(priority) = self.decode_thread_priority {
            options.set("bale_decode_thread_priority", priority.to_string());
        }
        settings.decoder_threads = self.decoder_threads;
        if codec != Some("av1") {
            return;
        }
        match self.film_grain {
            Some(FilmGrain::Dav1d) => options.set("bale_film_grain_mode", "0"),
            Some(FilmGrain::GpuD3d11) => options.set("bale_film_grain_mode", "3"),
            Some(FilmGrain::Off) => options.set("bale_dav1d_export_film_grain", "1"),
            None => {}
        }
    }
}

fn flag(on: bool) -> &'static str {
    if on { "1" } else { "0" }
}
