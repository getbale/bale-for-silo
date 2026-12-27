//! For the debug server and the tests: what draws and how it does, and subtitles by hand.

use super::captions::{SEEN_708, SEEN_DATA, channel_names};
use super::layer::{Captions, DrawingLayer, Overlay};
use super::overlay::UNAVAILABLE;
use super::{Moment, PlayerSubtitles};
use crate::dotnet::format_fixed;

/// No film plays (ERROR_INVALID_STATE).
pub const NOT_READY: i32 = 0x8007_139F_u32 as i32;

/// Up to three decimals, without zeros at the end.
fn short(value: f64) -> String {
    let text = format_fixed(value, 3);
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

fn seen_words(seen: u32) -> String {
    let mut words = channel_names(seen);
    for (bit, word) in [(SEEN_DATA, "data"), (SEEN_708, "708")] {
        if seen & bit != 0 {
            words.push(word.to_owned());
        }
    }
    if words.is_empty() {
        "none".to_owned()
    } else {
        words.join(",")
    }
}

impl<L: DrawingLayer> PlayerSubtitles<L> {
    /// Draws a text given by hand instead of the plan's subtitle. Answers the layer's result.
    pub fn load_by_hand(
        &mut self,
        format: u32,
        text: &[u8],
        fonts: &[(&str, &[u8])],
        moment: &Moment,
    ) -> i32 {
        if !self.plays(moment) {
            return NOT_READY;
        }
        let Some(overlay) = self.ensure_overlay() else {
            return UNAVAILABLE;
        };
        for (name, data) in fonts {
            overlay.call(|overlay| overlay.add_font(name, data));
        }
        let result = overlay.call(|overlay| overlay.load_text(format, text, &self.style));
        if result >= 0 {
            self.show_from(0.0, moment);
        }
        result
    }

    pub fn overlay_report(&self) -> String {
        let Some(overlay) = &self.overlay else {
            return "State: not created\n".to_owned();
        };
        let Some(stats) = overlay.ask(Overlay::stats).flatten() else {
            return "State: stats unavailable\n".to_owned();
        };
        let state = if stats.events == 0 { "empty" } else { "loaded" };
        let milliseconds = |us: u32| short(f64::from(us) / 1000.0);
        format!(
            "State: {state}\nEvents: {}\nPresents: {}\nRenders: {}\nLast render ms: {}\nMax render ms: {}\nImages: {}\n\
             Size: {}x{}\n",
            stats.events,
            stats.presents,
            stats.renders,
            milliseconds(stats.last_render_us),
            milliseconds(stats.max_render_us),
            stats.images,
            stats.width,
            stats.height
        )
    }

    /// `route`: how the film plays, in the player's words. None without a mount.
    pub fn captions_report(&self, route: Option<&str>) -> String {
        let state = self.captions.state;
        let offered = match channel_names(state.found) {
            names if names.is_empty() => "no".to_owned(),
            names => names.join(","),
        };
        let picked = match state.is_selected {
            true => format!("cc{}", state.channel),
            false => "no".to_owned(),
        };
        let decoder = match (route, self.decoder()) {
            (None, _) => "decoder=none (no mount)".to_owned(),
            (Some(route), None) => format!("decoder=none ({route})"),
            (_, Some(decoder)) => match decoder.captions.stats() {
                None => "decoder=unavailable".to_owned(),
                Some(stats) => format!(
                    "attached={} channel=cc{} token={} seen={} packets={} captioned={} pairs={} cues={} late={} depth={} \
                     flushes={} origin={}s",
                    if decoder.is_attached { "yes" } else { "no" },
                    state.channel,
                    decoder.token,
                    seen_words(stats.seen),
                    stats.packets,
                    stats.caption_packets,
                    stats.pairs,
                    stats.cues,
                    stats.late,
                    stats.depth,
                    stats.flushes,
                    short(self.origin)
                ),
            },
        };
        format!("offered={offered} picked={picked} {decoder}")
    }
}
