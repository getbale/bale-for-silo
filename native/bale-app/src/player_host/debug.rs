//! What the debug server has set for the player. C# keeps the switches; an attempt reads them all once, as it begins.

use bale_core::evidence::debug::ClaimSwitches;
use bale_core::film_opening::Overrides;
use serde::Deserialize;

use crate::player_flow::debug::Switches;

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub start_budget_ms: Option<i64>,
    pub seek_watchdog_ms: Option<i64>,
    /// `display-match`
    pub matches_frame_rate: bool,
    /// `ffmpeg direct`: FFmpeg reads every film.
    pub forces_ffmpeg: bool,
    /// `delivery`; none is "auto".
    pub delivery: Option<String>,
    pub claims: ClaimSwitches,
    /// `ffmpeg-tune` and what holds for the next film.
    pub overrides: Overrides,
    pub tuning: Tuning,
    /// `network-limits off`
    pub ignores_limits: bool,
    /// `packet-source on`
    pub wants_packets: bool,
}

/// What a film is told beside the [`Overrides`] that went into its opening.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Tuning {
    pub keeps_dolby_open: bool,
    pub frame_log: bool,
    /// The overrides in words.
    pub decoder: String,
    pub tone_map: String,
    pub color_info: String,
    /// How many blocks Bale's older reader fetches ahead. None: the one that ships reads.
    pub older_reader: Option<u32>,
}

impl Settings {
    pub fn is_ffmpeg_on(&self) -> bool {
        !self.claims.is_ffmpeg_off
    }

    /// What the flows go by.
    pub fn switches(&self) -> Switches {
        let release = Switches::default();
        Switches {
            start_budget_ms: self.start_budget_ms.unwrap_or(release.start_budget_ms),
            seek_watchdog_ms: self.seek_watchdog_ms.unwrap_or(release.seek_watchdog_ms),
            pretends_hdr: self.claims.pretends_hdr,
            matches_frame_rate: self.matches_frame_rate,
            opens_near: self.overrides.opens_near(),
        }
    }

    /// Those switches that hold for the next film, whenever its attempt began.
    pub fn take_for_next_film(&mut self, now: &Self) {
        let now = &now.overrides;
        let overrides = &mut self.overrides;
        overrides.rav1g.clone_from(&now.rav1g);
        overrides.tone_map_words.clone_from(&now.tone_map_words);
        overrides.stage_output = now.stage_output;
        overrides.output_depth = now.output_depth;
        overrides.engine_target.clone_from(&now.engine_target);
    }
}
