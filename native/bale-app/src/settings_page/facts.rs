//! What Settings knows as it draws: the server's settings, what this Xbox keeps, and what became of the viewer's last steps.

use bale_core::connection_settings::{
    ConnectionSettingsViewDto, ConnectionSpeedNoticeDto, ConnectionSpeedNoticeKind, build,
};
use bale_core::subtitle_appearance::Appearance;
use bale_core::viewer_settings::{
    AskMode, KnownSettings, NextEpisodeMode, PlaybackSettings, Setting,
};

use super::choices::mode_name;
use super::subtitle_look::with_xbox_captions;
use crate::host::{OnThisXbox, SpeedNotice};

/// .NET's ticks, which the connection's times are in: 100 ns since the year 1.
const TICKS_PER_SECOND: i64 = 10_000_000;
const UNIX_EPOCH_TICKS: i64 = 621_355_968_000_000_000;

pub struct Facts {
    pub known: KnownSettings,
    pub xbox: OnThisXbox,
    pub shows_audiobooks: bool,
    pub errors: Errors,
    pub speed: Speed,
    /// Unix seconds.
    pub now: i64,
}

/// What couldn't be kept, in the words the page shows under the rows.
#[derive(Default)]
pub struct Errors {
    pub playback: Option<String>,
    pub audio: Option<String>,
    pub subtitles: Option<String>,
    /// Of the profile at launch as well.
    pub appearance: Option<String>,
}

/// The last speed test and the last reset of the learned limit.
#[derive(Default)]
pub struct Speed {
    pub notice: Option<ConnectionSpeedNoticeDto>,
    pub reset: Reset,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Reset {
    #[default]
    None,
    Done,
    Failed,
}

impl Facts {
    /// The countdown of a server that is busy starts now.
    pub fn set_notice(&mut self, notice: Option<SpeedNotice>) {
        self.speed.notice = notice.map(|notice| ConnectionSpeedNoticeDto {
            kind: notice.kind,
            retry_until_ticks: notice
                .retry_after_ms
                .filter(|_| notice.kind == ConnectionSpeedNoticeKind::TryAgain)
                .map(|wait| self.ticks() + wait * (TICKS_PER_SECOND / 1000)),
        });
    }

    fn ticks(&self) -> i64 {
        self.now * TICKS_PER_SECOND + UNIX_EPOCH_TICKS
    }

    /// Before the first read the mode this Xbox remembers counts. It is known only on a server that has the setting.
    pub fn buffering_quality(&self) -> Setting<AskMode> {
        let playback = &self.known.playback;
        let own = playback.buffering_quality_mode.clone();
        match self.xbox.buffering_quality_mode {
            Some(value) if !playback.was_read && !own.known => Setting {
                value,
                known: true,
                ..own
            },
            _ => own,
        }
    }

    pub fn connection(&self) -> ConnectionSettingsViewDto {
        let mode = self.buffering_quality();
        let connection = &self.xbox.connection;
        build(
            mode.known,
            mode_name(mode.value),
            connection.state.as_ref(),
            connection.offered,
            connection.metered,
            connection.is_testing,
            self.speed.notice.as_ref(),
            self.ticks(),
        )
    }

    /// The look subtitles have when they play.
    pub fn shown_look(&self) -> Appearance {
        let look = &self.known.subtitles.appearance.value;
        match &self.xbox.xbox_captions {
            Some(captions) if self.xbox.uses_xbox_captions => with_xbox_captions(captions, look),
            _ => look.clone(),
        }
    }

    /// The profile's name, else the account's.
    pub fn viewer_name(&self) -> &str {
        let names = [
            &self.xbox.profile_name,
            &self.xbox.username,
            &self.xbox.saved_username,
        ];
        let mut names = names.into_iter().filter_map(|name| name.as_deref());
        names.find(|name| !name.trim().is_empty()).unwrap_or("Silo")
    }
}

/// The one choice behind two settings of the server, and whether this Xbox has a value of its own for either.
pub fn next_episode(playback: &PlaybackSettings) -> (NextEpisodeMode, bool) {
    let mode = if !playback.next_up_enabled.value {
        NextEpisodeMode::Off
    } else if playback.auto_play_next.value {
        NextEpisodeMode::AutoPlay
    } else {
        NextEpisodeMode::Ask
    };
    let is_own =
        playback.auto_play_next.device_override || playback.next_up_enabled.device_override;
    (mode, is_own)
}
