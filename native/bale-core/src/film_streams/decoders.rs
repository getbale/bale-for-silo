//! Who decodes the film's video. A film whose decoder isn't the one its plan was made for doesn't open: the plan's claims
//! hold for that decoder only.

use crate::dolby_vision7::base_layer_track_index;
use crate::film_opening::{Overrides, OwnDecoders};
use crate::route::RouteDecision;
use crate::software_decode::{
    OpenedVideoStream, VideoDecodersArgs, normalize_codec, video_decoders_allowed,
};

/// FFmpegInteropX's `DecoderEngine`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DecodedBy {
    /// Windows.
    System,
    Software,
    /// d3d11va, or rav1g on its route: the wrapper has no word of its own for that.
    D3d11,
    #[default]
    Unknown,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct FoundVideo {
    pub stream: i32,
    pub codec: Option<String>,
    pub by: DecodedBy,
}

/// The film's video streams, best first, as the wrapper lists them.
pub struct Decoders<'a> {
    pub route: &'a RouteDecision,
    pub rav1g: bool,
    pub overrides: Option<&'a Overrides>,
    pub videos: &'a [FoundVideo],
    /// The stream that the wrapper would play by itself.
    pub current: Option<i32>,
}

impl DecodedBy {
    /// For the statistics.
    pub fn name(self, rav1g: bool) -> &'static str {
        match self {
            Self::System => "System Decoder",
            Self::Software => "FFmpeg software",
            Self::D3d11 if rav1g => "rav1g",
            Self::D3d11 => "FFmpeg D3D11",
            Self::Unknown => "unknown",
        }
    }

    /// The wrapper calls bale_gpu's audio decoders FFmpeg software.
    pub fn audio_name(self, codec: Option<&str>, own: OwnDecoders) -> &'static str {
        if self != Self::Software {
            return self.name(false);
        }
        let codec = codec.unwrap_or_default().to_ascii_lowercase();
        let is = |has: bool, name: &str| has && codec.contains(name);
        if is(own.truehd, "truehd") {
            "MLP (Rust)"
        } else if is(own.flac, "flac") {
            "FLAC (Rust)"
        } else if is(own.opus, "opus") {
            "Opus (Rust)"
        } else if is(own.vorbis, "vorbis") {
            "Vorbis (Rust)"
        } else if is(own.alac, "alac") {
            "ALAC (Rust)"
        } else if is(own.mp2, "mp2") || is(own.mp2, "mp1") {
            "MPEG audio (Rust)"
        } else if own.pcm && codec.starts_with("pcm_") {
            "PCM (Rust)"
        } else {
            self.name(false)
        }
    }
}

impl Decoders<'_> {
    /// Before a frame is read.
    pub fn check(&self) -> Result<(), &'static str> {
        if self.rav1g {
            // rav1g, or dav1d if the open couldn't have it.
            let is_av1 = |video: &FoundVideo| {
                normalize_codec(video.codec.as_deref()).as_deref() == Some("av1")
                    && matches!(video.by, DecodedBy::D3d11 | DecodedBy::Software)
            };
            return self.all(
                is_av1,
                "The rav1g route requires its AV1 stream on rav1g or dav1d.",
            );
        }
        if self.route.dolby_vision7_base_layer {
            return self.check_base_layer();
        }
        if let Some(decoders) = self.overrides.and_then(|debug| debug.takes(self.route)) {
            if self.videos.is_empty() && self.route.video_codec.is_none() {
                return Ok(());
            }
            let is_taken = |video: &FoundVideo| decoders.contains(&video.by);
            return self.all(
                is_taken,
                "The video decoder violates the debug decoder override.",
            );
        }
        if self.route.console_stage() {
            let wrong = if self.route.software_video {
                "The software stage requires FFmpeg software decoding."
            } else {
                "The console stage requires d3d11va decoding."
            };
            return self.all(|video| video.by == self.frames(), wrong);
        }
        let streams = self.videos.iter().map(|video| OpenedVideoStream {
            codec: video.codec.clone(),
            software_decoder: video.by == DecodedBy::Software,
            system_decoder: video.by == DecodedBy::System,
        });
        let allowed = video_decoders_allowed(VideoDecodersArgs {
            software_video: self.route.software_video,
            streams: streams.collect(),
            software_codec: self.route.video_codec.clone(),
        });
        if allowed {
            Ok(())
        } else {
            Err("The video decoder violates the local fallback policy.")
        }
    }

    /// Whose frames the console's stage reads.
    fn frames(&self) -> DecodedBy {
        if self.route.software_video {
            DecodedBy::Software
        } else {
            DecodedBy::D3d11
        }
    }

    fn all(
        &self,
        is_right: impl Fn(&FoundVideo) -> bool,
        otherwise: &'static str,
    ) -> Result<(), &'static str> {
        if !self.videos.is_empty() && self.videos.iter().all(is_right) {
            Ok(())
        } else {
            Err(otherwise)
        }
    }

    /// FFmpeg may prefer the separate enhancement layer, or have lost the base. Only the base is ever shown, so whether the
    /// other one can be decoded doesn't matter.
    fn check_base_layer(&self) -> Result<(), &'static str> {
        let streams: Vec<i32> = self.videos.iter().map(|video| video.stream).collect();
        let index = base_layer_track_index(&streams, i32::try_from(streams.len()).ok())?;
        let base = &self.videos[index];
        let is_hevc = normalize_codec(base.codec.as_deref()).as_deref() == Some("hevc");
        if is_hevc && base.by == self.frames() && self.current == Some(base.stream) {
            Ok(())
        } else {
            Err("DV7 requires its HDR10 base layer through the selected decoder.")
        }
    }
}
