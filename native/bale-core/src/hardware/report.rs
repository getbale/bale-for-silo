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
    fn a_guid_reads_as_the_sdk_writes_it() {
        let bytes = [
            0x68, 0xbe, 0x81, 0x1b, 0xc7, 0xa0, 0xd3, 0x11, 0xb9, 0x84, 0x00, 0xc0, 0x4f, 0x2e,
            0x73, 0xc5,
        ];
        assert_eq!(guid_text(bytes), H264);
    }
}
