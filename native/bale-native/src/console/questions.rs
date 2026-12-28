//! What the player's page and the debug server ask, as JSON: the question is `{"ask": name, ...}`, the answers are those of
//! tests/data/console.json, which the .NET tests hold the C# code to (ConsoleFactsTests).

use bale_core::evidence::Asked;
use serde_json::{Value, json};

use super::Console;

/// Neither Windows' code nor the question is known.
const E_INVALIDARG: i32 = 0x8007_0057_u32 as i32;

impl Console {
    /// What has to do with the display is for the UI thread. Err: an HRESULT.
    pub fn answer(&'static self, question: &Value) -> Result<Value, i32> {
        let is = |name: &str| question[name].as_bool().unwrap_or_default();
        Ok(match question["ask"].as_str().ok_or(E_INVALIDARG)? {
            "claims" => json!(self.claims(Asked {
                rav1g: is("rav1g"),
                hardware_only_above_1080p: is("hardware_only_above_1080p"),
            })),
            "decoders" => json!(self.hardware()),
            "software_video" => json!(self.software_video()),
            "rav1g" => json!({
                "is_present": self.has_rav1g(),
                "is_usable": self.is_rav1g_usable(),
                "detail": self.rav1g_detail(),
            }),
            "stage" => json!(self.stage()),
            "caption_style" => json!(self.caption_style()),
            "sound_output" => json!(self.sound_output()),
            "identity" => json!(self.identity()?),
            "display_hdr" => json!(self.display_hdr()),
            "display_size" => json!(self.display_size().map(|(width, height)| json!({
                "width": width, "height": height,
            }))),
            "display_bits_per_pixel" => json!(self.display_bits_per_pixel()),
            "display_mode_text" => json!(self.display_mode_text()),
            #[cfg(feature = "debug-probes")]
            "decoders_text" => json!(self.decoders_text()),
            #[cfg(any(test, feature = "debug-probes"))]
            "is_rav1g_warm" => json!(self.is_rav1g_warm()),
            #[cfg(any(test, feature = "debug-probes"))]
            "warm_rav1g" => {
                self.warm_rav1g_now();
                Value::Null
            }
            _ => return Err(E_INVALIDARG),
        })
    }
}
