//! The film's audio: who decodes Dolby, which track it opens with, and which of its codecs Bale's own decoders take.

use serde::{Deserialize, Serialize};

use super::{Overrides, Question, Settings};
use crate::audio_selection::is_aac;
use crate::dotnet::eq_ignore_case;
use crate::models::FileVersion;

/// The wrapper's `bale_system_decoder_dolby` values.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DolbyRoute {
    Ffmpeg = 0,
    System = 1,
    SystemForAtmos = 2,
}

impl DolbyRoute {
    /// FFmpeg decodes all Dolby on a plain output, where Atmos objects would only be mixed down. The system decoder keeps
    /// Atmos files on an output with a spatial format, and all Dolby when the output takes a bitstream or is unknown.
    pub fn choose(output: Option<i32>) -> Self {
        match output {
            Some(0) => Self::Ffmpeg,
            Some(2) => Self::SystemForAtmos,
            _ => Self::System,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Ffmpeg => "FFmpeg",
            Self::System => "System",
            Self::SystemForAtmos => "SystemForAtmos",
        }
    }
}

pub fn is_dolby(codec: Option<&str>) -> bool {
    eq_ignore_case(codec, "ac3") || eq_ignore_case(codec, "eac3")
}

/// A pick into Dolby on the system decoder that couldn't be fed opens the film again: the decoder's change of format makes
/// Media Foundation pause and restart the source at the same place forever.
pub fn reopens_for_dolby(codec: Option<&str>, system_decoder: bool) -> bool {
    system_decoder && is_dolby(codec)
}

/// The codecs that bale_gpu decodes on this mount instead of FFmpeg. The wrapper calls both FFmpeg software.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct OwnDecoders {
    pub truehd: bool,
    pub flac: bool,
    pub opus: bool,
    pub vorbis: bool,
    pub alac: bool,
    pub mp2: bool,
    pub pcm: bool,
}

/// Every Dolby track is declared with the file's most Dolby channels, as E-AC-3 if the file has any and as AC-3 otherwise,
/// so that Dolby picks can be fed. Media Foundation opens E-AC-3 about a second later than AC-3.
const DOLBY_UNIFORM_TYPE: i32 = 3;

/// More make Windows' AAC decoder refuse, and the film then doesn't open at all.
const MOST_AAC_CHANNELS: i64 = 6;

/// The wrapper has one switch for the AAC of all tracks. A number of channels that nobody knows counts as few enough.
pub(super) fn choose_aac_decoder(
    file: Option<&FileVersion>,
    settings: &mut Settings,
    lines: &mut Vec<String>,
) {
    let tracks = file.and_then(|file| file.audio_tracks.as_deref());
    let aac = tracks.unwrap_or_default().iter();
    let aac = aac.filter(|track| is_aac(track.codec.as_deref()));
    let most = aac.filter_map(|track| track.channels).max();
    if let Some(channels) = most.filter(|most| *most > MOST_AAC_CHANNELS) {
        settings.windows_decodes_aac = false;
        lines.push(format!(
            "player: FFmpeg decodes AAC (channels={channels}, Windows' decoder takes {MOST_AAC_CHANNELS})"
        ));
    }
}

impl Question {
    pub(super) fn dolby_route(&self) -> DolbyRoute {
        let debug = self.overrides.as_ref();
        let debug = debug.and_then(Overrides::dolby_route);
        debug.unwrap_or_else(|| DolbyRoute::choose(self.console.dolby_output))
    }

    /// The Dolby route is chosen once for the mount (docs/playback/audio-switch.md).
    pub(super) fn route_dolby(&self, settings: &mut Settings, lines: &mut Vec<String>) {
        let route = self.dolby_route();
        settings
            .options
            .set("bale_system_decoder_dolby", (route as i32).to_string());
        let debug = self.overrides.as_ref().and_then(Overrides::matches_level);
        // FFmpeg is as loud as Windows' decoder then.
        let match_level = debug.unwrap_or(route != DolbyRoute::System);
        if match_level {
            settings.options.set("bale_dolby_level_match", "1");
        }
        lines.push(format!(
            "player: Dolby route = {} (level match {})",
            route.name(),
            if match_level { "on" } else { "off" }
        ));
    }

    /// Opens an original with its planned audio: a switch right after opening makes the wrapper seek forever. Only an
    /// original has every track, and the catalog lists them in the container's order, as the wrapper counts.
    pub(super) fn open_with_audio(
        &self,
        catalog_count: Option<usize>,
        settings: &mut Settings,
        lines: &mut Vec<String>,
    ) {
        let planned = self.planned_audio();
        let in_catalog = |ordinal: &i64| {
            catalog_count
                .is_some_and(|count| usize::try_from(*ordinal).is_ok_and(|ordinal| ordinal < count))
                && *ordinal <= 65535
        };
        if !self.is_original() {
            return;
        }
        if let Some(ordinal) = planned.filter(in_catalog) {
            settings
                .options
                .set("bale_audio_ordinal", ordinal.to_string());
            lines.push(format!(
                "player: open with audio ordinal={ordinal} (catalog ordinal; the wrapper logs its stream)"
            ));
        }
    }

    /// On an original, a pick in the playing track's format is fed into the stream that Media Foundation already plays.
    /// Remuxes, HLS and transcodes carry one audio stream. Returns whether picks may be fed, and Bale's decoders.
    pub(super) fn choose_audio_decoders(
        &self,
        settings: &mut Settings,
        lines: &mut Vec<String>,
    ) -> (bool, OwnDecoders) {
        let mut in_place = self.is_original();
        let mut dolby_type = DOLBY_UNIFORM_TYPE;
        let mut one_pcm_type = true;
        // bale_gpu converts decoded sound to the output's format.
        let mut converts = true;
        let mut own = OwnDecoders {
            truehd: true,
            flac: true,
            ..OwnDecoders::default()
        };
        if let Some(debug) = &self.overrides {
            in_place = in_place && !debug.keeps_from_switching(lines);
            dolby_type = debug.dolby_type(lines).unwrap_or(dolby_type);
            one_pcm_type = !debug.has_many_pcm_types(lines);
            debug.choose_decoders(&mut own, lines);
            converts = !debug.keeps_swresample(lines);
        }
        let options = &mut settings.options;
        if in_place {
            options.set("bale_audio_switch_in_place", "1");
            if dolby_type > 0 {
                options.set("bale_dolby_uniform_type", dolby_type.to_string());
            }
            // Decoded audio is float, 48 kHz and 7.1 then, whatever its codec.
            if one_pcm_type {
                options.set("bale_pcm_uniform_type", "1");
            }
        }
        for (key, wanted) in [
            ("bale_truehd_decoder", own.truehd),
            ("bale_flac_decoder", own.flac),
            ("bale_swr", converts),
        ] {
            if wanted {
                options.set(key, "1");
            }
        }
        if let Some(debug) = &self.overrides {
            debug.turn_on_decoders(options);
        }
        (in_place, own)
    }

    /// The audio track the plan is for, by its place in the catalog.
    pub fn planned_audio(&self) -> Option<i64> {
        let tracks = self.plan.selected_tracks.as_ref()?;
        tracks.audio.as_ref()?.index
    }

    /// The film is the file itself, with every track of it.
    pub fn is_original(&self) -> bool {
        self.plan.delivery.as_deref() == Some("original_http")
    }
}
