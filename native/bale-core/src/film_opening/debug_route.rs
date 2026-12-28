//! What the debug server says of a file that plays without a server: which way it takes, and why it can't play here, which
//! a viewer's play would leave to the server.

use super::{Opening, Overrides, Question};
use crate::route::RouteDecision;
use crate::software_decode::{SOFTWARE_FALLBACK_VIDEO_CODECS, VIDEO_CODECS, contains};
use crate::tone_map::software_stage_wrapper_supported;

const RAV1G: &str = "rav1g";

/// The debug server's file, beside its question.
pub struct DebugFileRoute<'a> {
    pub question: &'a Question,
    pub opening: &'a Opening,
    pub overrides: &'a Overrides,
    /// The viewer's pick of a subtitle stream came with it.
    pub has_subtitle: bool,
    /// What Bale found out about rav1g.dll.
    pub rav1g: &'a str,
}

impl DebugFileRoute<'_> {
    fn route(&self) -> &RouteDecision {
        &self.opening.route
    }

    fn asks_rav1g(&self) -> bool {
        self.question.attempt.av1_decoder == RAV1G
    }

    fn codec(&self) -> &str {
        self.route().video_codec.as_deref().unwrap_or_default()
    }

    /// Why it can't play here.
    pub fn refused(&self) -> Option<String> {
        let route = self.route();
        self.refused_codec()
            .or_else(|| {
                (self.has_subtitle && !route.use_ffmpeg).then(|| {
                    "sub= needs the FFmpeg route; this file takes the system route (debug: scripts/bale-debug.sh ffmpeg direct forces it)".to_owned()
                })
            })
            .or_else(|| self.refused_stage())
    }

    /// The hardware decoder can't take it, and FFmpeg doesn't either.
    fn refused_codec(&self) -> Option<String> {
        let route = self.route();
        let codec = route.video_codec.as_deref()?;
        let plays = !route.software_video
            || VIDEO_CODECS.contains(&codec)
            || route.software_fallback
            || self.overrides.admits_software_fallback(route);
        if plays {
            return None;
        }
        Some(if !contains(SOFTWARE_FALLBACK_VIDEO_CODECS, Some(codec)) {
            format!(
                "{codec} at this size/rate exceeds the console's hardware decoder and Bale does not software-decode {codec}; no server here to transcode"
            )
        } else if route.console_stage()
            && !software_stage_wrapper_supported(&self.question.console.wrapper)
        {
            format!(
                "{codec} past the console's hardware decoder needs FFmpeg software, and this wrapper's console stage takes only d3d11va frames (bale.80+ takes software frames); no server here to tone-map"
            )
        } else {
            format!(
                "{codec} is past the console's hardware decoder and outside Bale's software envelope (the claimed envelopes; 4:2:2/4:4:4 up to 30 fps; frames above 1080p only through the stage's downscale; see docs/software-decode.md) (debug: ffmpeg-tune swfallback=on); no server here to transcode"
            )
        })
    }

    fn refused_stage(&self) -> Option<String> {
        let route = self.route();
        if route.console_tone_map && !route.use_ffmpeg {
            return Some(
                "tone map declined: FFmpeg is disabled or the codec is unsupported".to_owned(),
            );
        }
        if route.console_stage() && !self.question.console.stage {
            return Some("console stage declined: runtime is unavailable".to_owned());
        }
        let maps = match self.codec() {
            "hevc" | "vp9" => true,
            "h264" => route.software_video,
            "av1" => self.asks_rav1g() && self.question.console.rav1g_usable,
            _ => false,
        };
        if !route.console_tone_map || maps {
            return None;
        }
        Some(if self.codec() == "av1" && self.asks_rav1g() {
            format!("tone map declined: AV1 needs rav1g ({})", self.rav1g)
        } else {
            "tone map declined: requires HEVC/VP9, software H.264 or rav1g AV1".to_owned()
        })
    }

    pub fn words(&self) -> String {
        let route = self.route();
        let kind = if route.software_video {
            "software"
        } else {
            "system"
        };
        let has_stage = route.console_stage();
        let stage = if has_stage { "True" } else { "False" };
        let mut words = format!("route={kind} codec={} stage={stage}", self.codec());
        if route.software_fallback {
            words += "; software fallback (past the hardware decoder, inside the release envelope";
            words += if has_stage {
                ", through the console stage)"
            } else {
                ")"
            };
        } else if self.overrides.admits_software_fallback(route) {
            words +=
                "; debug software fallback (past the release envelope; release builds refuse it)";
        }
        if self.codec() == "av1" {
            words += &self.av1();
        }
        words
    }

    fn av1(&self) -> String {
        let source = self.opening.source.as_ref();
        if !self.overrides.software_video(self.route().software_video) {
            "; rav1g not applied: ffmpeg-tune decoder override".to_owned()
        } else if !self.asks_rav1g() {
            "; rav1g not selected (av1-decoder dav1d)".to_owned()
        } else if !self.question.console.rav1g_usable {
            format!("; rav1g unavailable ({}); dav1d", self.rav1g)
        } else if source.is_some_and(|source| source.av1.rav1g) {
            "; rav1g requested (no server fps/size claim gate)".to_owned()
        } else {
            "; rav1g declined: route is not software AV1 or decoder was withdrawn".to_owned()
        }
    }
}
