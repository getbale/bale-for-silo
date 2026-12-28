//! What Settings shows and this Xbox keeps or finds out itself, not the server.

use bale_core::connection_settings::ConnectionStateInput;
pub use bale_core::connection_speed::Notice as SpeedNotice;
use bale_core::system_captions::{CaptionEdge, SystemCaptions, SystemFont};
use bale_core::viewer_settings::AskMode;

/// For the page that shows it, as it goes on screen.
#[derive(Clone, Debug, Default)]
pub struct OnThisXbox {
    /// The server's own name, or that of its address.
    pub server_name: String,
    pub server_address: String,
    pub app_version: String,
    pub profile_name: Option<String>,
    /// The account's name as the server last gave it, and as it was saved.
    pub username: Option<String>,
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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DecodingMode {
    #[default]
    On,
    Above1080p,
}

/// What is known of the connection to the server.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Connection {
    /// None: not read yet.
    pub state: Option<ConnectionStateInput>,
    /// The server measures the speed.
    pub offered: bool,
    pub metered: bool,
    /// The viewer's test is running.
    pub is_testing: bool,
}

/// The console's own caption settings (Accessibility › Closed captions). None: the system leaves it to the app.
#[derive(Clone, Debug, Default, PartialEq)]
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaptionFont {
    SansSerif,
    Serif,
    Monospace,
}

impl From<SystemCaptions> for CaptionStyle {
    fn from(system: SystemCaptions) -> Self {
        let font = match system.font {
            SystemFont::MonospacedWithSerifs | SystemFont::MonospacedWithoutSerifs => {
                Some(CaptionFont::Monospace)
            }
            SystemFont::ProportionalWithSerifs => Some(CaptionFont::Serif),
            SystemFont::ProportionalWithoutSerifs => Some(CaptionFont::SansSerif),
            SystemFont::Default
            | SystemFont::Casual
            | SystemFont::Cursive
            | SystemFont::SmallCapitals => None,
        };
        Self {
            font_color: system.font_color,
            font_opacity: system.font_opacity,
            font_scale: system.font_scale,
            font,
            has_outline: system.edge == CaptionEdge::Uniform,
            background_color: system.background_color,
            background_opacity: system.background_opacity,
        }
    }
}

impl DecodingMode {
    /// As it is stored (`bale_core::app_storage::device`).
    pub fn name(self) -> &'static str {
        match self {
            Self::On => "on",
            Self::Above1080p => "above_1080p",
        }
    }
}
