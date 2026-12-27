//! The viewer's settings that decide the tracks nobody picked.

use super::{AudioCapabilities, AutoTracks};
use crate::account_calls::profiles;
use crate::api::{Api, ApiError};
use crate::dotnet::is_blank;
use crate::formatting::auto_subtitle::AutoContext;
use crate::page_calls::{profile_of, unless_ended};
use crate::settings_calls;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AutoSettings {
    /// None: no preference.
    pub audio_language: Option<String>,
    /// None: they can't be read.
    pub subtitles: Option<AutoContext>,
}

impl AutoSettings {
    /// The audio language, for a file whose track the server didn't choose, and the subtitle settings, both as the server
    /// resolves them, else the profile's own fields. Without the one or the other the rest still counts.
    ///
    /// `audio_language`: what is known of the setting, empty for no preference; None: it was never read.
    pub fn read(api: Api, audio_language: Option<&str>) -> Result<Self, ApiError> {
        let Some(id) = profile_of(api) else {
            return Ok(Self::default());
        };
        let (subtitles, profiles) = std::thread::scope(|scope| {
            let profiles = scope.spawn(|| profiles::list(api));
            let subtitles = settings_calls::subtitles(api);
            let profiles = profiles.join();
            let profiles = profiles.unwrap_or_else(|panic| std::panic::resume_unwind(panic));
            (subtitles, profiles)
        });
        let (subtitles, profiles) = (unless_ended(subtitles)?, unless_ended(profiles)?);
        let mut profiles = profiles.into_iter().flat_map(|answer| answer.profiles);
        let profile = profiles.find(|profile| profile.id.as_ref() == Some(&id));
        let own_language = || profile.as_ref()?.language.as_deref();
        let language = audio_language.or_else(own_language);
        Ok(Self {
            audio_language: spoken(language),
            // TvItemDetailViewModel.kt loadSubtitlePreferences.
            subtitles: match (subtitles, &profile) {
                (Some(settings), _) => Some(AutoContext {
                    // No preference is None there: the preview reads "" as "no subtitles".
                    preferred_language: Some(settings.language).filter(|tag| !tag.is_empty()),
                    mode: Some(settings.mode.to_owned()),
                    show_forced: settings.show_forced,
                    ..AutoContext::default()
                }),
                (None, Some(profile)) => Some(AutoContext {
                    preferred_language: profile.subtitle_language.clone(),
                    mode: profile.subtitle_mode.clone(),
                    show_forced: profile.show_forced_subtitles.unwrap_or(true),
                    ..AutoContext::default()
                }),
                (None, None) => None,
            },
        })
    }

    /// When nothing can be read.
    pub fn unread(audio_language: Option<&str>) -> Self {
        Self {
            audio_language: spoken(audio_language),
            subtitles: None,
        }
    }

    /// `audio`: what this console plays.
    pub fn on(self, audio: AudioCapabilities) -> AutoTracks {
        AutoTracks {
            audio_language: self.audio_language,
            subtitles: self.subtitles,
            audio,
        }
    }
}

fn spoken(language: Option<&str>) -> Option<String> {
    let language = language.filter(|language| !is_blank(Some(language)))?;
    Some(language.trim().to_owned())
}

#[cfg(test)]
mod tests;
