//! What bale_gpu.dll says of the console's video decoders (`bale_gpu_decode_probe`), and what the app makes of it.

use std::fmt::Write;

use super::{AcceptedSize, Limits, NV12, P010, from_accepted_sizes, profile_name};

/// The bits of a profile's sizes, as bale_gpu.dll has them.
const SIZES: [(u8, &str, i32, i32); 3] = [
    (1, "1080p", 1920, 1080),
    (2, "4K", 3840, 2160),
    (4, "8K", 7680, 4320),
];

/// What bale_gpu.dll got through.
#[derive(Clone, Debug, Default)]
pub struct Report {
    pub feature_level: Option<i32>,
    pub profile_count: Option<u32>,
    pub profiles: Vec<Profile>,
    /// What ended it all: the device, the video device or the number of profiles. What was found before it stands.
    pub error: Option<i32>,
    /// Profiles that failed alone. The others were asked nonetheless.
    pub profile_errors: Vec<ProfileError>,
}

#[derive(Clone, Debug)]
pub struct Profile {
    /// As `Guid.ToString()` writes it ([`guid_text`]).
    pub id: String,
    /// The sizes it decodes to 8 bits a colour, as bits; `None` when it doesn't.
    pub nv12: Option<u8>,
    /// The same for 10 bits.
    pub p010: Option<u8>,
}

#[derive(Clone, Debug)]
pub struct ProfileError {
    pub index: u32,
    pub id: Option<String>,
    pub code: i32,
}

/// A GUID as it is in memory on Windows.
pub fn guid_text(bytes: [u8; 16]) -> String {
    let [a, b, c, d, e, f, g, h, rest @ ..] = bytes;
    let mut text = format!(
        "{:08x}-{:04x}-{:04x}-",
        u32::from_le_bytes([a, b, c, d]),
        u16::from_le_bytes([e, f]),
        u16::from_le_bytes([g, h])
    );
    for (place, byte) in rest.into_iter().enumerate() {
        if place == 2 {
            text.push('-');
        }
        _ = write!(text, "{byte:02x}");
    }
    text
}

impl Profile {
    /// Its output formats, each with the sizes it takes.
    fn formats(&self) -> impl Iterator<Item = (&'static str, i32, u8)> {
        let formats = [("NV12", NV12, self.nv12), ("P010", P010, self.p010)];
        let supported = |(name, format, sizes): (_, _, Option<u8>)| Some((name, format, sizes?));
        formats.into_iter().filter_map(supported)
    }
}

impl Report {
    /// The largest pictures the decoders take, and the lines for the log: codes only. `None`: nothing was found, and the claims
    /// are the fixed 1080p baseline.
    pub fn limits(&self) -> (Option<Limits>, Vec<String>) {
        let mut lines: Vec<_> = (self.profile_errors.iter())
            .map(|failed| {
                let name = failed.id.as_deref().map_or("unknown", profile_name);
                let ProfileError { index, code, .. } = failed;
                format!("decode probe: profile {index} {name} failed hr=0x{code:08X}; skipped")
            })
            .collect();
        if let Some(error) = self.error {
            let count = self.profiles.len();
            lines.push(format!(
                "decode probe: walk stopped hr=0x{error:08X} after {count} profiles"
            ));
        }
        let limits = Limits {
            partial: self.error.is_some() || !self.profile_errors.is_empty(),
            ..from_accepted_sizes(&self.accepted())
        };
        if limits.is_empty() {
            lines.push("decode probe: no decoder sizes; using the 1080p baseline claims".into());
            return (None, lines);
        }
        // What wasn't measured of H.264 and HEVC falls back to the baseline, and the others stay unclaimed (evidence.rs).
        if limits.partial {
            lines.push("decode probe: partial; keeping the measured profiles".into());
        }
        lines.push(limits.line());
        (Some(limits), lines)
    }

    fn accepted(&self) -> Vec<AcceptedSize> {
        let mut accepted = Vec::new();
        for profile in &self.profiles {
            for (_, format, sizes) in profile.formats() {
                let taken = SIZES.iter().filter(|size| sizes & size.0 != 0);
                accepted.extend(taken.map(|&(_, _, width, height)| AcceptedSize {
                    profile: profile.id.clone(),
                    format,
                    width,
                    height,
                }));
            }
        }
        accepted
    }
}

/// The debug server's `caps gpu`.
#[cfg(any(test, feature = "debug-probes"))]
impl Report {
    pub fn text(&self) -> String {
        let mut text =
            "GPU (D3D11 hardware video decode; independent of installed decoders):\n".to_owned();
        if let Some(level) = self.feature_level {
            _ = writeln!(text, "  Feature level: 0x{level:04X}");
        }
        if let Some(count) = self.profile_count {
            _ = writeln!(text, "  Decoder profiles: {count}");
        }
        for profile in &self.profiles {
            let named = |(name, _, sizes): (&'static str, _, u8)| {
                let taken = SIZES.iter().filter(|size| sizes & size.0 != 0);
                let names: Vec<_> = [name].into_iter().chain(taken.map(|size| size.1)).collect();
                names.join(" ")
            };
            let formats: Vec<_> = profile.formats().map(named).collect();
            let formats = match formats.is_empty() {
                true => "(no output formats)".to_owned(),
                false => formats.join("; "),
            };
            let name = PROFILE_NAMES.iter().find(|name| name.0 == profile.id);
            let name = name.map_or(profile.id.as_str(), |name| name.1);
            _ = writeln!(text, "  {name}: {formats}");
        }
        if let Some(error) = self.error {
            _ = writeln!(text, "gpu error: 0x{error:08X}");
        }
        text
    }
}

/// How far bale_gpu.dll is, for the debug server's log: the console has ended the app in one of these before.
#[cfg(any(test, feature = "debug-probes"))]
pub fn step_name(stage: u32, value: u32) -> Option<String> {
    Some(match stage {
        1 => "before device creation".to_owned(),
        2 => format!("before profile loop ({value} profiles)"),
        3 => "before COM release".to_owned(),
        _ => return None,
    })
}

/// `D3D11_DECODER_PROFILE_*` of the Windows SDK's d3d11.h.
#[cfg(any(test, feature = "debug-probes"))]
#[rustfmt::skip]
const PROFILE_NAMES: [(&str, &str); 15] = [
    ("1b81be68-a0c7-11d3-b984-00c04f2e73c5", "H264_VLD_NOFGT"),
    ("705b9d82-76cf-49d6-b7e6-ac8872db013c", "H264_VLD_MULTIVIEW_NOFGT"),
    ("efd64d74-c9e8-41d7-a5e9-e9b0e39fa319", "MPEG4PT2_VLD_SIMPLE"),
    ("1b81bea3-a0c7-11d3-b984-00c04f2e73c5", "VC1_VLD"),
    ("5b11d51b-2f4c-4452-bcc3-09f2a1160cc0", "HEVC_VLD_MAIN"),
    ("107af0e0-ef1a-4d19-aba8-67a163073d13", "HEVC_VLD_MAIN10"),
    ("463707f8-a1d0-4585-876d-83aa6d60b89e", "VP9_VLD_PROFILE0"),
    ("a4c749ef-6ecf-48aa-8448-50a7a1165ff7", "VP9_VLD_10BIT_PROFILE2"),
    ("b8be4ccb-cf53-46ba-8d59-d6b8a6da5d2a", "AV1_VLD_PROFILE0"),
    ("6936ff0f-45b1-4163-9cc1-646ef6946108", "AV1_VLD_PROFILE1"),
    ("0c5f2aa1-e541-4089-bb7b-98110a19d7c8", "AV1_VLD_PROFILE2"),
    ("90b899ea-3a62-4705-88b3-8df04b2744e7", "VP8_VLD"),
    ("ee27417f-5e28-4e65-beea-1d26b508adc9", "MPEG2_VLD"),
    ("86695f12-340e-4f04-9fd3-9253dd327460", "MPEG2and1_VLD"),
    ("1b81bea4-a0c7-11d3-b984-00c04f2e73c5", "VC1_D2010"),
];

#[cfg(test)]
mod tests {
    use super::super::{H264, HEVC_MAIN, HEVC_MAIN10, MPEG2, VC1, VP9_PROFILE0, VP9_PROFILE2};
    use super::*;

    fn profile(id: &str, nv12: Option<u8>, p010: Option<u8>) -> Profile {
        let id = id.to_owned();
        Profile { id, nv12, p010 }
    }

    fn series_x() -> Report {
        Report {
            feature_level: Some(0xB000),
            profile_count: Some(9),
            profiles: vec![
                profile(H264, Some(3), None),
                profile(HEVC_MAIN, Some(7), Some(0)),
                profile(HEVC_MAIN10, None, Some(7)),
                profile(VP9_PROFILE0, Some(3), None),
                profile(VP9_PROFILE2, None, Some(3)),
                profile(VC1, Some(1), None),
                profile("1b81bea4-a0c7-11d3-b984-00c04f2e73c5", None, None),
                profile("00000000-0000-0000-0000-000000000001", Some(1), None),
            ],
            ..Report::default()
        }
    }

    #[test]
    fn a_console_says_the_largest_pictures_of_its_decoders() {
        let (limits, lines) = series_x().limits();
        let height = |size: Option<super::super::DecodeSize>| size.map(|size| size.height);
        let limits = limits.unwrap();
        let hevc = [height(limits.hevc_main), height(limits.hevc_main10)];
        assert_eq!((hevc, limits.partial), ([Some(4320); 2], false));
        assert_eq!(
            lines,
            ["decode probe: h264=2160p hevc=4320p/4320p vp9=2160p/2160p vc1=1080p mpeg2=none"]
        );
    }

    #[test]
    fn what_was_measured_before_a_failure_stands() {
        let mut report = series_x();
        report.profiles.truncate(1);
        report.error = Some(0x887A_0005_u32 as i32);
        report.profile_errors = vec![
            ProfileError {
                index: 1,
                id: Some(MPEG2.to_owned()),
                code: 0x8007_0057_u32 as i32,
            },
            ProfileError {
                index: 2,
                id: None,
                code: -1,
            },
        ];
        let (limits, lines) = report.limits();
        assert!(limits.is_some_and(|limits| limits.partial && limits.hevc_main.is_none()));
        assert_eq!(
            lines,
            [
                "decode probe: profile 1 mpeg2 failed hr=0x80070057; skipped",
                "decode probe: profile 2 unknown failed hr=0xFFFFFFFF; skipped",
                "decode probe: walk stopped hr=0x887A0005 after 1 profiles",
                "decode probe: partial; keeping the measured profiles",
                "decode probe: h264=2160p hevc=none/none vp9=none/none vc1=none mpeg2=none",
            ]
        );
    }

    #[test]
    fn a_console_without_decoders_keeps_the_baseline() {
        let (limits, lines) = Report::default().limits();
        assert_eq!(limits, None);
        assert_eq!(
            lines,
            ["decode probe: no decoder sizes; using the 1080p baseline claims"]
        );
        // The wrong output format for its depth counts for nothing.
        let mut report = series_x();
        report.profiles = vec![
            profile(HEVC_MAIN, None, Some(7)),
            profile(HEVC_MAIN10, Some(7), None),
        ];
        assert_eq!(report.limits().0, None);
    }

    #[test]
    fn the_debug_server_lists_every_profile() {
        let mut report = series_x();
        report.error = Some(0x8000_4005_u32 as i32);
        assert_eq!(
            report.text(),
            "GPU (D3D11 hardware video decode; independent of installed decoders):\n  \
             Feature level: 0xB000\n  Decoder profiles: 9\n  H264_VLD_NOFGT: NV12 1080p 4K\n  \
             HEVC_VLD_MAIN: NV12 1080p 4K 8K; P010\n  HEVC_VLD_MAIN10: P010 1080p 4K 8K\n  \
             VP9_VLD_PROFILE0: NV12 1080p 4K\n  VP9_VLD_10BIT_PROFILE2: P010 1080p 4K\n  \
             VC1_VLD: NV12 1080p\n  VC1_D2010: (no output formats)\n  \
             00000000-0000-0000-0000-000000000001: NV12 1080p\ngpu error: 0x80004005\n"
        );
        let steps = [step_name(1, 0), step_name(2, 15), step_name(3, 0)];
        let steps = steps.map(Option::unwrap);
        assert_eq!(
            steps,
            [
                "before device creation",
                "before profile loop (15 profiles)",
                "before COM release"
            ]
        );
        assert_eq!(step_name(4, 0), None);
    }

    #[test]
    fn a_guid_reads_as_the_sdk_writes_it() {
        let bytes = [
            0x68, 0xbe, 0x81, 0x1b, 0xc7, 0xa0, 0xd3, 0x11, 0xb9, 0x84, 0x00, 0xc0, 0x4f, 0x2e,
            0x73, 0xc5,
        ];
        assert_eq!(guid_text(bytes), H264);
    }
}
