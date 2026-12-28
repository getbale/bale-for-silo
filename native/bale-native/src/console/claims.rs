//! What this console claims to play. A start tells the server, and Auto picks the file that a start's claims can play on the
//! connected display.

use bale_core::evidence::{
    Asked, ClaimsOfConsole, Decoders, Stage, VersionMatch, claims_of, version_match,
};
use bale_core::formatting::DisplayMatch;
use bale_core::tone_map::software_stage_wrapper_supported;

use super::{Console, lock};

/// What Auto goes by now.
#[derive(Default)]
pub struct Match {
    now: Option<VersionMatch>,
    /// The last line about it in the log, which has one for each change.
    line: Option<String>,
}

impl Console {
    /// The claims of a start have to wait for nothing.
    pub fn is_known(&self, asks_rav1g: bool) -> bool {
        self.decoders.known().is_some()
            && (!asks_rav1g || !self.software_video() || self.rav1g.known().is_some())
    }

    /// Waits until they don't. Not on the UI thread.
    pub fn wait(&'static self, asks_rav1g: bool) {
        self.begin_decoders();
        self.decoders.wait();
        if asks_rav1g && self.software_video() {
            self.begin_rav1g();
            self.rav1g.wait();
        }
    }

    /// The claims of a start, for the display as it is now. UI thread.
    pub fn claims(&self, asked: Asked) -> ClaimsOfConsole {
        let stage = self.stage();
        let display = self.display_hdr();
        let stage = Stage {
            is_available: stage.is_available,
            takes_software_frames: software_stage_wrapper_supported(&self.wrapper),
            scales_sdr: stage.sdr_downscale,
        };
        claims_of(self.known_decoders(), stage, display, asked)
    }

    fn known_decoders(&self) -> Decoders<'_> {
        Decoders {
            hardware: self.hardware(),
            software_video: self.software_video(),
            rav1g: self.is_rav1g_usable(),
        }
    }

    // ---- Auto

    /// Reads anew what Auto goes by: at the app's start, whenever a title's page comes on screen (the TV can have changed), and
    /// when the viewer sets what the hardware decodes. While the decoders aren't known yet, which is only so at the start, it
    /// happens once they are, and `then` runs after it. UI thread.
    pub fn refresh_match(&'static self, then: fn(&Self)) {
        self.begin_decoders();
        self.begin_rav1g();
        if self.is_known(true) {
            self.set_match();
            return;
        }
        self.aside("version match", move || {
            self.wait(true);
            self.system.on_ui_thread(Box::new(move || {
                self.set_match();
                then(self);
            }));
        });
    }

    fn set_match(&self) {
        let modes = self.system.display_modes();
        let is_only_4k = self.system.decodes_only_4k_in_hardware();
        let found = version_match(self.known_decoders(), is_only_4k, modes.as_deref());
        // The player's page has a copy.
        self.system.show_match(found.as_ref());
        let line = VersionMatch::line(found.as_ref());
        let mut kept = lock(&self.found);
        kept.now = found;
        if kept.line.as_ref() != Some(&line) {
            self.log(&line);
            kept.line = Some(line);
        }
    }

    /// What Auto goes by. None: the display can't be read, or isn't yet, and Auto takes the highest version first.
    pub fn display_match(&self) -> Option<DisplayMatch> {
        lock(&self.found).now.as_ref().map(VersionMatch::for_pages)
    }
}
