//! The connected display. It belongs to the view, so all of this is for the UI thread, and it is read anew each time: the TV and
//! its mode can change.

use bale_core::display::{DisplayHdr, hdr_of, mode_text};
use bale_core::tone_map::has_hdr_output;

use super::Console;

/// What a film's way through the console goes by.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DisplayFacts {
    /// Of the mode it is in, in pixels; 0: unknown.
    pub width: i64,
    pub height: i64,
    pub is_sdr: bool,
}

impl Console {
    /// What its modes say of HDR. The log has a line of it each time.
    pub fn display_hdr(&self) -> DisplayHdr {
        let (found, line) = hdr_of(self.system.display_modes().as_deref());
        self.log(&line);
        found
    }

    /// The pixels of the mode it is in. None: it can't be read.
    pub fn display_size(&self) -> Option<(u32, u32)> {
        match self.system.display_mode() {
            Ok(mode) => mode.map(|mode| (mode.width, mode.height)),
            Err(code) => {
                self.log(&format!("display: current mode unavailable (0x{code:08X})"));
                None
            }
        }
    }

    pub fn display_facts(&self) -> DisplayFacts {
        let (width, height) = self.display_size().unwrap_or_default();
        DisplayFacts {
            width: width.into(),
            height: height.into(),
            is_sdr: !has_hdr_output(&self.display_hdr().hdr),
        }
    }

    pub fn display_bits_per_pixel(&self) -> Option<u16> {
        let mode = self.system.display_mode().ok()??;
        mode.bits_per_pixel
    }

    /// The mode it is in, for the viewer.
    pub fn display_mode_text(&self) -> String {
        let Ok(Some(mode)) = self.system.display_mode() else {
            return "unavailable".to_owned();
        };
        let is_hdr = self.system.is_display_hdr();
        mode_text(mode.width, mode.height, mode.refresh_rate, is_hdr)
    }
}
