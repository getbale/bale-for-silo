//! What this console claims to play, from what it found out about itself: [`claims_of`] is what a start tells the server, and
//! [`version_match`] what Auto picks a file by, so that it takes one the player's claims can play.

use serde::Serialize;

use super::{
    DeviceClaims, VideoDecodeClaim, baseline, for_hardware, hardware_preference_decode,
    video_decode,
};
use crate::display::{DisplayHdr, largest_height};
use crate::formatting::DisplayMatch;
use crate::hardware::Limits;
use crate::models::{DisplayMode, VideoDecode};
use crate::software_decode::{DeviceFilter, DeviceLists, FilterDeviceArgs, filter_device};

/// The decoders of this console, the same until the app ends.
#[derive(Clone, Copy)]
pub struct Decoders<'a> {
    /// What the hardware's decoders take; `None` when they couldn't be asked or have nothing: the fixed 1080p baseline.
    pub hardware: Option<&'a Limits>,
    /// Software video is measured on this console ([`crate::software_decode::software_video_supported`]).
    pub software_video: bool,
    /// rav1g.dll is usable ([`crate::av1_decoder::library_status`]).
    pub rav1g: bool,
}

/// What bale_gpu.dll's console stage can do with the pinned wrapper.
#[derive(Clone, Copy, Default)]
pub struct Stage {
    /// It maps HDR to SDR.
    pub is_available: bool,
    /// It takes FFmpeg's software frames (docs/software-decode.md, phase B): HDR software video may be mapped here.
    pub takes_software_frames: bool,
    /// It makes SDR pictures smaller, which the 4K software entry needs.
    pub scales_sdr: bool,
}

/// What this start may claim.
#[derive(Clone, Copy)]
pub struct Asked {
    /// rav1g's AV1 entry: up to 2160p60 at the 40 Mbps soft ceiling, beside dav1d's 1080p60, and the HDR AV1 tone map of
    /// rav1g's display pass (owner, 2026-11-26: rav1g is the default AV1 decoder in every build). Only the debug server's
    /// `av1-decoder dav1d` and `av1-claim 1080` don't want it.
    pub rav1g: bool,
    /// The viewer's Hardware Decoding is 4K Only.
    pub hardware_only_above_1080p: bool,
}

#[derive(Serialize)]
pub struct ClaimsOfConsole {
    pub capabilities: DeviceClaims,
    pub software_video: bool,
    /// They carry rav1g's AV1 entry.
    pub rav1g: bool,
}

/// `display`: what the connected display's modes say ([`crate::display::hdr_of`]).
pub fn claims_of(
    decoders: Decoders,
    stage: Stage,
    display: DisplayHdr,
    asked: Asked,
) -> ClaimsOfConsole {
    let rav1g = asked.rav1g && decoders.software_video && decoders.rav1g;
    let mut claims = probed(decoders.hardware, rav1g);
    claims.hdr = display.hdr;
    claims.display_hdr_evidence = display.evidence;
    claims.original_dynamic_range_mapping_supported = stage.is_available;
    let takes_software_frames = stage.is_available && stage.takes_software_frames;
    claims.software_dynamic_range_mapping_supported = takes_software_frames;
    // rav1g's display pass maps HDR AV1 to SDR itself (wrapper bale.74, the rav1g route's default since 2026-11-24), so HDR
    // AV1 originals are promised like HEVC and VP9 ones wherever rav1g decodes them.
    claims.av1_dynamic_range_mapping_supported = rav1g;
    claims.prefer_software_to_1080p(asked.hardware_only_above_1080p);
    claims.keep(DeviceFilter::ForSoftwareStage {
        supported: takes_software_frames && stage.scales_sdr,
    });
    claims.keep(DeviceFilter::ForSoftwareVideo {
        supported: decoders.software_video,
    });
    ClaimsOfConsole {
        capabilities: claims,
        software_video: decoders.software_video,
        rav1g,
    }
}

/// `ConsoleEvidence.ForHardware`.
fn probed(hardware: Option<&Limits>, rav1g: bool) -> DeviceClaims {
    let mut claims = baseline();
    match for_hardware(hardware, rav1g) {
        Some(found) => {
            claims.video_codecs = found.video_codecs;
            claims.video_decode = found.video_decode;
        }
        None => claims.video_decode = video_decode(None, rav1g),
    }
    claims
}

impl DeviceClaims {
    pub(super) fn prefer_software_to_1080p(&mut self, is_wanted: bool) {
        if is_wanted {
            self.video_decode.extend(hardware_preference_decode());
        }
    }

    /// Drops what the filter drops.
    pub(super) fn keep(&mut self, filter: DeviceFilter) {
        let texts = |list: &[&str]| list.iter().map(|&text| text.to_owned()).collect();
        let entry = |claim: &VideoDecodeClaim| VideoDecode {
            codec: claim.codec.to_owned(),
            hardware: claim.hardware,
            max_width: claim.max_width,
            max_height: claim.max_height,
        };
        let device = DeviceLists {
            video_codecs: texts(&self.video_codecs),
            video_decode: self.video_decode.iter().map(entry).collect(),
            audio_decode_codecs: texts(&self.audio_decode_codecs),
            containers: texts(&self.containers),
        };
        let kept = filter_device(FilterDeviceArgs { device, filter });
        let keep = |list: &mut Vec<&str>, kept: &[String]| {
            list.retain(|name| kept.iter().any(|kept| kept == name));
        };
        keep(&mut self.video_codecs, &kept.video_codecs);
        keep(&mut self.audio_decode_codecs, &kept.audio_decode_codecs);
        keep(&mut self.containers, &kept.containers);
        let mut place = 0..;
        (self.video_decode).retain(|_| {
            place
                .next()
                .is_some_and(|at| kept.video_decode.contains(&at))
        });
    }
}

/// `DisplayVersionMatch`: what Auto goes by on the connected display (docs/player-plan.md, "Display resolution matching").
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct VersionMatch {
    /// The height of the display's largest mode.
    pub display_max_height: i32,
    pub video_decode: Vec<VideoDecodeClaim>,
}

impl VersionMatch {
    /// As the pages take it.
    pub fn for_pages(&self) -> DisplayMatch {
        DisplayMatch {
            display_max_height: self.display_max_height,
            video_decode: self.video_decode.iter().map(Into::into).collect(),
        }
    }

    pub fn line(found: Option<&Self>) -> String {
        match found {
            None => "version match: off (no display modes)".to_owned(),
            Some(found) => format!(
                "version match: display={}p claims={}",
                found.display_max_height,
                found.video_decode.len()
            ),
        }
    }
}

/// `modes`: the display's, or `None` when they can't be read. Without any there is no match, which is the official Auto, the
/// highest version first. The decode claims don't depend on what the display can show.
pub fn version_match(
    decoders: Decoders,
    hardware_only_above_1080p: bool,
    modes: Option<&[DisplayMode]>,
) -> Option<VersionMatch> {
    let display_max_height = largest_height(modes?)?;
    let mut claims = probed(decoders.hardware, decoders.rav1g && decoders.software_video);
    claims.prefer_software_to_1080p(hardware_only_above_1080p);
    claims.keep(DeviceFilter::ForSoftwareVideo {
        supported: decoders.software_video,
    });
    Some(VersionMatch {
        display_max_height,
        video_decode: claims.video_decode,
    })
}

#[cfg(test)]
mod tests;
