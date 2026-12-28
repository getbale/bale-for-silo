//! What the debug server has set for the player. C# keeps the switches; an attempt reads them all once, as it begins.

use bale_core::evidence::debug::ClaimSwitches;
use bale_core::film_opening::Overrides;
use bale_core::playback_plan::PlaybackPlan;
use serde::{Deserialize, Serialize};

use crate::player_flow::debug::Switches;
use crate::player_stats::debug_rows::DebugRow;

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
    pub packets: Option<Packets>,
    /// What rav1g said of the last film that it couldn't decode, from the library's own log.
    pub rav1g_trouble: Option<String>,
}

/// What the debug server gives a player to open with, beside the title: a file that plays without a server.
#[derive(Deserialize)]
pub struct FileToPlay {
    /// The version of the title that it is.
    pub file: String,
    pub place: Option<f64>,
    pub plan: PlaybackPlan,
    /// The subtitle stream that is shown.
    #[serde(default)]
    pub subtitle: Option<i32>,
    pub claim: i32,
}

/// What its file turned out to be, beside the title.
#[derive(Deserialize)]
pub struct Probed {
    pub plan: PlaybackPlan,
    pub words: String,
}

/// The library that can read a playlist in Bale's place.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Packets {
    /// Where its functions are. 0: it can't be used.
    pub functions: u64,
    /// Why, for the log.
    pub detail: String,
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

/// The statistics as far as the player knows them, and what the page needs for the rest.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Figures<'a> {
    pub rows: &'a [DebugRow],
    /// 0: none is mounted.
    pub film: u64,
    /// `ffmpeg`, or whose reader plays it: `hls` or `native`.
    pub reader: &'static str,
    pub has_opened: bool,
    pub has_started: bool,
    /// Its streams are known.
    pub has_source: bool,
    pub frame_rate: Option<f64>,
    pub av1: Av1<'a>,
}

/// How the film's AV1 is decoded, if it is AV1.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct Av1<'a> {
    /// The decoder that the debug server's switch names.
    pub switch: &'a str,
    /// The processor or rav1g decodes the film, and it is AV1.
    pub is_software: bool,
    pub is_rav1g: bool,
    /// Why there is no rav1g here.
    pub library: Option<&'a str>,
    /// None: nobody knows yet whether the graphics processor decodes it.
    pub gpu_engine: Option<bool>,
    pub verdict: Option<&'a str>,
    /// A film before this one had to go on without rav1g.
    pub was_withdrawn: bool,
}
