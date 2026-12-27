//! The rows of Settings and their words (ui-pages.md B.2 item 8). The categories and the lines between the rows are in
//! `lines.rs`.

/// In the order of the list on the left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CategoryId {
    Account,
    Playback,
    Audio,
    Subtitles,
    Appearance,
    About,
}

impl CategoryId {
    pub const ALL: [Self; 6] = [
        Self::Account,
        Self::Playback,
        Self::Audio,
        Self::Subtitles,
        Self::Appearance,
        Self::About,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Account => "Account",
            Self::Playback => "Playback",
            Self::Audio => "Audio",
            Self::Subtitles => "Subtitles",
            Self::Appearance => "Appearance",
            Self::About => "About",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowId {
    Server,
    Accounts,
    Profile,
    ProfileLaunch,
    SignOut,

    BufferingQuality,
    LearnedLimit,
    TestSpeed,
    /// In the place of `TestSpeed` on a metered network.
    SpeedTestSkipped,
    HardwareDecoding,
    SdrBrightness,
    NextEpisode,
    NextUpPrompt,
    SkipIntros,
    SkipCredits,

    AudioLanguage,

    SubtitleMode,
    SubtitleLanguage,
    ForcedSubtitles,
    XboxCaptions,
    DeviceOnly,
    FontSize,
    Font,
    Colour,
    Opacity,
    Outline,
    OutlineColour,
    BackgroundStyle,
    BackgroundOpacity,
    BackgroundColour,
    Position,
    ResetLook,

    Accent,
    HomeSections,
    Audiobooks,

    Version,
    Privacy,
    Licences,
}

/// What a row is for: only the first kind has the › after its value.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// It opens a panel, a dialog or a page.
    Opens,
    Toggle,
    Info,
    Action,
    Destructive,
}

impl RowId {
    pub fn label(self) -> &'static str {
        match self {
            Self::Server => "Server name and address",
            Self::Accounts => "Accounts",
            Self::Profile => "Profile",
            Self::ProfileLaunch => "Profile at launch",
            Self::SignOut => "Sign out",
            Self::BufferingQuality => "Buffering quality",
            Self::LearnedLimit => "Reset learned connection speed",
            Self::TestSpeed | Self::SpeedTestSkipped => "Test speed",
            Self::HardwareDecoding => "Hardware decoding",
            Self::SdrBrightness => "SDR brightness",
            Self::NextEpisode => "Next episode",
            Self::NextUpPrompt => "Next up prompt",
            Self::SkipIntros => "Skip intros",
            Self::SkipCredits => "Skip credits",
            Self::AudioLanguage => "Audio language",
            Self::SubtitleMode => "When to show subtitles",
            Self::SubtitleLanguage => "Subtitle language",
            Self::ForcedSubtitles => "Forced subtitles",
            Self::XboxCaptions => "Use Xbox caption settings",
            Self::DeviceOnly => "Keep look on this Xbox only",
            Self::FontSize => "Font size",
            Self::Font => "Font",
            Self::Colour => "Colour",
            Self::Opacity => "Opacity",
            Self::Outline => "Outline",
            Self::OutlineColour => "Outline colour",
            Self::BackgroundStyle => "Background style",
            Self::BackgroundOpacity => "Background opacity",
            Self::BackgroundColour => "Background colour",
            Self::Position => "Position",
            Self::ResetLook => "Reset look",
            Self::Accent => "Accent colour",
            Self::HomeSections => "Home sections",
            Self::Audiobooks => "Show audiobooks",
            Self::Version => "App version",
            Self::Privacy => "Privacy policy",
            Self::Licences => "Licences",
        }
    }

    pub fn kind(self) -> Kind {
        match self {
            Self::Server | Self::SpeedTestSkipped | Self::Version => Kind::Info,
            Self::LearnedLimit | Self::TestSpeed => Kind::Action,
            Self::ForcedSubtitles
            | Self::XboxCaptions
            | Self::DeviceOnly
            | Self::Outline
            | Self::Audiobooks => Kind::Toggle,
            Self::SignOut | Self::ResetLook => Kind::Destructive,
            _ => Kind::Opens,
        }
    }

    /// What the page says about the row with focus. That of `NextEpisode` and `AudioLanguage` depends on the server.
    pub fn description(self) -> &'static str {
        match self {
            Self::Server => "Shows the name and address of the server Bale is connected to.",
            Self::Accounts => "Manage saved accounts and servers, or sign in to another one.",
            Self::Profile => "Switch to another profile on the current account.",
            Self::ProfileLaunch => {
                "Choose whether Bale opens the last profile automatically or asks you to pick one at launch."
            }
            Self::SignOut => {
                "Sign out of this account. It and its settings leave this Xbox; signing out of a server's only account removes the server too."
            }
            Self::BufferingQuality => {
                "Choose when Bale asks the server for a lower quality stream if playback keeps pausing to buffer."
            }
            Self::LearnedLimit => {
                "Clear the connection speed the server learned from past playback so it can learn it again."
            }
            Self::TestSpeed | Self::SpeedTestSkipped => {
                "Measure the connection speed between this Xbox and the server. The result appears below."
            }
            Self::HardwareDecoding => {
                "On uses the usual decoder selection. 4K Only prefers software decoding for supported video at 1080p or below."
            }
            Self::SdrBrightness => {
                "Adjust how bright HDR video looks on an SDR TV. Default uses a reference white of 100 nits."
            }
            Self::NextEpisode => next_episode_description(false),
            Self::NextUpPrompt => {
                "Choose how early the Next up prompt appears near the end of an episode."
            }
            Self::SkipIntros => {
                "Choose whether Bale skips an intro automatically, offers a skip button, or plays it through."
            }
            Self::SkipCredits => "On skips marked credits automatically. Off plays them through.",
            Self::AudioLanguage => audio_language_description(false),
            Self::SubtitleMode => {
                "Choose when to show subtitles. Auto can show them when the audio language differs from your preferred subtitle language."
            }
            Self::SubtitleLanguage => {
                "Prefer subtitles in this language when a matching track is available."
            }
            Self::ForcedSubtitles => {
                "Show tracks marked as forced for foreign-language dialogue or on-screen text when available."
            }
            Self::XboxCaptions => {
                "Use this Xbox’s Closed captions style from Accessibility settings."
            }
            Self::DeviceOnly => {
                "On keeps this subtitle look on this Xbox. Off uses the look saved to your profile."
            }
            Self::FontSize => "Change how large subtitles appear during playback.",
            Self::Font => "Choose the typeface Bale uses for subtitles.",
            Self::Colour => "Choose the colour of the subtitle text.",
            Self::Opacity => {
                "Change how solid the subtitle text looks. Lower values let more of the picture show through."
            }
            Self::Outline => {
                "Draw a border around subtitle letters to make them easier to read against the picture."
            }
            Self::OutlineColour => "Choose the colour of the border around subtitle letters.",
            Self::BackgroundStyle => {
                "Choose whether Bale draws a box, an outline, or no background for subtitles."
            }
            Self::BackgroundOpacity => {
                "Change how solid the subtitle background looks when the Box style is selected."
            }
            Self::BackgroundColour => {
                "Choose the colour behind subtitles when the Box style is selected."
            }
            Self::Position => "Place subtitles at the top, lower third, or bottom of the picture.",
            Self::ResetLook => {
                "Restore the default subtitle look for the current profile or this Xbox, depending on where the look is saved."
            }
            Self::Accent => {
                "Choose the colour that marks selections and progress for this profile on this Xbox. Server follows your server’s colour."
            }
            Self::HomeSections => {
                "Reorder, hide, and add rows on Home. Saved on the server for this profile, on every device."
            }
            Self::Audiobooks => {
                "Show an Audiobooks tab in the top menu when your server has an audiobook library."
            }
            Self::Version => "Shows the version of Bale installed on this Xbox.",
            Self::Privacy => "Open a link to the privacy policy you can read on another device.",
            Self::Licences => {
                "Open a link to Bale’s source code and to the licences for bundled software."
            }
        }
    }
}

/// Off is named only for a server that has it.
pub fn next_episode_description(offers_off: bool) -> &'static str {
    if offers_off {
        "Choose what happens when an episode ends. Auto-play starts the next one after a countdown, Ask waits for you, Off closes the player."
    } else {
        "Choose what happens when an episode ends. Auto-play starts the next one after a countdown, Ask waits for you."
    }
}

/// The original language is named only for a server that has it.
pub fn audio_language_description(offers_original: bool) -> &'static str {
    if offers_original {
        "Play audio in this language when the title has it. Original language plays each title in the language it was made in."
    } else {
        "Play audio in this language when the title has it."
    }
}
