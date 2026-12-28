//! The console's own caption settings (Settings › Accessibility › Closed captions).

use bale_core::system_captions::SystemCaptions;

use super::Console;

impl Console {
    /// Read again each time: the viewer can change them while Bale is open. None: they can't be read.
    pub fn caption_style(&self) -> Option<SystemCaptions> {
        let read = self.system.captions();
        let read = read.inspect_err(|code| {
            self.log(&format!("System captions: read FAILS (0x{code:08X})"));
        });
        read.ok().map(SystemCaptions::from)
    }
}
