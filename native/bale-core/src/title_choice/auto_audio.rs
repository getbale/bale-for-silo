//! The audio track Auto takes when the server names none (TrackSelectionPresets.kt): language first (the viewer's, then
//! English), the main mix before commentary, then the best one that this console plays as it is. A language whose tracks
//! must be adapted still wins over another language's that needn't.

use std::borrow::Cow;
use std::cmp::Reverse;

use serde::Deserialize;

use crate::dotnet::{contains_ignore_case, is_letter_or_digit, lower};
use crate::language::subtitle_language_key;
use crate::models::AudioTrack;

/// What this console plays (PlaybackModels.kt `ClientCodecCapabilities`).
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct AudioCapabilities {
    decode_codecs: Vec<String>,
    passthrough: Option<Passthrough>,
}

/// What the receiver takes undecoded.
#[derive(Clone, Debug, PartialEq, Deserialize)]
struct Passthrough {
    codecs: Vec<String>,
    max_channels: i64,
    entries: Option<Vec<PassthroughEntry>>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
struct PassthroughEntry {
    codec: String,
    channel_counts: Vec<i64>,
}

impl AudioCapabilities {
    /// What Bale decodes. Nothing is passed on undecoded: no receiver was ever asked. The server adapts a track that a debug
    /// build doesn't decode.
    pub fn of_bale() -> Self {
        Self {
            decode_codecs: crate::evidence::baseline().audio_decode_codecs(),
            passthrough: None,
        }
    }
}

/// A track with its place in the file.
type Placed<'a> = (usize, &'a AudioTrack);

/// Its place in `tracks`.
pub fn best_ordinal(
    tracks: &[AudioTrack],
    preferred_language: Option<&str>,
    console: &AudioCapabilities,
) -> Option<usize> {
    let all: Vec<Placed> = tracks.iter().enumerate().collect();
    let preferred = subtitle_language_key(preferred_language);
    for language in [preferred.as_deref(), Some("en")].into_iter().flatten() {
        let is_spoken = |track: &AudioTrack| {
            subtitle_language_key(track.language.as_deref()).as_deref() == Some(language)
        };
        let spoken = all.iter().copied().filter(|(_, track)| is_spoken(track));
        let mixes = main_mixes(spoken.collect());
        if !mixes.is_empty() {
            return best(&mixes, |track| console.plays(track)).or_else(|| best(&mixes, |_| true));
        }
    }
    let mixes = main_mixes(all);
    let is_default = |track: &AudioTrack| track.default == Some(true);
    best(&mixes, |track| console.plays(track) && is_default(track))
        .or_else(|| best(&mixes, |track| console.plays(track)))
        .or_else(|| best(&mixes, is_default))
        .or_else(|| best(&mixes, |_| true))
}

/// Without commentary, unless there is nothing else.
fn main_mixes(tracks: Vec<Placed>) -> Vec<Placed> {
    let mixes = tracks.iter().copied();
    let mixes: Vec<Placed> = mixes.filter(|(_, track)| !is_commentary(track)).collect();
    if mixes.is_empty() { tracks } else { mixes }
}

fn is_commentary(track: &AudioTrack) -> bool {
    let words = [
        "commentary",
        "description",
        "descriptive",
        "director",
        "isolated score",
    ];
    let title = track.title.as_deref();
    words.iter().any(|word| contains_ignore_case(title, word))
}

/// By codec, channels, bitrate and the default flag; the first of equals.
fn best(tracks: &[Placed], is_wanted: impl Fn(&AudioTrack) -> bool) -> Option<usize> {
    let wanted = tracks.iter().filter(|(_, track)| is_wanted(track));
    let best = wanted.min_by_key(|(_, track)| {
        (
            Reverse(codec_rank(track.codec.as_deref())),
            Reverse(track.channels.unwrap_or(0)),
            Reverse(track.bitrate.unwrap_or(0)),
            track.default != Some(true),
        )
    });
    best.map(|(place, _)| *place)
}

impl AudioCapabilities {
    fn plays(&self, track: &AudioTrack) -> bool {
        let Some(codec) = codec_family(track.codec.as_deref()) else {
            return false;
        };
        // TrackSelectionPresets.kt treats AAC as the guaranteed decoder. Decode support is independent of the sink's encoded
        // channel limits: a native decoder can output/downmix to PCM instead.
        let mut decoded = self.decode_codecs.iter();
        if codec == "aac" || decoded.any(|own| codec_family(Some(own)).as_ref() == Some(&codec)) {
            return true;
        }
        let base = match &*codec {
            "eac3_joc" => Some("eac3"),
            "dts_hd" => Some("dts"),
            _ => None,
        };
        let mut names = [Some(&*codec), base].into_iter().flatten();
        let channels = track.channels.unwrap_or(0);
        (self.passthrough.as_ref())
            .is_some_and(|receiver| names.any(|name| receiver.takes(name, channels)))
    }
}

impl Passthrough {
    fn takes(&self, codec: &str, channels: i64) -> bool {
        if !self.codecs.iter().any(|own| own == codec) {
            return false;
        }
        if channels <= 0 {
            return true;
        }
        let mut entries = self.entries.iter().flatten();
        let entry = entries.find(|entry| entry.codec == codec);
        let counts = entry.map_or(&[][..], |entry| &entry.channel_counts);
        let Some(&most) = counts.iter().max() else {
            return channels <= self.max_channels;
        };
        // PlaybackCapabilityDetector.kt: only 2, 6 and 8 were probed; an absent one is refused, other counts use this codec's
        // own maximum.
        counts.contains(&channels) || !matches!(channels, 2 | 6 | 8) && channels <= most
    }
}

/// TrackSelectionPresets.kt's `audioPreferenceCodec`, then MountedAudioMatching.kt's `canonicalAudioCodecFamily`: JOC and
/// DTS-HD keep their own names, since they rank above their family. `None` for a codec nobody named.
fn codec_family(codec: Option<&str>) -> Option<Cow<'static, str>> {
    let name = codec?.rsplit('/').next().unwrap_or_default();
    let mut name = lower(name);
    name.retain(is_letter_or_digit);
    let has = |parts: &[&str]| parts.iter().any(|part| name.contains(part));
    let starts = |parts: &[&str]| parts.iter().any(|part| name.starts_with(part));
    let family = if name.is_empty() {
        return None;
    } else if has(&["truehd"]) || name == "mlp" {
        "truehd"
    } else if has(&["eac3joc", "ec3joc"]) {
        "eac3_joc"
    } else if has(&["dtshd", "dtsma", "dtshra"]) {
        "dts_hd"
    } else if starts(&["ec3", "eac3"]) || name == "ddp" {
        "eac3"
    } else if starts(&["ac3"]) {
        "ac3"
    } else if starts(&["ac4"]) {
        "ac4"
    } else if starts(&["mp4a"]) || name == "aac" || name == "aacl" {
        "aac"
    } else if starts(&["vnddts", "dts"]) || name == "dca" {
        "dts"
    } else if starts(&["flac"]) {
        "flac"
    } else if starts(&["opus"]) {
        "opus"
    } else if starts(&["vorbis"]) {
        "vorbis"
    } else if starts(&["mpeg"]) || name == "mp3" || name == "mp2" {
        "mp3"
    } else if starts(&["pcm", "raw"]) {
        "pcm"
    } else {
        return Some(name.into());
    };
    Some(family.into())
}

fn codec_rank(codec: Option<&str>) -> u16 {
    match codec_family(codec).as_deref() {
        Some("truehd") => 1000,
        Some("eac3_joc") => 950,
        Some("eac3") => 900,
        Some("dts_hd") => 850,
        Some("flac") => 825,
        Some("ac4") => 800,
        Some("dts") => 700,
        Some("ac3") => 650,
        Some("aac") => 500,
        Some("opus") => 450,
        Some("vorbis") => 400,
        Some("mp3") => 300,
        Some("pcm") => 250,
        _ => 0,
    }
}

#[cfg(test)]
mod tests;
