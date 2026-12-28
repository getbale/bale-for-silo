//! What C# still reads and writes itself, for the player, by what it is: it knows no stored name.
//!
//! No error text says what was asked for: that can be an address, an id or a secret.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};

use super::profile::Remembered;
use super::{StoreError, Stores, device, names, profile};

/// A setting and whose it is. `account_scope` is saved_servers.rs's.
#[derive(Deserialize)]
#[serde(tag = "setting", rename_all = "snake_case")]
enum Setting {
    SdrWhiteNits,
    HardwareDecoding,
    PlaybackLogin { account_scope: String },
    Remembered { what: Remembered, viewer: String },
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
        // What the player must still tell the server: C# opens this file itself.
        "storage.journal_path" => {
            let folder = stores.folder.as_ref().map_err(|error| no_folder(*error))?;
            answer(folder.join(names::JOURNAL_FILE).to_string_lossy())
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

fn no_folder(error: StoreError) -> String {
    format!("the app has no folder, 0x{:08X}", error.0)
}

fn read(stores: &Stores, setting: &Setting) -> Result<Json, StoreError> {
    Ok(match setting {
        Setting::SdrWhiteNits => json!(device::sdr_white_nits(stores)),
        Setting::HardwareDecoding => json!(device::hardware_decoding(stores)),
        Setting::PlaybackLogin { account_scope } => {
            json!(profile::playback_login(stores, account_scope)?)
        }
        Setting::Remembered { what, viewer } => json!(what.read(stores, viewer)?),
    })
}

/// None: the value isn't a text, or the setting is kept by Rust alone.
fn keep(stores: &Stores, setting: &Setting, value: &Json) -> Option<Result<(), StoreError>> {
    match setting {
        Setting::SdrWhiteNits | Setting::HardwareDecoding | Setting::PlaybackLogin { .. } => None,
        Setting::Remembered { what, viewer } => Some(what.keep(stores, viewer, value.as_str()?)),
    }
}
