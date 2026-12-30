//! `ffmpeg-tune`: what the next films' FFmpeg is set to against a release's settings (bale-core's [`Overrides`] says what each
//! word does). The FFmpegInteropX fork's scripts send these words and read the answers, so both are fixed.

use std::fmt::{Display, Write};
use std::ops::RangeInclusive;
use std::str::FromStr;

use bale_core::av1_decoder::wrapper_revision;
use bale_core::film_opening::Overrides;
use bale_core::film_opening::overrides::{Decoder, Demux, FilmGrain, OpenAt, ToneMap};
use bale_core::range_stream::{DEFAULT_PREFETCH_BLOCKS, MAXIMUM_PREFETCH_BLOCKS};

use super::Around;
use super::answer::Answer;
use super::request::{Query, Request, whole};
use crate::player_host::debug::{Settings, Tuning};

const USAGE: &str = include_str!("ffmpeg_tune_usage.txt");
const NEEDS_AUTO: &str = "tonemap requires decoder=auto in the same tuning; clear it with tonemap=default before changing decoder.\n";
const TONE_MAP_NEEDS: &str = "tonemap requires FFmpegInteropX wrapper 2.1.0-bale.25 or later; this package rejects unknown bale_* keys. No tuning changed.\n";
const COLOR_INFO_NEEDS: &str = "colorinfo requires FFmpegInteropX wrapper 2.1.0-bale.26 or later; this package rejects unknown bale_* keys. No tuning changed.\n";

/// The bytes of one read. What is less than 16 KiB makes a film of many bits stall on its own.
const READ_SIZE: RangeInclusive<u32> = 16 * 1024..=1024 * 1024;
/// A decoded 1080p picture of 10 bits is about 6 MB: 5 s of them at 24 a second are the most worth trying on an Xbox.
const BUFFER_MS: RangeInclusive<i32> = 0..=5000;
/// FFmpegInteropX refuses more nits, and takes fewer for 80.
const WHITE_NITS: RangeInclusive<i32> = 80..=400;
/// 0: one thread for each of the processor's.
const THREADS: RangeInclusive<u32> = 0..=16;

/// The decoders of bale_gpu that a film gets only when it is asked to, by their keys.
const EXTRA_DECODERS: [&str; 5] = ["opus", "vorbis", "alac", "mp2", "pcm"];

#[derive(Clone, Debug, Default)]
pub struct FfmpegTune {
    /// But for the demuxer, which has a word of its own even when that is what a debug build does anyway.
    overrides: Overrides,
    demux: Option<Demux>,
    /// How many blocks Bale's older reader fetches ahead. None: the one that ships reads.
    older_reader: Option<u32>,
    keeps_dolby_open: bool,
}

impl FfmpegTune {
    /// With these keys changed. Err: nothing is, and this is why.
    fn with(&self, query: &Query, wrapper: &str) -> Result<Self, &'static str> {
        let mut next = self.clone();
        for (key, value) in query.pairs() {
            next.set(key, value).ok_or(USAGE)?;
        }
        let is_since = |first| wrapper_revision(wrapper).is_some_and(|revision| revision >= first);
        let of_film = &next.overrides;
        if of_film.tone_map.is_some() {
            if of_film.decoder != Some(Decoder::Auto) {
                return Err(NEEDS_AUTO);
            }
            if !is_since(25) {
                return Err(TONE_MAP_NEEDS);
            }
        }
        if of_film.color_info.is_some() && !is_since(26) {
            return Err(COLOR_INFO_NEEDS);
        }
        Ok(next)
    }

    /// None: there is no such key, or it doesn't take this.
    fn set(&mut self, key: &str, value: &str) -> Option<()> {
        self.set_video(key, value)
            .or_else(|| self.set_reading(key, value))
            .or_else(|| self.set_sound(key, value))
    }

    fn set_video(&mut self, key: &str, value: &str) -> Option<()> {
        let film = &mut self.overrides;
        match key {
            "decoder" => {
                film.decoder = word(value, |word| match word {
                    "auto" => Some(Decoder::Auto),
                    "system" => Some(Decoder::System),
                    "software" => Some(Decoder::Software),
                    _ => None,
                })?;
            }
            "tonemap" => {
                film.tone_map = word(value, |word| match word {
                    "off" => Some(ToneMap::Off),
                    "bt2390" => Some(ToneMap::Bt2390),
                    "hable" => Some(ToneMap::Hable),
                    _ => None,
                })?;
            }
            "grain" => {
                film.film_grain = word(value, |word| match word {
                    "on" | "dav1d" => Some(FilmGrain::Dav1d),
                    "d3d11" => Some(FilmGrain::GpuD3d11),
                    "off" => Some(FilmGrain::Off),
                    _ => None,
                })?;
            }
            "pool" => {
                film.pool_from_stream = word(value, |word| match word {
                    "stream" => Some(true),
                    "ffmpeg" => Some(false),
                    _ => None,
                })?;
            }
            "colorinfo" => film.color_info = switch(value)?,
            "hdr" => film.hdr = switch(value)?,
            "white" => film.sdr_white_nits = number(value, WHITE_NITS)?,
            "ahead" => film.decode_ahead_frames = number(value, 0..=64)?,
            "delay" => film.dav1d_max_frame_delay = number(value, 0..=64)?,
            "prio" => film.decode_thread_priority = number(value, 0..=2)?,
            "threads" => film.decoder_threads = number(value, THREADS)?,
            "maxres" => film.decoder_max_resolution = number(value, 0..=1)?,
            "dpb" => film.decoder_max_dpb = number(value, 0..=16)?,
            "swfallback" => film.software_fallback = switch(value)? == Some(true),
            "d3d12probe" => film.d3d12_probe = switch(value)? == Some(true),
            "codecpar" => film.codec_par = switch(value)? == Some(true),
            _ => return None,
        }
        Some(())
    }

    fn set_reading(&mut self, key: &str, value: &str) -> Option<()> {
        let film = &mut self.overrides;
        match key {
            "readahead" => film.read_ahead = switch(value)?,
            "readsize" => film.read_size = number(value, READ_SIZE)?,
            "prefetch" => {
                let blocks = DEFAULT_PREFETCH_BLOCKS..=MAXIMUM_PREFETCH_BLOCKS;
                self.older_reader = number(value, blocks)?;
            }
            "buffer" => film.buffer_ms = number(value, BUFFER_MS)?,
            "fastseek" => film.fast_seek = switch(value)?,
            "openat" => {
                film.open_at = word(value, |word| match word {
                    "window" => Some(OpenAt::Window),
                    "exact" => Some(OpenAt::Exact),
                    "seek" => Some(OpenAt::Seek),
                    "off" => Some(OpenAt::Off),
                    _ => None,
                })?;
            }
            // 0 is none.
            "startstack" => film.start_stack = number(value, 0..=64)?.filter(|starts| *starts > 0),
            "demux" => {
                self.demux = word(value, |word| match word {
                    "play" => Some(Demux::Play),
                    "shadow" => Some(Demux::Shadow),
                    "packets" => Some(Demux::Packets),
                    "off" => Some(Demux::Off),
                    _ => None,
                })?;
            }
            _ => return None,
        }
        Some(())
    }

    fn set_sound(&mut self, key: &str, value: &str) -> Option<()> {
        let film = &mut self.overrides;
        match key {
            "dolbysys" => {
                film.dolby_route = word(value, |word| match word {
                    "off" => Some(0),
                    "on" => Some(1),
                    "auto" => Some(2),
                    _ => None,
                })?;
            }
            "dolbytype" => {
                film.dolby_uniform_type = word(value, |word| match word {
                    "off" => Some(0),
                    "1" => Some(1),
                    "2" => Some(2),
                    "3" => Some(3),
                    _ => None,
                })?;
            }
            "dolbylevel" => film.dolby_level_match = switch(value)?,
            // A release has these on.
            "dolbyreopen" => self.keeps_dolby_open = switch(value)? == Some(false),
            "switchinplace" => film.audio_switch_in_place_off = switch(value)? == Some(false),
            "pcmtype" => film.pcm_uniform_type_off = switch(value)? == Some(false),
            "truehd" => film.truehd_off = switch(value)? == Some(false),
            "flac" => film.flac_off = switch(value)? == Some(false),
            "swr" => film.swr_off = switch(value)? == Some(false),
            "subpackets" => film.sub_packets_off = switch(value)? == Some(false),
            key if EXTRA_DECODERS.contains(&key) => {
                let is_on = switch(value)? == Some(true);
                film.decoders_on.retain(|on| on != key);
                if is_on {
                    film.decoders_on.push(key.to_owned());
                }
            }
            _ => return None,
        }
        Some(())
    }

    /// Three keys always, and of the others those that are set.
    fn describe(&self) -> String {
        let film = &self.overrides;
        let mut words = Words::default();
        words.always("readahead", film.read_ahead.map(on_off));
        words.always("readsize", film.read_size);
        words.always("prefetch", self.older_reader);
        words.set("buffer", film.buffer_ms);
        words.set("ahead", film.decode_ahead_frames);
        words.set("delay", film.dav1d_max_frame_delay);
        words.set("prio", film.decode_thread_priority);
        words.set("maxres", film.decoder_max_resolution);
        words.set("dpb", film.decoder_max_dpb);
        words.set("hdr", film.hdr.map(on_off));
        words.set("grain", film.film_grain.map(grain_word));
        words.set("decoder", film.decoder.map(decoder_word));
        words.set("tonemap", film.tone_map.map(tone_map_word));
        words.set("colorinfo", film.color_info.map(on_off));
        words.set("fastseek", film.fast_seek.map(on_off));
        words.set("openat", film.open_at.map(open_at_word));
        let pool = |is_streams| if is_streams { "stream" } else { "ffmpeg" };
        words.set("pool", film.pool_from_stream.map(pool));
        words.set("white", film.sdr_white_nits);
        words.set("threads", film.decoder_threads);
        words.on("swfallback", film.software_fallback);
        words.on("d3d12probe", film.d3d12_probe);
        words.off("switchinplace", film.audio_switch_in_place_off);
        let dolby = film.dolby_uniform_type.map(|kind| match kind {
            0 => "off".to_owned(),
            kind => kind.to_string(),
        });
        words.set("dolbytype", dolby);
        words.off("pcmtype", film.pcm_uniform_type_off);
        words.off("truehd", film.truehd_off);
        words.off("flac", film.flac_off);
        words.off("swr", film.swr_off);
        words.off("subpackets", film.sub_packets_off);
        let has = |decoder: &str| film.decoders_on.iter().any(|on| on == decoder);
        for decoder in ["opus", "vorbis"] {
            words.on(decoder, has(decoder));
        }
        words.set("startstack", film.start_stack);
        words.on("codecpar", film.codec_par);
        words.set("dolbysys", film.dolby_route.map(dolby_route_word));
        words.set("dolbylevel", film.dolby_level_match.map(on_off));
        words.set("demux", self.demux.map(demux_word));
        words.off("dolbyreopen", self.keeps_dolby_open);
        for decoder in ["alac", "mp2", "pcm"] {
            words.on(decoder, has(decoder));
        }
        words.0
    }

    pub fn put_into(&self, settings: &mut Settings) {
        let film = &self.overrides;
        settings.overrides = Overrides {
            demux: self.demux.unwrap_or_default(),
            ..film.clone()
        };
        let named = |word: Option<&'static str>| word.unwrap_or("default").to_owned();
        settings.tuning = Tuning {
            keeps_dolby_open: self.keeps_dolby_open,
            decoder: named(film.decoder.map(decoder_word)),
            tone_map: named(film.tone_map.map(tone_map_word)),
            color_info: named(film.color_info.map(on_off)),
            older_reader: self.older_reader,
            frame_log: settings.tuning.frame_log,
        };
    }
}

#[derive(Default)]
struct Words(String);

impl Words {
    fn set(&mut self, key: &str, value: Option<impl Display>) {
        if let Some(value) = value {
            let space = if self.0.is_empty() { "" } else { " " };
            _ = write!(self.0, "{space}{key}={value}");
        }
    }

    fn always(&mut self, key: &str, value: Option<impl Display>) {
        let value = value.map_or_else(|| "default".to_owned(), |value| value.to_string());
        self.set(key, Some(value));
    }

    fn on(&mut self, key: &str, is_on: bool) {
        self.set(key, is_on.then_some("on"));
    }

    fn off(&mut self, key: &str, is_off: bool) {
        self.set(key, is_off.then_some("off"));
    }
}

// ---- The words. The outer None: that is none of them. The inner one: `default`.

fn word<T>(value: &str, read: impl FnOnce(&str) -> Option<T>) -> Option<Option<T>> {
    if value == "default" {
        return Some(None);
    }
    read(value).map(Some)
}

pub(super) fn switch(value: &str) -> Option<Option<bool>> {
    word(value, |word| match word {
        "on" => Some(true),
        "off" => Some(false),
        _ => None,
    })
}

pub(super) fn number<T: FromStr + PartialOrd>(
    value: &str,
    range: RangeInclusive<T>,
) -> Option<Option<T>> {
    word(value, |digits| {
        whole(digits).filter(|number| range.contains(number))
    })
}

pub(super) fn on_off(is_on: bool) -> &'static str {
    if is_on { "on" } else { "off" }
}

fn decoder_word(decoder: Decoder) -> &'static str {
    match decoder {
        Decoder::Auto => "auto",
        Decoder::System => "system",
        Decoder::Software => "software",
    }
}

fn tone_map_word(tone_map: ToneMap) -> &'static str {
    match tone_map {
        ToneMap::Off => "off",
        ToneMap::Bt2390 => "bt2390",
        ToneMap::Hable => "hable",
    }
}

fn grain_word(grain: FilmGrain) -> &'static str {
    match grain {
        FilmGrain::Dav1d => "dav1d",
        FilmGrain::GpuD3d11 => "d3d11",
        FilmGrain::Off => "off",
    }
}

fn open_at_word(place: OpenAt) -> &'static str {
    match place {
        OpenAt::Window => "window",
        OpenAt::Exact => "exact",
        OpenAt::Seek => "seek",
        OpenAt::Off => "off",
    }
}

fn demux_word(demux: Demux) -> &'static str {
    match demux {
        Demux::Play => "play",
        Demux::Shadow => "shadow",
        Demux::Packets => "packets",
        Demux::Off => "off",
    }
}

fn dolby_route_word(route: i32) -> &'static str {
    match route {
        0 => "off",
        1 => "on",
        _ => "auto",
    }
}

pub fn answer(request: &Request, around: &impl Around) -> Answer {
    let films = around.media().film_switches();
    if request.method == "POST" {
        let tuned: Result<(), &str> = films.change(|set| {
            set.ffmpeg = set.ffmpeg.with(&request.query, &around.media().wrapper())?;
            Ok(())
        });
        if let Err(refused) = tuned {
            return Answer::bad(refused);
        }
    }
    let described = films.read(|set| set.ffmpeg.describe());
    Answer::ok(format!(
        "FFmpeg tuning: {described}; applies to the next FFmpeg player attempt\n"
    ))
}

#[cfg(test)]
mod tests;
