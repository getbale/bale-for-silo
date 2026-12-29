//! The overlay that everything is drawn on: made when a track needs it, laid out over the video, told the film's clock,
//! cleared for the next track, and gone with the player's media.

use super::clock::{milliseconds, usable_rate};
use super::layer::{Cover, DrawingLayer, Overlay, Shared};
use super::layout::{Layout, Panel};
use super::{Moment, PlayerSubtitles};

/// The log's result for an overlay that can't be made (E_FAIL).
pub(super) const UNAVAILABLE: i32 = 0x8000_4005_u32 as i32;

pub(super) const UNCOVERED: Cover = Cover {
    reach: 0.0,
    rise: 0.0,
};

/// The controls' title, bar and buttons. Lines there rise clear of them, by the reach less the lines' own distance to the
/// bottom, about 5% of 540.
const CONTROLS: Cover = Cover {
    reach: 216.0,
    rise: 190.0,
};

impl<L: DrawingLayer> PlayerSubtitles<L> {
    /// The player's panel or the video in it has another size.
    pub fn set_layout(&mut self, panel: Panel) {
        self.panel = panel;
        self.lay_out();
    }

    pub(super) fn lay_out(&self) {
        if let Some(overlay) = &self.overlay {
            overlay.call(|overlay| overlay.set_layout(&Layout::of(&self.panel)));
        }
    }

    /// The controls came up or went. The lines get there within this time.
    pub fn set_covered(&mut self, is_covered: bool, milliseconds: u32) {
        self.cover = if is_covered { CONTROLS } else { UNCOVERED };
        if let Some(overlay) = &self.overlay {
            overlay.call(|overlay| overlay.set_cover(self.cover, milliseconds));
        }
    }

    /// None when the console can't draw subtitles.
    pub(super) fn ensure_overlay(&mut self) -> Option<Shared<L::Overlay>> {
        if self.overlay.is_none() {
            let overlay = self.layer.overlay(&Layout::of(&self.panel))?;
            self.last_number += 1;
            self.overlay = Some(Shared::new(self.last_number, overlay));
            self.clock.reset();
            // The controls may be up already.
            self.set_covered(self.cover != UNCOVERED, 0);
        }
        self.overlay.clone()
    }

    /// The player's tick, and whenever the film plays, pauses, changes its rate or has jumped. `force`: the layer has to
    /// hear it even if it could have worked it out. Whether other closed captions can be picked now.
    pub fn clock(&mut self, moment: &Moment, force: bool) -> bool {
        self.stop_waiting_for_style(moment);
        self.try_text_again(moment);
        let has_found = !force && self.look_for_captions(moment);
        self.push_clock(moment, force);
        has_found
    }

    pub(super) fn push_clock(&mut self, moment: &Moment, force: bool) {
        let Some(overlay) = self.overlay.clone() else {
            return;
        };
        // The end of the seek is told by force.
        if moment.is_seeking && !force {
            return;
        }
        self.refresh_windows(moment);
        let (is_playing, rate) = (moment.is_playing, usable_rate(moment.rate));
        if (self.clock).is_due(is_playing, rate, moment.now_ms, force) {
            let position = milliseconds(moment.position - self.origin);
            overlay.call(|overlay| overlay.set_clock(position, rate, is_playing));
        }
    }

    /// A new track is up: it is laid out and told the time at once.
    pub(super) fn show_from(&mut self, origin: f64, moment: &Moment) {
        self.origin = origin;
        self.lay_out();
        self.push_clock(moment, true);
    }

    /// Takes the track off the screen, for another mount or another track. The overlay stays.
    pub fn clear(&mut self) {
        self.retire_loads();
        if let Some(overlay) = &self.overlay {
            // Clearing it doesn't end the pictures of the film's own stream.
            overlay.call(|overlay| overlay.bind_pictures(0));
            overlay.call(|overlay| overlay.clear());
        }
    }

    /// The overlay's thread and device go with the player's media. `keeps_file`: the film comes back, and its text is not
    /// fetched again.
    pub fn drop_layer(&mut self, keeps_file: bool) {
        self.retire_loads();
        self.texts.fonts_added = None;
        if let Some(overlay) = self.overlay.take() {
            self.clock.reset();
            overlay.call(|overlay| overlay.bind_pictures(0));
            overlay.destroy();
        }
        if !keeps_file {
            self.texts.kept = None;
        }
    }

    /// Whatever is still on its way must not come to the screen.
    fn retire_loads(&mut self) {
        self.generation += 1;
        self.stop_loads();
        self.origin = 0.0;
    }

    pub(super) fn stop_loads(&mut self) {
        self.texts.stop();
        self.windows = None;
        self.loads.waiting.clear();
    }
}
