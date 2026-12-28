//! What this console decodes: its video hardware (bale_gpu.dll asks it), and whether its processor is up to software video.

use bale_core::hardware::Limits;
use bale_core::software_decode::software_video_supported;

use super::Console;

impl Console {
    /// Whether the app may claim video that FFmpeg and rav1g decode. The log says so the first time.
    pub fn software_video(&self) -> bool {
        *self.software_video.get_or_init(|| {
            // Either answer is enough, so that a quirk of one of them doesn't cost a Series console its AV1.
            let avx2 = self.system.avx2();
            let form = self.system.device_form();
            let is_supported = software_video_supported(avx2.contains(&true), form.as_deref());
            let word = |is: bool| if is { "yes" } else { "no" };
            self.log(&format!(
                "software video: form={} avx2={}/{} supported={}",
                form.as_deref().unwrap_or("unknown"),
                word(avx2[0]),
                word(avx2[1]),
                if is_supported { "True" } else { "False" }
            ));
            is_supported
        })
    }

    pub(super) fn begin_decoders(&'static self) {
        let find = || {
            let (limits, lines) = self.system.decoders(None).limits();
            for line in lines {
                self.log(&line);
            }
            limits
        };
        self.decoders.begin(find, || {
            self.log("decode probe: failed; using the 1080p baseline claims");
            None
        });
    }

    /// What the hardware's decoders take. None: it isn't known, or the claims are the fixed 1080p baseline.
    pub(super) fn hardware(&self) -> Option<&Limits> {
        self.decoders.known()?.as_ref()
    }

    /// Asks the hardware anew, for the debug server's `caps gpu`.
    #[cfg(feature = "debug-probes")]
    pub fn decoders_text(&self) -> String {
        let trace = |stage, value| {
            if let Some(step) = bale_core::hardware::step_name(stage, value) {
                self.log(&format!("Debug caps: gpu {step}"));
            }
        };
        self.system.decoders(Some(&trace)).text()
    }
}
