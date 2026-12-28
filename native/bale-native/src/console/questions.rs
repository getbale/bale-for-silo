//! What C# asks for the debug server. As JSON: the question is `{"ask": name, ...}`, the
//! answers are those of tests/data/console.json, which the .NET tests hold the C# code to (ConsoleFactsTests).

use serde_json::{Value, json};

use super::Console;

/// Neither Windows' code nor the question is known.
const E_INVALIDARG: i32 = 0x8007_0057_u32 as i32;

impl Console {
    /// What has to do with the display is for the UI thread. Err: an HRESULT.
    pub fn answer(&'static self, question: &Value) -> Result<Value, i32> {
        Ok(match question["ask"].as_str().ok_or(E_INVALIDARG)? {
            "software_video" => json!(self.software_video()),
            "display_hdr" => json!(self.display_hdr()),
            "display_mode_text" => json!(self.display_mode_text()),
            #[cfg(feature = "debug-probes")]
            "decoders_text" => json!(self.decoders_text()),
            #[cfg(any(test, feature = "debug-probes"))]
            "is_rav1g_warm" => json!(self.is_rav1g_warm()),
            _ => return Err(E_INVALIDARG),
        })
    }
}
