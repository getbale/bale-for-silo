//! Against what the C# code answered (`PlaybackClaims.cs`, `DisplayHdrOutput.cs`), recorded from a run of it: every
//! combination of four consoles, four displays and seven switches, and what a start then told the server.

use serde_json::{Value, json};

use super::*;
use crate::display::hdr_of;

fn recorded() -> Value {
    let text = include_str!("../../../tests/fixtures/console-claims.json");
    serde_json::from_str(text).unwrap()
}

/// Every number as a double: C# wrote a whole frame rate as `60`, which is `60.0` here and the same to whoever reads it.
fn numbers(value: impl Serialize) -> Value {
    match json!(value) {
        Value::Number(number) => json!(number.as_f64()),
        Value::Array(list) => list.into_iter().map(numbers).collect(),
        Value::Object(map) => map
            .into_iter()
            .map(|(key, value)| (key, numbers(value)))
            .collect(),
        other => other,
    }
}

struct Case<'a> {
    recorded: &'a Value,
    hardware: Option<Limits>,
    modes: Option<Vec<DisplayMode>>,
    bits: u64,
}

impl<'a> Case<'a> {
    fn new(recorded: &'a Value, decoders: &str, display: &str, bits: u64) -> Self {
        let read = |value: &Value| value.clone();
        Self {
            recorded,
            hardware: serde_json::from_value(read(&recorded["decoders"][decoders])).unwrap(),
            modes: serde_json::from_value(read(&recorded["displays"][display])).unwrap(),
            bits,
        }
    }

    fn is(&self, bit: u32) -> bool {
        self.bits & 1 << bit != 0
    }

    fn decoders(&self) -> Decoders<'_> {
        Decoders {
            hardware: self.hardware.as_ref(),
            rav1g: self.is(1),
            software_video: self.is(2),
        }
    }

    fn claims(&self) -> (ClaimsOfConsole, String) {
        let stage = Stage {
            is_available: self.is(3),
            // The C# code asked for this only of a stage that is there.
            scales_sdr: self.is(4),
            takes_software_frames: crate::tone_map::software_stage_wrapper_supported(
                if self.is(5) {
                    "2.1.0-bale.80"
                } else {
                    "2.1.0-bale.79"
                },
            ),
        };
        let asked = Asked {
            rav1g: self.is(0),
            hardware_only_above_1080p: self.is(6),
        };
        let (display, line) = hdr_of(self.modes.as_deref());
        (claims_of(self.decoders(), stage, display, asked), line)
    }

    fn start(&self, display: &str) -> String {
        let (claims, _) = self.claims();
        let identity = json!({
            "device_id": "0123456789abcdef0123456789abcdef", "device_name": "Den", "platform": "xbox",
            "client_name": "Bale", "client_version": "0.2.9058", "client_build": "9058",
            "client_channel": "sideload", "client_family": "tv", "device_model": "Xbox Series X",
        });
        let input = json!({
            "file_id": "file", "profile_id": "profile", "attempt_id": "attempt",
            "selection": { "file_id": null, "audio_index": null, "subtitle_index": null, "edition_id": null },
            "device": claims.capabilities, "identity": identity, "manages_dynamic_range": display == "sdr",
        });
        crate::player_session::body_probe::outcome("start_body", &input)
            .unwrap()
            .get()
            .to_owned()
    }

    /// `ConsoleEvidence`'s JSON as the C# code had it, put together of its parts.
    fn expected(&self, case: &Value) -> Value {
        let part =
            |list: &str, at: usize| &self.recorded[list][case[at].as_u64().unwrap() as usize];
        let mut claims = self.recorded["base"].clone();
        claims["video_codecs"] = part("codecs", 3).clone();
        claims["video_decode"] = part("decode", 4).clone();
        claims["hdr"] = json!({ "hdr10": case[5], "hdr10_plus": false, "hlg": false, "dolby_vision_profiles": [] });
        claims["display_hdr_evidence"] = case[6].clone();
        claims["original_dynamic_range_mapping_supported"] = case[7].clone();
        claims["av1_dynamic_range_mapping_supported"] = case[8].clone();
        claims["software_dynamic_range_mapping_supported"] = case[9].clone();
        claims
    }
}

#[test]
fn every_console_claims_what_it_always_did() {
    let recorded = recorded();
    let cases = recorded["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 2048);
    for recorded_case in cases {
        let text = |at: usize| recorded_case[at].as_str().unwrap();
        let case = Case::new(
            &recorded,
            text(0),
            text(1),
            recorded_case[2].as_u64().unwrap(),
        );
        let (claims, line) = case.claims();
        let place = format!("{} {} {:07b}", text(0), text(1), case.bits);
        assert_eq!(
            numbers(&claims.capabilities),
            numbers(case.expected(recorded_case)),
            "{place}"
        );
        assert_eq!(claims.software_video, case.is(2), "{place}");
        assert_eq!(json!(claims.rav1g), recorded_case[10], "{place}");
        let log = &recorded["logs"][recorded_case[13].as_u64().unwrap() as usize];
        assert_eq!(&json!([line]), log, "{place}");

        let found = version_match(case.decoders(), case.is(6), case.modes.as_deref());
        let expected = recorded_case[11].as_i64().map(|height| {
            let decode = &recorded["decode"][recorded_case[12].as_u64().unwrap() as usize];
            json!({ "display_max_height": height, "video_decode": decode })
        });
        assert_eq!(numbers(&found), numbers(&expected), "{place}");
        // The pages read of it what they read of the C# code's JSON.
        let read: Option<DisplayMatch> = serde_json::from_value(json!(expected)).unwrap();
        assert_eq!(found.map(|found| found.for_pages()), read, "{place}");
    }
}

#[test]
fn a_series_x_tells_the_server_the_same_to_the_letter() {
    let recorded = recorded();
    for display in ["sdr", "hdr"] {
        let case = Case::new(&recorded, "series_x", display, 0b011_1111);
        assert_eq!(
            case.start(display),
            recorded["starts"][display],
            "{display}"
        );
    }
}

#[test]
fn the_log_says_what_auto_goes_by() {
    let recorded = recorded();
    let line = |display, bits| {
        let case = Case::new(&recorded, "series_x", display, bits);
        let found = version_match(case.decoders(), false, case.modes.as_deref());
        VersionMatch::line(found.as_ref())
    };
    let none = "version match: off (no display modes)";
    assert_eq!([line("no_modes", 0), line("unreadable", 0)], [none, none]);
    assert_eq!(line("sdr", 0), "version match: display=1080p claims=5");
    assert_eq!(line("hdr", 0b110), "version match: display=2160p claims=28");
}
