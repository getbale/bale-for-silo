//! What C# still reads and writes itself, by what it is: it knows no stored name.
//!
//! No error text says what was asked for: that can be an address, an id or a secret.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};

use crate::film_reader::known_servers;

use super::profile::{LibraryBrowse, LibraryTab, Remembered};
use super::{StoreError, Stores, device, legacy, names, profile, server, sign_ins};

/// A setting and whose it is. `account` and `profile` are scopes (saved_servers.rs) where the field says so.
#[derive(Deserialize)]
#[serde(tag = "setting", rename_all = "snake_case")]
enum Setting {
    DeviceId,
    OpensLastProfile,
    RememberOfferAnswered,
    SdrWhiteNits,
    HardwareDecoding,
    CalendarFilter,
    #[cfg(feature = "debug-probes")]
    LayoutMargin,
    #[cfg(feature = "debug-probes")]
    LayoutText,
    ServerName {
        server: String,
    },
    ServerMark {
        server: String,
    },
    ServerAccent {
        server: String,
    },
    PlaybackLogin {
        account_scope: String,
    },
    LibraryOfTab {
        account_scope: String,
        profile: Option<String>,
        tab: String,
        #[serde(default)]
        inherits_as: Option<String>,
    },
    ProfileAccent {
        profile_scope: String,
    },
    Audiobooks {
        server: String,
        profile_scope: String,
    },
    LibraryFilter(Library),
    LibraryFilterKept(Library),
    /// Only read.
    LegacySession,
    Remembered {
        what: Remembered,
        viewer: String,
    },
}

#[derive(Deserialize)]
struct Library {
    server: String,
    profile_scope: Option<String>,
    library: String,
    media_type: Option<String>,
}

impl Library {
    fn browse(&self) -> LibraryBrowse {
        LibraryBrowse::of(
            &self.server,
            self.profile_scope.as_deref(),
            &self.library,
            self.media_type.as_deref(),
        )
    }
}

#[derive(Deserialize)]
struct Write {
    #[serde(flatten)]
    setting: Setting,
    value: Json,
}

/// The calls `storage.…` of abi.rs.
pub fn call(stores: &Stores, name: &str, input: &[u8]) -> Result<Vec<u8>, String> {
    match name {
        "storage.read_setting" => {
            answer(read(stores, &argument(name, input)?).map_err(settings_refused)?)
        }
        "storage.write_setting" => {
            let Write { setting, value } = argument(name, input)?;
            let stored = keep(stores, &setting, &value).ok_or_else(|| unknown(name))?;
            answer(stored.map_err(settings_refused)?)
        }
        "storage.has_session" => {
            let key: String = argument(name, input)?;
            answer(sign_ins::has_session(stores, &key))
        }
        "storage.read_secret" => answer(argument::<SecretOf>(name, input)?.read(stores)),
        "storage.keep_secret" => {
            let stored = argument::<SecretOf>(name, input)?.keep(stores);
            answer(stored.map_err(vault_refused)?)
        }
        "storage.forget_secrets" => {
            let key: String = argument(name, input)?;
            sign_ins::forget(stores, &key);
            answer(())
        }
        "storage.path" => answer(argument::<StoredFile>(name, input)?.path(stores)?),
        "storage.open_film_servers" => {
            let folder = stores.folder.as_ref().map_err(|error| no_folder(*error))?;
            known_servers::open(folder.join(names::FILM_SERVERS_FILE));
            answer(())
        }
        // Debug only (bale-debug.sh storage).
        #[cfg(feature = "debug-probes")]
        "storage.list" => answer(super::listing::describe(stores)),
        _ => Err(format!("unknown function {name}")),
    }
}

fn argument<T: DeserializeOwned>(name: &str, input: &[u8]) -> Result<T, String> {
    serde_json::from_slice(input).map_err(|_| unknown(name))
}

fn answer(value: impl Serialize) -> Result<Vec<u8>, String> {
    serde_json::to_vec(&value).map_err(|_| "what is stored is no JSON".to_owned())
}

fn unknown(name: &str) -> String {
    format!("{name}: nothing Bale stores, or a value of another type")
}

fn settings_refused(error: StoreError) -> String {
    format!("the settings of this device refused, 0x{:08X}", error.0)
}

fn vault_refused(error: StoreError) -> String {
    format!("the vault of this device refused, 0x{:08X}", error.0)
}

fn no_folder(error: StoreError) -> String {
    format!("the app has no folder, 0x{:08X}", error.0)
}

fn read(stores: &Stores, setting: &Setting) -> Result<Json, StoreError> {
    Ok(match setting {
        Setting::DeviceId => json!(device::device_id(stores)?),
        Setting::OpensLastProfile => json!(device::opens_last_profile(stores)?),
        Setting::RememberOfferAnswered => json!(device::remember_offer_answered(stores)?),
        Setting::SdrWhiteNits => json!(device::sdr_white_nits(stores)),
        Setting::HardwareDecoding => json!(device::hardware_decoding(stores)),
        Setting::CalendarFilter => json!(device::calendar_filter(stores)?),
        #[cfg(feature = "debug-probes")]
        Setting::LayoutMargin => json!(device::layout_margin(stores)?),
        #[cfg(feature = "debug-probes")]
        Setting::LayoutText => json!(device::layout_text(stores)?),
        Setting::ServerName { server } => json!(server::name(stores, server)?),
        Setting::ServerMark { server } => json!(server::mark(stores, server)?),
        Setting::ServerAccent { server } => json!(server::accent(stores, server)?),
        Setting::PlaybackLogin { account_scope } => {
            json!(profile::playback_login(stores, account_scope)?)
        }
        Setting::LibraryOfTab {
            account_scope,
            profile,
            tab,
            inherits_as,
        } => {
            let tab = LibraryTab {
                account_scope,
                profile: profile.as_deref(),
                tab,
            };
            json!(profile::library_of_tab(
                stores,
                tab,
                inherits_as.as_deref()
            )?)
        }
        Setting::ProfileAccent { profile_scope } => json!(profile::accent(stores, profile_scope)?),
        Setting::Audiobooks {
            server,
            profile_scope,
        } => json!(profile::shows_audiobooks(stores, server, profile_scope)?),
        Setting::LibraryFilter(library) => json!(library.browse().filter(stores)?),
        Setting::LibraryFilterKept(library) => json!(library.browse().is_kept(stores)?),
        Setting::LegacySession => json!(legacy::session(stores)?),
        Setting::Remembered { what, viewer } => json!(what.read(stores, viewer)?),
    })
}

/// None: the value isn't of this setting's type, or this setting always has one.
fn keep(stores: &Stores, setting: &Setting, value: &Json) -> Option<Result<(), StoreError>> {
    let text = value.as_str();
    // Null removes the value of the settings that may have none.
    let optional = || (value.is_null() || text.is_some()).then_some(text);
    Some(match setting {
        Setting::DeviceId | Setting::LegacySession => return None,
        Setting::OpensLastProfile => device::set_opens_last_profile(stores, value.as_bool()?),
        Setting::RememberOfferAnswered => {
            device::set_remember_offer_answered(stores, value.as_bool()?)
        }
        Setting::SdrWhiteNits => {
            device::set_sdr_white_nits(stores, i32::try_from(value.as_i64()?).ok()?)
        }
        Setting::HardwareDecoding => device::set_hardware_decoding(stores, text?),
        Setting::CalendarFilter => device::set_calendar_filter(stores, optional()?),
        #[cfg(feature = "debug-probes")]
        Setting::LayoutMargin => device::set_layout_margin(stores, optional()?),
        #[cfg(feature = "debug-probes")]
        Setting::LayoutText => device::set_layout_text(stores, optional()?),
        Setting::ServerName { server } => server::keep_name(stores, server, text?),
        Setting::ServerMark { server } => server::keep_mark(stores, server, optional()?),
        Setting::ServerAccent { server } => server::keep_accent(stores, server, optional()?),
        // Whatever is given: a new one is made.
        Setting::PlaybackLogin { account_scope } => {
            profile::renew_playback_login(stores, account_scope).map(drop)
        }
        Setting::LibraryOfTab {
            account_scope,
            profile,
            tab,
            ..
        } => {
            let tab = LibraryTab {
                account_scope,
                profile: profile.as_deref(),
                tab,
            };
            profile::keep_library_of_tab(stores, tab, text?)
        }
        Setting::ProfileAccent { profile_scope } => {
            profile::keep_accent(stores, profile_scope, optional()?)
        }
        Setting::Audiobooks {
            server,
            profile_scope,
        } => profile::set_shows_audiobooks(stores, server, profile_scope, value.as_bool()?),
        Setting::LibraryFilter(library) => match optional()? {
            Some(filter) => library.browse().keep_filter(stores, filter),
            None => library.browse().forget_filter(stores),
        },
        Setting::LibraryFilterKept(library) => library.browse().set_kept(stores, value.as_bool()?),
        Setting::Remembered { what, viewer } => what.keep(stores, viewer, text?),
    })
}

/// A saved account's secret, by the account's `credential_key`.
#[derive(Deserialize)]
struct SecretOf {
    secret: Secret,
    key: String,
    /// What to keep; none, or an empty one, leaves none stored.
    #[serde(default)]
    value: Option<String>,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Secret {
    RefreshToken,
    AccessToken,
    ProfileProof,
}

impl SecretOf {
    fn read(&self, stores: &Stores) -> Option<String> {
        match self.secret {
            Secret::RefreshToken => sign_ins::refresh_token(stores, &self.key),
            Secret::AccessToken => sign_ins::access_token(stores, &self.key),
            Secret::ProfileProof => sign_ins::profile_proof(stores, &self.key),
        }
    }

    fn keep(&self, stores: &Stores) -> Result<(), StoreError> {
        let value = self.value.as_deref();
        match self.secret {
            Secret::RefreshToken => {
                sign_ins::keep_refresh_token(stores, &self.key, value.unwrap_or_default())
            }
            Secret::AccessToken => sign_ins::keep_access_token(stores, &self.key, value),
            Secret::ProfileProof => sign_ins::keep_profile_proof(stores, &self.key, value),
        }
    }
}

/// A file in the app's private folder that C# opens itself.
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum StoredFile {
    Servers,
    ServersV1,
    Journal,
}

impl StoredFile {
    fn path(self, stores: &Stores) -> Result<String, String> {
        let name = match self {
            Self::Servers => names::SERVERS_FILE,
            Self::ServersV1 => names::SERVERS_V1_FILE,
            Self::Journal => names::JOURNAL_FILE,
        };
        match &stores.folder {
            Ok(folder) => Ok(folder.join(name).to_string_lossy().into_owned()),
            Err(error) => Err(no_folder(*error)),
        }
    }
}
