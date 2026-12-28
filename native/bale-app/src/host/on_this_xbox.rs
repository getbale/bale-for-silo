//! What Settings shows and this Xbox keeps itself, or finds out itself: the host has it, not the server.

use bale_core::connection_settings::{ConnectionSpeedNoticeKind, ConnectionStateInput};
use bale_core::viewer_settings::AskMode;
use serde::Deserialize;

/// For the page that shows it, as it goes on screen.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct OnThisXbox {
    /// The server's own name, or that of its address. Not from the host, like the others that the session knows
    /// ([`crate::in_session::household::attach`]).
    #[serde(skip)]
    pub server_name: String,
    #[serde(skip)]
    pub server_address: String,
    pub app_version: String,
    #[serde(skip)]
    pub profile_name: Option<String>,
    /// The account's name as the server last gave it, and as it was saved.
    #[serde(skip)]
    pub username: Option<String>,
    #[serde(skip)]
    pub saved_username: Option<String>,
    /// Bale starts with the last profile.
    pub opens_last_profile: bool,
    pub hardware_decoding: DecodingMode,
    pub sdr_white_nits: i32,
    /// Subtitles are drawn as [`Self::xbox_captions`] has it.
    pub uses_xbox_captions: bool,
    /// None: it can't be read.
    pub xbox_captions: Option<CaptionStyle>,
    /// The mode this profile had the last time the server gave it.
    pub buffering_quality_mode: Option<AskMode>,
    /// The viewer's own accent; None: the server's.
    pub accent: Option<String>,
    /// The server's accent, or Bale's when it has none.
    pub server_accent: String,
    pub connection: Connection,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
pub enum DecodingMode {
    #[default]
    #[serde(rename = "on")]
    On,
    #[serde(rename = "above_1080p")]
    Above1080p,
}

/// What is known of the connection to the server.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Connection {
    /// None: not read yet.
    pub state: Option<ConnectionStateInput>,
    /// The server measures the speed.
    pub offered: bool,
    pub metered: bool,
    /// The viewer's test is running.
    pub is_testing: bool,
}

/// Why a speed test has no result to show.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub struct SpeedNotice {
    pub kind: ConnectionSpeedNoticeKind,
    /// How long the server wants to be left alone.
    pub retry_after_ms: Option<i64>,
}

/// The console's own caption settings (Accessibility › Closed captions). None: the system leaves it to the app.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct CaptionStyle {
    /// #rrggbb.
    pub font_color: Option<String>,
    /// Per cent.
    pub font_opacity: Option<i32>,
    /// 0.5, 1, 1.5 or 2.
    pub font_scale: Option<f64>,
    pub font: Option<CaptionFont>,
    /// The letters have an even outline.
    pub has_outline: bool,
    pub background_color: Option<String>,
    pub background_opacity: Option<i32>,
}

/// The console's fonts for which Bale has one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CaptionFont {
    SansSerif,
    Serif,
    Monospace,
}

impl DecodingMode {
    /// As the host stores it.
    pub fn name(self) -> &'static str {
        match self {
            Self::On => "on",
            Self::Above1080p => "above_1080p",
        }
    }
}
