//! What Bale must still tell the server about its sessions, on disk before it is sent: a place or a stop that got no
//! answer goes out again after the app's next start (silo-android's SequencedPlayback.kt, `PlaybackJournalStore`).
//!
//! The file is `playback.v1.json`, as earlier versions of the app wrote and read it. It holds no login.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::contract::{number, optional_number};
use super::error::SessionError;
use crate::api::ApiError;
use crate::home_layout::new_id;

/// Whose session it is. An entry is only ever sent for the same owner: the server's address, the login as the app saved
/// it, the account, the profile and the server's installation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Owner {
    pub origin: String,
    pub login_id: String,
    pub account_id: String,
    pub profile_id: String,
    pub installation_id: String,
}

/// Where a play is.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Place {
    #[serde(serialize_with = "number")]
    pub position: f64,
    pub is_paused: bool,
}

/// A place on its way to the server.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Report {
    pub installation_id: String,
    pub sequence: i64,
    #[serde(serialize_with = "number")]
    pub position: f64,
    pub is_paused: bool,
}

/// A stop on its way to the server. It keeps its id however often it is sent.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StopReport {
    pub installation_id: String,
    pub stop_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sequence: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        serialize_with = "optional_number"
    )]
    pub position: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_paused: Option<bool>,
}

/// One session.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub owner: Owner,
    pub session_id: String,
    #[serde(default)]
    pub sequence: i64,
    /// It stays after the server took a report: a session that ends with the app is stopped here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_position: Option<Place>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress: Option<Report>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stop: Option<StopReport>,
    /// The server has nothing more to hear.
    #[serde(default)]
    pub terminal: bool,
}

/// Without a path it lasts as long as the program.
pub struct Journal {
    path: Option<PathBuf>,
}

impl Journal {
    pub fn new(path: Option<PathBuf>) -> Self {
        Journal { path }
    }

    pub fn read(&self) -> Result<Vec<Entry>, SessionError> {
        let Some(path) = &self.path else {
            return Ok(Vec::new());
        };
        match fs::read(path) {
            Ok(json) => match serde_json::from_slice::<Option<Vec<Entry>>>(&json) {
                Ok(Some(entries)) => Ok(entries),
                Ok(None) => Err(ApiError::Invalid("The playback journal is empty.").into()),
                Err(_) => Err(SessionError::DamagedJournal),
            },
            // Its folder may be missing too.
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(error) => Err(error.into()),
        }
    }

    /// Replaces the whole file. When this returns, the entries are on the disk itself; when it fails, the file is as it was.
    pub fn write(&self, entries: &[Entry]) -> Result<(), SessionError> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        let json =
            serde_json::to_vec(entries).map_err(|error| io::Error::other(error.to_string()))?;
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        let mut name = path.clone().into_os_string();
        name.push(format!(".{}.tmp", new_id().replace('-', "")));
        let part = PathBuf::from(name);
        let result = save(&part, &json).and_then(|()| fs::rename(&part, path));
        if result.is_err() {
            let _ = fs::remove_file(&part);
        }
        Ok(result?)
    }
}

fn save(path: &Path, json: &[u8]) -> io::Result<()> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    file.write_all(json)?;
    file.sync_all()
}
