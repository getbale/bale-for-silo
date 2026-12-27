//! What a profile keeps on this device only. Profile ids repeat between accounts, so what is kept by a profile's id is kept
//! by its scope, which names the account too (saved_servers.rs).

use sha2::{Digest, Sha256};

use super::names::{self, Name};
use super::{StoreError, Stores, Value};
use crate::home_layout::new_id;

/// Which login the player's journal belongs to: two accounts on one server never share what is left to report.
pub fn playback_login(stores: &Stores, account_scope: &str) -> Result<String, StoreError> {
    match stores
        .settings
        .text(&names::PLAYBACK_LOGIN.of(account_scope))?
    {
        Some(id) => Ok(id),
        None => renew_playback_login(stores, account_scope),
    }
}

pub fn renew_playback_login(stores: &Stores, account_scope: &str) -> Result<String, StoreError> {
    let id = new_id();
    let name = names::PLAYBACK_LOGIN.of(account_scope);
    stores.settings.keep_text(&name, Some(&id))?;
    Ok(id)
}

/// A library tab, whose choice of library is kept.
#[derive(Clone, Copy)]
pub struct LibraryTab<'a> {
    pub account_scope: &'a str,
    pub profile: Option<&'a str>,
    pub tab: &'a str,
}

impl LibraryTab<'_> {
    fn name(&self) -> String {
        let profile = self.profile.unwrap_or_default();
        names::LIBRARY_SCOPE.of(&format!("{}.{profile}.{}", self.account_scope, self.tab))
    }

    /// The version with one session for the whole installation kept it without an account.
    fn name_without_account(&self) -> String {
        let profile = self.profile.unwrap_or_default();
        names::LEGACY_LIBRARY_SCOPE.of(&format!("{profile}.{}", self.tab))
    }
}

/// The library a tab shows, when the viewer chose one of several.
///
/// `inherits_as`: the account's `credential_key`, for an account that was taken over from an older version. Only the one
/// that was the installation's single session inherits its choice.
pub fn library_of_tab(
    stores: &Stores,
    tab: LibraryTab,
    inherits_as: Option<&str>,
) -> Result<Option<String>, StoreError> {
    let settings = &stores.settings;
    if let Some(library) = settings.text(&tab.name())? {
        return Ok(Some(library));
    }
    let Some(key) = inherits_as else {
        return Ok(None);
    };
    if settings.text(&names::LEGACY_SERVER_URL.of(""))?.as_deref() != Some(key) {
        return Ok(None);
    }
    let Some(library) = settings.text(&tab.name_without_account())? else {
        return Ok(None);
    };
    settings.keep_text(&tab.name(), Some(&library))?;
    Ok(Some(library))
}

pub fn keep_library_of_tab(
    stores: &Stores,
    tab: LibraryTab,
    library: &str,
) -> Result<(), StoreError> {
    stores.settings.keep_text(&tab.name(), Some(library))
}

/// The profile's own accent, over its server's.
pub fn accent(stores: &Stores, profile_scope: &str) -> Result<Option<String>, StoreError> {
    let name = names::ACCENT_OVERRIDE.of(profile_scope);
    stores.settings.text(&name)
}

pub fn keep_accent(
    stores: &Stores,
    profile_scope: &str,
    accent: Option<&str>,
) -> Result<(), StoreError> {
    let name = names::ACCENT_OVERRIDE.of(profile_scope);
    stores.settings.keep_text(&name, accent)
}

/// Whether the menu, the search and a person's page offer audiobooks. Off until the viewer turns it on.
pub fn shows_audiobooks(
    stores: &Stores,
    server: &str,
    profile_scope: &str,
) -> Result<bool, StoreError> {
    let name = audiobooks_name(server, profile_scope);
    Ok(stores.settings.yes_no(&name)? == Some(true))
}

pub fn set_shows_audiobooks(
    stores: &Stores,
    server: &str,
    profile_scope: &str,
    shows: bool,
) -> Result<(), StoreError> {
    let name = audiobooks_name(server, profile_scope);
    stores.settings.write(&name, Value::YesNo(shows))
}

/// The lengths keep two pairs of server and profile from sharing a name. They count as .NET counted them.
fn audiobooks_name(server: &str, profile_scope: &str) -> String {
    let length = |text: &str| text.encode_utf16().count();
    names::SHOW_AUDIOBOOKS.of(&hash(&format!(
        "{}:{server}{}:{profile_scope}",
        length(server),
        length(profile_scope),
    )))
}

/// A library's Browse, whose sort and filter are kept. `server` is its address as .NET writes it, with the slash after a
/// bare host.
pub struct LibraryBrowse {
    name: String,
    preserve: String,
}

impl LibraryBrowse {
    pub fn of(
        server: &str,
        profile_scope: Option<&str>,
        library: &str,
        media_type: Option<&str>,
    ) -> Self {
        let profile = profile_scope.unwrap_or_default();
        let media_type = media_type.unwrap_or_default();
        let hash = hash(&format!("{server}\n{profile}\n{library}\n{media_type}"));
        LibraryBrowse {
            name: names::LIBRARY_BROWSE.of(&hash),
            preserve: names::LIBRARY_BROWSE_PRESERVE.of(&hash),
        }
    }

    /// Kept unless the viewer turned it off.
    pub fn is_kept(&self, stores: &Stores) -> Result<bool, StoreError> {
        Ok(stores.settings.yes_no(&self.preserve)? != Some(false))
    }

    /// The page's own JSON.
    pub fn filter(&self, stores: &Stores) -> Result<Option<String>, StoreError> {
        if self.is_kept(stores)? {
            stores.settings.text(&self.name)
        } else {
            Ok(None)
        }
    }

    pub fn keep_filter(&self, stores: &Stores, filter: &str) -> Result<(), StoreError> {
        stores.settings.keep_text(&self.name, Some(filter))
    }

    pub fn set_kept(&self, stores: &Stores, kept: bool) -> Result<(), StoreError> {
        stores.settings.write(&self.preserve, Value::YesNo(kept))
    }

    pub fn forget_filter(&self, stores: &Stores) -> Result<(), StoreError> {
        stores.settings.remove(&self.name)
    }
}

/// A setting of the server that this device remembers for the time before the first read, or keeps for itself. `viewer` is
/// the server's address, a line break and the profile's id.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Remembered {
    BufferingMode,
    TitleArt,
    EpisodeImages,
    SubtitlesMatchDevice,
}

impl Remembered {
    fn name(self, viewer: &str) -> String {
        let name: Name = match self {
            Self::BufferingMode => names::BUFFERING_MODE,
            Self::TitleArt => names::TITLE_ART,
            Self::EpisodeImages => names::EPISODE_IMAGES,
            Self::SubtitlesMatchDevice => names::SUBTITLES_MATCH_DEVICE,
        };
        name.of(&hash(viewer)[..24].to_ascii_lowercase())
    }

    pub fn read(self, stores: &Stores, viewer: &str) -> Result<Option<String>, StoreError> {
        stores.settings.text(&self.name(viewer))
    }

    pub fn keep(self, stores: &Stores, viewer: &str, value: &str) -> Result<(), StoreError> {
        stores.settings.keep_text(&self.name(viewer), Some(value))
    }
}

/// A name with this in it shows neither an address nor an id.
fn hash(text: &str) -> String {
    format!("{:X}", Sha256::digest(text.as_bytes()))
}
