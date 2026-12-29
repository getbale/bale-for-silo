//! What a page on screen wants kept on this Xbox, for the viewer it was opened for. The runtime has one of these for each.

use bale_core::api_session::ApiSession;
use bale_core::app_storage::profile::LibraryBrowse;
use bale_core::app_storage::{StoreError, Stores, device};
use bale_core::artwork_settings::ArtworkSettings;
use bale_core::grid_calls::Filter;
use bale_core::viewer_settings::AskMode;

use super::kept::{Accents, Keeper, ServerAccents};
use crate::host::{Request, Setting, Told};
use crate::navigation::target::{Needs, Target};

/// Where the page is, and where what is kept is.
pub struct Around<'a> {
    pub stores: &'a Stores,
    /// The open login.
    pub session: Option<&'a ApiSession>,
    pub servers: &'a ServerAccents,
    /// The page is for the viewer who is here.
    pub is_current: bool,
    /// The day of a moment as the viewer's region writes it.
    pub short_day: &'a dyn Fn(&str) -> Option<String>,
    /// Never gets a value or a name.
    pub log: &'a dyn Fn(String),
}

/// What is to happen next.
#[derive(Debug, PartialEq)]
pub enum Next {
    /// The request was for somebody else.
    NotMine,
    Nothing,
    Tell(Told),
    /// Subtitles look as the console's captions now, or no longer do. The page gets those first, so that its sample changes
    /// once; then this.
    MatchCaptions {
        is_on: bool,
        told: Told,
    },
    /// The viewer's accent is another one: also for what is on screen. Then tell this.
    Recolour(Told),
}

/// An error: the store refused, and the page hears nothing.
type Done = Result<Next, StoreError>;

#[derive(Default)]
pub struct KeptForPage {
    /// None for a page that is nobody's: whoever is signed in can change under it.
    keeper: Option<Keeper>,
    /// Where this library's sort and filter are.
    library: Option<LibraryBrowse>,
    is_settings: bool,
}

impl KeptForPage {
    /// `session`: the login that is open as the page comes on screen.
    pub fn of(target: &Target, session: Option<&ApiSession>) -> Self {
        let keeper = session.filter(|_| !target.is_nobodys()).map(Keeper::of);
        let library = match (&keeper, target.needs()) {
            (
                Some(keeper),
                Some(Needs::Library {
                    library_id,
                    media_type,
                }),
            ) => Some(keeper.library(&library_id, media_type.as_deref())),
            _ => None,
        };
        Self {
            keeper,
            library,
            is_settings: matches!(target, Target::Settings),
        }
    }

    fn has_viewer(&self) -> bool {
        self.keeper.is_some()
    }

    /// The settings that the page's cards follow, as they are known before it reads them.
    pub fn artwork(&self, session: &ApiSession, stores: &Stores) -> Option<ArtworkSettings> {
        let keeper = self.keeper.as_ref()?;
        let key = keeper.settings_key();
        let whose = keeper.whose(key.as_deref());
        Some(session.memory.artwork.known(stores, whose))
    }

    /// Does what the page asks for, whether or not it is still on screen.
    pub fn does(&self, request: &Request, around: &Around) -> Done {
        match request {
            Request::SaveSetting {
                setting: Setting::CalendarFilter,
                value,
            } => device::set_calendar_filter(around.stores, value.as_deref())?,
            Request::SaveSetting { setting, value } => {
                return self.save_setting(*setting, value.as_deref(), around);
            }
            Request::KeepArtwork { artwork } => self.keep_artwork(*artwork, around),
            Request::SaveFilter { filter } => {
                if let Some(library) = &self.library {
                    save_filter(library, filter, around);
                }
            }
            Request::Preserve { on, filter } => {
                if let Some(library) = &self.library {
                    library.set_kept(around.stores, *on)?;
                    if *on {
                        save_filter(library, filter, around);
                    } else {
                        library.forget_filter(around.stores)?;
                    }
                }
            }
            Request::Day { time } => {
                return Ok(Next::Tell(Told::Day {
                    time: time.clone(),
                    day: (around.short_day)(time),
                }));
            }
            _ => return Ok(Next::NotMine),
        }
        Ok(Next::Nothing)
    }

    fn keep_artwork(&self, read: ArtworkSettings, around: &Around) {
        let (Some(keeper), Some(session)) = (&self.keeper, around.session) else {
            return;
        };
        // Another profile acts now: its own read answers for it.
        if *keeper != Keeper::of(session) {
            return;
        }
        let key = keeper.settings_key();
        let whose = keeper.whose(key.as_deref());
        let kept = session.memory.artwork.keep(around.stores, whose, read);
        if let Err(StoreError(code)) = kept {
            (around.log)(format!("settings memory: write 0x{code:08X}"));
        }
    }

    // ---- Settings

    /// What the console keeps is [`Next::NotMine`].
    fn save_setting(&self, setting: Setting, value: Option<&str>, around: &Around) -> Done {
        if setting == Setting::HardwareDecoding {
            return Ok(Next::NotMine);
        }
        let Some(session) = around
            .session
            .filter(|_| self.is_settings && self.has_viewer() && around.is_current)
        else {
            return Ok(Next::Nothing);
        };
        let keeper = Keeper::of(session);
        let stores = around.stores;
        let is_on = value == Some("true");
        let (is_kept, value) = match setting {
            Setting::OpensLastProfile => {
                let kept = device::set_opens_last_profile(stores, is_on)
                    .and_then(|()| device::set_remember_offer_answered(stores, true));
                (
                    is_done("Settings: keep opens_last_profile", kept, around),
                    Some(on_off(device::opens_last_profile(stores)?)),
                )
            }
            Setting::Audiobooks => keep_audiobooks(&keeper, is_on, around),
            Setting::SdrWhiteNits => {
                let kept = device::set_sdr_white_nits(stores, device::white_of_row(value));
                (
                    is_done("Settings: keep sdr_white_nits", kept, around),
                    Some(device::sdr_white_nits(stores).to_string()),
                )
            }
            Setting::BufferingQualityMode => {
                // The server has it: this is for a start before the next read, and the page needn't know.
                if let Some(mode) = value.and_then(AskMode::from_name) {
                    let kept = keeper.remember_buffering_mode(stores, mode);
                    is_done("Settings: remember buffering_quality_mode", kept, around);
                }
                return Ok(Next::Nothing);
            }
            Setting::UsesXboxCaptions => {
                let kept = keeper.keep_uses_xbox_captions(stores, is_on);
                let is_kept = matches!(kept, Ok(true));
                is_done(
                    "Settings: keep uses_xbox_captions",
                    kept.map(|_| ()),
                    around,
                );
                (is_kept, Some(on_off(keeper.uses_xbox_captions(stores))))
            }
            _ => {
                let kept = keeper.keep_accent(stores, value);
                (
                    is_done("Settings: keep accent", kept, around),
                    Accents::of(Some(&keeper), stores, around.servers)?.own,
                )
            }
        };
        // What counts now, kept or not.
        let is_on = value.as_deref() == Some("true");
        let told = Told::SettingKept {
            setting,
            is_kept,
            value,
        };
        Ok(match setting {
            Setting::UsesXboxCaptions => Next::MatchCaptions { is_on, told },
            Setting::Accent if is_kept => Next::Recolour(told),
            _ => Next::Tell(told),
        })
    }
}

fn keep_audiobooks(keeper: &Keeper, shows: bool, around: &Around) -> (bool, Option<String>) {
    let code = |what: &str, StoreError(code): StoreError| {
        (around.log)(format!("{what} Show Audiobooks: 0x{code:08X}"));
        false
    };
    let kept = keeper.keep_audiobooks(around.stores, shows);
    let is_kept = kept.unwrap_or_else(|error| code("Save", error));
    let shown = keeper.shows_audiobooks(around.stores);
    let shown = shown.unwrap_or_else(|error| code("Read", error));
    (is_kept, Some(on_off(shown)))
}

/// A full store must not keep the viewer from browsing.
fn save_filter(library: &LibraryBrowse, filter: &Filter, around: &Around) {
    if let Ok(filter) = serde_json::to_string(filter) {
        let kept = library.keep_filter(around.stores, &filter);
        is_done("Save library browse preferences", kept, around);
    }
}

fn is_done(what: &str, done: Result<(), StoreError>, around: &Around) -> bool {
    done.inspect_err(|StoreError(code)| (around.log)(format!("{what}: 0x{code:08X}")))
        .is_ok()
}

pub fn on_off(is_on: bool) -> String {
    is_on.to_string()
}

#[cfg(test)]
mod tests;
