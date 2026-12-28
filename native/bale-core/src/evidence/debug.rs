//! What the debug server's switches take from this console's claims, or add to them, for one attempt. Later switches see what
//! the earlier ones left.

use serde::Deserialize;

use super::{ClaimsOfConsole, DeviceClaims, video_decode};
use crate::film_opening::Overrides;
use crate::hardware::Limits;
use crate::models::HdrCapabilities;
use crate::software_decode::DeviceFilter;

#[derive(Clone, Debug, Deserialize)]
pub struct ClaimSwitches {
    /// `av1-claim`: 1080 or 2160.
    pub av1_max_height: i32,
    /// `av1-claim 2160-dav1d`: dav1d claims as much as rav1g.
    pub claims_4k_with_dav1d: bool,
    /// `av1-decoder`: "rav1g" or "dav1d".
    pub av1_decoder: String,
    /// `rav1g-tune display=off`: the stage takes rav1g's frames, so that HDR AV1 stays the server's.
    pub has_display_output: bool,
    /// `hdr-pretend`: the display counts as one with HDR10.
    pub pretends_hdr: bool,
    /// `ffmpeg off`: nothing that needs FFmpeg.
    pub is_ffmpeg_off: bool,
}

impl Default for ClaimSwitches {
    fn default() -> Self {
        Self {
            av1_max_height: 2160,
            claims_4k_with_dav1d: false,
            av1_decoder: "rav1g".to_owned(),
            has_display_output: true,
            pretends_hdr: false,
            is_ffmpeg_off: false,
        }
    }
}

impl ClaimSwitches {
    /// Whether the attempt may claim rav1g's AV1 entry ([`super::Asked::rav1g`]).
    pub fn asks_rav1g(&self) -> bool {
        self.av1_max_height == 2160 && self.av1_decoder == "rav1g"
    }

    fn forces_4k(&self, claims: &ClaimsOfConsole) -> bool {
        self.claims_4k_with_dav1d && claims.software_video && !claims.rav1g
    }

    /// The claims as the switches leave them, and the log's line about AV1. `hardware`: what the claims were made of;
    /// `rav1g`: why rav1g.dll can't be used, or None.
    pub fn apply(
        &self,
        claims: &mut ClaimsOfConsole,
        overrides: &Overrides,
        hardware: Option<&Limits>,
        hardware_only_above_1080p: bool,
        rav1g: Option<&str>,
    ) -> Option<String> {
        let is_forced = self.forces_4k(claims);
        let device = &mut claims.capabilities;
        if is_forced {
            // The hardware's claims stay as they were asked; only rav1g's entry joins them.
            device.video_decode = video_decode(hardware, true);
            device.prefer_software_to_1080p(hardware_only_above_1080p);
        }
        if !self.has_display_output {
            device.av1_dynamic_range_mapping_supported = false;
        }
        if self.is_ffmpeg_off {
            device.lose_ffmpeg();
        }
        if self.pretends_hdr {
            device.hdr = HdrCapabilities {
                hdr10: true,
                ..HdrCapabilities::default()
            };
            device.display_hdr_evidence = "exact";
        }
        // A comparison that may show a wrong picture must not promise the server that the console maps it.
        device.original_dynamic_range_mapping_supported &= overrides.maps_range();
        device.original_dolby_vision7_base_layer_supported &= overrides.maps_base_layer();
        (claims.software_video && !self.is_ffmpeg_off)
            .then(|| self.line(claims.rav1g, is_forced, rav1g))
    }

    fn line(&self, claims_rav1g: bool, is_forced: bool, rav1g: Option<&str>) -> String {
        let claim = match rav1g {
            _ if claims_rav1g => "2160p60 40 Mbps (rav1g)".to_owned(),
            _ if is_forced => "2160p60 40 Mbps (debug av1-claim 2160-dav1d)".to_owned(),
            Some(why) => format!("1080p60 (dav1d; {why})"),
            None if self.av1_decoder != "rav1g" => {
                "1080p60 (dav1d; debug av1-decoder dav1d)".to_owned()
            }
            None => "1080p60 (dav1d; debug av1-claim 1080)".to_owned(),
        };
        format!("player: av1 claim={claim}")
    }
}

impl DeviceClaims {
    fn lose_ffmpeg(&mut self) {
        self.keep(DeviceFilter::WithoutFallbacks);
        self.original_dolby_vision8_base_layer_supported = false;
        self.original_dolby_vision7_base_layer_supported = false;
        self.original_dynamic_range_mapping_supported = false;
        self.progressive_supported = false;
        self.hls_ffmpeg_supported = false;
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::super::{Asked, Decoders, Stage, claims_of};
    use super::*;
    use crate::display::hdr_of;

    fn claims(rav1g: bool) -> ClaimsOfConsole {
        let decoders = Decoders {
            hardware: None,
            software_video: true,
            rav1g,
        };
        let stage = Stage {
            is_available: true,
            takes_software_frames: true,
            scales_sdr: true,
        };
        let asked = Asked {
            rav1g,
            hardware_only_above_1080p: false,
        };
        claims_of(decoders, stage, hdr_of(None).0, asked)
    }

    fn applied(switches: &ClaimSwitches, overrides: Value) -> (Value, Option<String>) {
        let mut claims = claims(switches.asks_rav1g());
        let overrides = serde_json::from_value(overrides).unwrap();
        let line = switches.apply(&mut claims, &overrides, None, false, None);
        (json!(claims.capabilities), line)
    }

    fn has_4k_av1(device: &Value) -> bool {
        let entries = device["video_decode"].as_array().unwrap();
        (entries.iter()).any(|entry| entry["codec"] == "av1" && entry["max_height"] == 2160)
    }

    #[test]
    fn without_a_switch_the_claims_are_a_viewers() {
        let (device, line) = applied(&ClaimSwitches::default(), json!({}));
        assert_eq!(device, json!(claims(true).capabilities));
        let expected = "player: av1 claim=2160p60 40 Mbps (rav1g)";
        assert_eq!(line.as_deref(), Some(expected));
    }

    #[test]
    fn dav1d_claims_4k_only_when_it_is_forced_to() {
        let mut switches = ClaimSwitches {
            av1_decoder: "dav1d".to_owned(),
            ..ClaimSwitches::default()
        };
        let (device, line) = applied(&switches, json!({}));
        assert!(!has_4k_av1(&device));
        let expected = "player: av1 claim=1080p60 (dav1d; debug av1-decoder dav1d)";
        assert_eq!(line.as_deref(), Some(expected));

        switches.claims_4k_with_dav1d = true;
        let (device, line) = applied(&switches, json!({}));
        assert!(has_4k_av1(&device));
        let expected = "player: av1 claim=2160p60 40 Mbps (debug av1-claim 2160-dav1d)";
        assert_eq!(line.as_deref(), Some(expected));
    }

    #[test]
    fn a_smaller_claim_and_a_library_that_cant_be_used_are_named() {
        let switches = ClaimSwitches {
            av1_max_height: 1080,
            ..ClaimSwitches::default()
        };
        let (device, line) = applied(&switches, json!({}));
        assert!(!has_4k_av1(&device));
        let expected = "player: av1 claim=1080p60 (dav1d; debug av1-claim 1080)";
        assert_eq!(line.as_deref(), Some(expected));

        let none = Overrides::default();
        let line = switches.apply(&mut claims(false), &none, None, false, Some("no library"));
        let expected = "player: av1 claim=1080p60 (dav1d; no library)";
        assert_eq!(line.as_deref(), Some(expected));
    }

    #[test]
    fn a_pretended_hdr_display_is_one_with_exact_evidence() {
        let switches = ClaimSwitches {
            pretends_hdr: true,
            ..ClaimSwitches::default()
        };
        let (device, _) = applied(&switches, json!({}));
        assert_eq!(device["hdr"]["hdr10"], true);
        assert_eq!(device["hdr"]["hlg"], false);
        assert_eq!(device["display_hdr_evidence"], "exact");
    }

    #[test]
    fn without_ffmpeg_nothing_is_claimed_that_needs_it() {
        let switches = ClaimSwitches {
            is_ffmpeg_off: true,
            ..ClaimSwitches::default()
        };
        let (device, line) = applied(&switches, json!({}));
        assert_eq!(line, None);
        for lost in [
            "original_dolby_vision8_base_layer_supported",
            "original_dolby_vision7_base_layer_supported",
            "original_dynamic_range_mapping_supported",
            "progressive_supported",
            "hls_ffmpeg_supported",
        ] {
            assert_eq!(device[lost], false, "{lost}");
        }
        assert_eq!(device["original_http_supported"], true);
        let entries = device["video_decode"].as_array().unwrap();
        assert!(entries.iter().all(|entry| entry["hardware"] == true));
        let has = |list: &str, name: &str| device[list].as_array().unwrap().contains(&json!(name));
        assert!(has("containers", "mkv") && !has("containers", "avi"));
        assert!(!has("audio_decode_codecs", "truehd") && !has("video_codecs", "av1"));
    }

    #[test]
    fn a_comparison_without_the_stage_promises_no_mapping() {
        let maps = |overrides: Value| {
            let (device, _) = applied(&ClaimSwitches::default(), overrides);
            (
                device["original_dynamic_range_mapping_supported"] == true,
                device["original_dolby_vision7_base_layer_supported"] == true,
            )
        };
        let as_before = json!(claims(true).capabilities);
        let base_layer = as_before["original_dolby_vision7_base_layer_supported"] == true;
        assert_eq!(maps(json!({})), (true, base_layer));
        assert_eq!(maps(json!({ "decoder": "auto" })), (true, base_layer));
        assert_eq!(maps(json!({ "decoder": "system" })), (false, false));
        assert_eq!(maps(json!({ "decoder": "software" })), (false, false));
        assert_eq!(maps(json!({ "tone_map": "off" })), (false, base_layer));
        assert_eq!(maps(json!({ "tone_map": "hable" })), (true, false));
        assert_eq!(maps(json!({ "tone_map": "bt2390" })), (true, false));
        assert_eq!(maps(json!({ "hdr": false })), (true, false));
    }

    #[test]
    fn without_rav1gs_display_pass_the_server_maps_av1() {
        let switches = ClaimSwitches {
            has_display_output: false,
            ..ClaimSwitches::default()
        };
        let (device, _) = applied(&switches, json!({}));
        assert_eq!(device["av1_dynamic_range_mapping_supported"], false);
        assert_eq!(device["original_dynamic_range_mapping_supported"], true);
    }
}
