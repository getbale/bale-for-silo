//! What each of the console's hardware decoders takes, from the report of them all.

use serde::{Deserialize, Serialize};

mod report;
#[cfg(any(test, feature = "debug-probes"))]
pub use report::step_name;
pub use report::{Profile, ProfileError, Report, guid_text};

// D3D11_DECODER_PROFILE_* from the Windows SDK's d3d11.h, as [`guid_text`] writes them.
const H264: &str = "1b81be68-a0c7-11d3-b984-00c04f2e73c5";
const HEVC_MAIN: &str = "5b11d51b-2f4c-4452-bcc3-09f2a1160cc0";
const HEVC_MAIN10: &str = "107af0e0-ef1a-4d19-aba8-67a163073d13";
const VP9_PROFILE0: &str = "463707f8-a1d0-4585-876d-83aa6d60b89e";
const VP9_PROFILE2: &str = "a4c749ef-6ecf-48aa-8448-50a7a1165ff7";
const VC1: &str = "1b81bea3-a0c7-11d3-b984-00c04f2e73c5";
const MPEG2: &str = "ee27417f-5e28-4e65-beea-1d26b508adc9";

// DXGI_FORMAT_NV12 and DXGI_FORMAT_P010 (dxgiformat.h).
const NV12: i32 = 103;
const P010: i32 = 104;

/// A short log name for a claimable decoder profile, or "other".
fn profile_name(profile: &str) -> &'static str {
    match profile {
        H264 => "h264",
        HEVC_MAIN => "hevc-main",
        HEVC_MAIN10 => "hevc-main10",
        VP9_PROFILE0 => "vp9-profile0",
        VP9_PROFILE2 => "vp9-profile2",
        VC1 => "vc1",
        MPEG2 => "mpeg2",
        _ => "other",
    }
}

struct AcceptedSize {
    profile: String,
    format: i32,
    width: i32,
    height: i32,
}

#[derive(Serialize, Deserialize, Debug, PartialEq, Clone, Copy)]
pub struct DecodeSize {
    pub width: i32,
    pub height: i32,
}

/// `HardwareDecodeLimits`: the largest picture each decoder profile accepts, `None` when missing.
#[derive(Serialize, Deserialize, Debug, PartialEq, Default)]
pub struct Limits {
    pub h264: Option<DecodeSize>,
    pub hevc_main: Option<DecodeSize>,
    pub hevc_main10: Option<DecodeSize>,
    pub vp9_profile0: Option<DecodeSize>,
    pub vp9_profile2: Option<DecodeSize>,
    pub vc1: Option<DecodeSize>,
    pub mpeg2: Option<DecodeSize>,
    /// The probe walk failed part-way; H.264/HEVC it did not measure keep the 1080p baseline.
    pub partial: bool,
}

impl Limits {
    /// True when no claimable profile reported a size.
    pub fn is_empty(&self) -> bool {
        [
            self.h264,
            self.hevc_main,
            self.hevc_main10,
            self.vp9_profile0,
            self.vp9_profile2,
            self.vc1,
            self.mpeg2,
        ]
        .iter()
        .all(Option::is_none)
    }

    /// For the log.
    fn line(&self) -> String {
        let height = |size: Option<DecodeSize>| {
            size.map_or("none".to_owned(), |size| format!("{}p", size.height))
        };
        format!(
            "decode probe: h264={} hevc={}/{} vp9={}/{} vc1={} mpeg2={}",
            height(self.h264),
            height(self.hevc_main),
            height(self.hevc_main10),
            height(self.vp9_profile0),
            height(self.vp9_profile2),
            height(self.vc1),
            height(self.mpeg2)
        )
    }
}

/// Folds the probe's accepted (profile, output format, size) answers into the largest size per
/// profile. An 8-bit profile counts only with NV12 output and a 10-bit one only with P010, the
/// formats the playback pipeline uses for those depths. Other profiles are ignored.
fn from_accepted_sizes(accepted: &[AcceptedSize]) -> Limits {
    let largest = |profile: &str, format: i32| {
        let mut largest: Option<DecodeSize> = None;
        for size in accepted {
            if size.profile != profile
                || size.format != format
                || size.width <= 0
                || size.height <= 0
            {
                continue;
            }
            let pixels = |w: i32, h: i32| i64::from(w) * i64::from(h);
            if largest.is_none_or(|current| {
                pixels(size.width, size.height) > pixels(current.width, current.height)
            }) {
                largest = Some(DecodeSize {
                    width: size.width,
                    height: size.height,
                });
            }
        }
        largest
    };
    Limits {
        h264: largest(H264, NV12),
        hevc_main: largest(HEVC_MAIN, NV12),
        hevc_main10: largest(HEVC_MAIN10, P010),
        vp9_profile0: largest(VP9_PROFILE0, NV12),
        vp9_profile2: largest(VP9_PROFILE2, P010),
        vc1: largest(VC1, NV12),
        mpeg2: largest(MPEG2, NV12),
        partial: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fold(accepted: &[(&str, i32, i32, i32)]) -> Limits {
        let sizes = accepted
            .iter()
            .map(|&(profile, format, width, height)| AcceptedSize {
                profile: profile.to_owned(),
                format,
                width,
                height,
            });
        from_accepted_sizes(&sizes.collect::<Vec<_>>())
    }

    fn size(width: i32, height: i32) -> Option<DecodeSize> {
        Some(DecodeSize { width, height })
    }

    #[test]
    fn a_profile_counts_at_its_largest_size_in_its_own_format() {
        let limits = fold(&[
            (H264, NV12, 1920, 1080),
            (HEVC_MAIN, NV12, 7680, 4320),
            (HEVC_MAIN, NV12, 1920, 1080),
            (HEVC_MAIN, NV12, 3840, 2160),
            (HEVC_MAIN10, P010, 1920, 1080),
            (HEVC_MAIN10, P010, 3840, 2160),
            // 10 bits as 8 and 8 bits as 10 are not ways a film is played.
            (HEVC_MAIN10, NV12, 7680, 4320),
            (VP9_PROFILE0, P010, 3840, 2160),
            (VP9_PROFILE2, P010, 3840, 2160),
            // H.264 of more than one view is no claim.
            ("705b9d82-76cf-49d6-b7e6-ac8872db013c", NV12, 7680, 4320),
            (H264, NV12, 0, 0),
        ]);
        let expected = Limits {
            h264: size(1920, 1080),
            hevc_main: size(7680, 4320),
            hevc_main10: size(3840, 2160),
            vp9_profile2: size(3840, 2160),
            ..Limits::default()
        };
        assert_eq!(limits, expected);
        assert!(!limits.is_empty());
        assert!(fold(&[]).is_empty());
        assert!(fold(&[("another", NV12, 1920, 1080)]).is_empty());
    }

    #[test]
    fn older_codecs_need_their_own_full_decoder_and_8_bits() {
        let limits = fold(&[
            (VC1, NV12, 1920, 1080),
            (MPEG2, NV12, 720, 480),
            (MPEG2, NV12, 1920, 1080),
            (VC1, P010, 3840, 2160),
            (MPEG2, P010, 3840, 2160),
            // Decoders that do only a part of the work.
            ("1b81bea2-a0c7-11d3-b984-00c04f2e73c5", NV12, 3840, 2160),
            ("bf22ad00-03ea-4690-8077-473346209b7e", NV12, 3840, 2160),
        ]);
        let expected = Limits {
            vc1: size(1920, 1080),
            mpeg2: size(1920, 1080),
            ..Limits::default()
        };
        assert_eq!(limits, expected);
        assert!(fold(&[(VC1, P010, 1920, 1080), (MPEG2, P010, 1920, 1080)]).is_empty());
    }

    #[test]
    fn the_log_names_a_profile_that_leads_to_a_claim() {
        let names = [
            H264,
            HEVC_MAIN,
            HEVC_MAIN10,
            VP9_PROFILE0,
            VP9_PROFILE2,
            VC1,
            MPEG2,
            "x",
        ];
        assert_eq!(
            names.map(profile_name),
            [
                "h264",
                "hevc-main",
                "hevc-main10",
                "vp9-profile0",
                "vp9-profile2",
                "vc1",
                "mpeg2",
                "other"
            ]
        );
    }
}
