//! What the viewer set on the console that decides how Bale is drawn, and links to other apps. UI thread.

use super::Console;

impl Console {
    /// The colour of Windows' own texts, as ARGB, in high contrast.
    pub fn high_contrast_text(&self) -> Option<u32> {
        self.system.high_contrast_text()
    }

    /// `changed` hears on the UI thread when high contrast goes on or off.
    pub fn follow_high_contrast(&self, changed: impl Fn() + Send + Sync + 'static) {
        if let Err(code) = self.system.watch_high_contrast(Box::new(changed)) {
            self.log(&format!("high contrast isn't followed: 0x{code:08X}"));
        }
    }

    /// Gives a link to the app that opens it. `done` hears later on the UI thread whether one took it; an error is Windows' code.
    /// The link is never for the log.
    pub fn open_link(&self, url: &str, done: impl FnOnce(Result<bool, i32>) + Send + 'static) {
        self.system.open_link(url, Box::new(done));
    }
}
