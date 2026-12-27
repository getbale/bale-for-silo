//! A login kept in a file of its own, for the command-line tool. The app keeps its logins in the system's vault
//! (app_session/saved_logins.rs).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use serde::{Deserialize, Serialize};

use super::{NoLogin, Owner, Renewed, SignIn};

/// What the file holds. .NET wrote it before, so its names begin with a capital. No `Debug`: it is made of credentials.
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Kept {
    server: String,
    refresh_token: String,
    #[serde(default)]
    profile_id: Option<String>,
}

/// Writes the file again whenever the login was renewed.
struct Keeper {
    path: PathBuf,
    kept: Mutex<Kept>,
}

impl Owner for Keeper {
    fn renewed(&self, renewed: &Renewed) {
        if renewed.is_in_use {
            let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
            kept.refresh_token.clone_from(&renewed.refresh_token);
            // The login is good all the same.
            let _ = write(&self.path, &kept);
        }
    }

    fn ended(&self) {}
}

impl SignIn {
    /// Keeps the login of the moment in this file, and what it becomes. False: nobody is signed in.
    pub fn keep_in_file(&self, path: PathBuf, server: String) -> io::Result<bool> {
        let Some(login) = self.kept() else {
            return Ok(false);
        };
        let kept = Kept {
            server,
            refresh_token: login.refresh_token,
            profile_id: self.known().profile,
        };
        write(&path, &kept)?;
        self.belongs_to(Arc::new(Keeper {
            path,
            kept: Mutex::new(kept),
        }));
        Ok(true)
    }

    /// Signs in with the login of this file, and acts as its profile. False: the server doesn't take it any more, or the file
    /// holds none.
    pub fn resume_from_file(&self, path: &Path) -> Result<bool, NoLogin> {
        let Some(kept) = read(path) else {
            return Ok(false);
        };
        self.belongs_to(Arc::new(Keeper {
            path: path.to_owned(),
            kept: Mutex::new(kept.clone()),
        }));
        let is_taken = self.resume(kept.refresh_token)?;
        if is_taken && kept.profile_id.is_some() {
            self.use_profile(kept.profile_id, None);
        }
        Ok(is_taken)
    }
}

/// The server whose login the file holds.
pub fn server_of(path: &Path) -> Option<String> {
    read(path).map(|kept| kept.server)
}

fn read(path: &Path) -> Option<Kept> {
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

fn write(path: &Path, kept: &Kept) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let text = serde_json::to_vec(kept)?;
    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        // Nobody else may read it, not even while it is new.
        let mut options = fs::OpenOptions::new();
        let options = options.write(true).create(true).truncate(true).mode(0o600);
        let mut file = options.open(path)?;
        file.set_permissions(fs::Permissions::from_mode(0o600))?;
        file.write_all(&text)
    }
    #[cfg(not(unix))]
    fs::write(path, text)
}
