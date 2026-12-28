//! Who this computer is to the server, and the sign-in it keeps. Only for development: the refresh token stands in a file
//! that nobody else on the computer can read.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use std::{env, fs};

use bale_core::account_calls::profiles::{self, Profile};
use bale_core::account_calls::session::{Account, logout};
use bale_core::api::{Api, ApiError, Stop};
use bale_core::api_session::ApiSession;
use bale_core::client_identity::ClientIdentity;
use bale_core::sign_in::in_a_file::server_of;
use bale_core::sign_in::{ActingAs, Asking, Headers, Renewal, SignIn};

use crate::failure::{Done, Failure};

/// The only profile that plays anything and that settings are written for unasked.
pub const TEST_PROFILE: &str = "Bale Test";
const NOT_SIGNED_IN: &str = "Not signed in. Run: bale-cli login <server>";

pub fn identity() -> ClientIdentity {
    let computer = computer_name();
    ClientIdentity {
        device_id: format!("bale-cli-{}", computer.to_lowercase()),
        device_name: format!("Bale CLI ({computer})"),
        platform: "linux".to_owned(),
        client_name: "Bale CLI".to_owned(),
        client_version: Some("0.1.0".to_owned()),
        client_build: None,
        client_channel: Some("dev".to_owned()),
        client_family: Some("desktop".to_owned()),
        device_model: None,
    }
}

/// The host's name without its domain.
fn computer_name() -> String {
    let name = fs::read_to_string("/proc/sys/kernel/hostname").ok();
    let name = name.or_else(|| env::var("HOSTNAME").ok());
    let name = name.unwrap_or_default();
    let name = name.trim().split('.').next().unwrap_or_default();
    match name.is_empty() {
        true => "computer".to_owned(),
        false => name.to_owned(),
    }
}

pub fn device_headers() -> Headers {
    let headers = identity().headers().into_iter();
    headers
        .map(|(name, value)| (name.to_owned(), value))
        .collect()
}

/// Where the sign-in is kept.
pub fn path() -> Done<PathBuf> {
    let set = env::var_os("XDG_CONFIG_HOME").map(PathBuf::from);
    let settings = set.filter(|path| path.is_absolute());
    let settings = settings.or_else(|| Some(PathBuf::from(env::var_os("HOME")?).join(".config")));
    let settings = settings.ok_or_else(|| Failure::said("There is no home folder."))?;
    Ok(settings.join("bale-cli").join("session.json"))
}

/// Somebody who signed in, with the profile that acts.
pub struct Session {
    /// The file with the sign-in.
    path: PathBuf,
    pub api: Arc<ApiSession>,
    pub stop: Arc<Stop>,
}

impl Session {
    /// With the sign-in of this file.
    pub fn resume(path: PathBuf, stop: Arc<Stop>) -> Done<Self> {
        let server = server_of(&path).ok_or_else(|| Failure::said(NOT_SIGNED_IN))?;
        let session = Self {
            api: Arc::new(ApiSession::of_viewer(server, device_headers())),
            stop,
            path,
        };
        if !session.sign_in()?.resume_from_file(&session.path)? {
            // The server doesn't take it any more.
            fs::remove_file(&session.path)?;
            return Err(Failure::said(NOT_SIGNED_IN));
        }
        Ok(session)
    }

    pub fn sign_in(&self) -> Done<&Arc<SignIn>> {
        let nobody = || Failure::said(NOT_SIGNED_IN);
        self.api.sign_in().ok_or_else(nobody)
    }

    /// Asks as whoever acts now.
    pub fn ask<T>(&self, call: impl Fn(Api) -> Result<T, ApiError>) -> Result<T, ApiError> {
        self.api.with_login(&self.stop, call)
    }

    pub fn profile_id(&self) -> Option<String> {
        self.api.sign_in()?.known().profile
    }

    pub fn profiles(&self) -> Done<Vec<Profile>> {
        Ok(self.ask(profiles::list)?.profiles)
    }

    /// Acts as the profile with this name from now on.
    pub fn act_as(&self, name: &str) -> Done<String> {
        let profiles = self.profiles()?;
        let id = id_of(&profiles, name);
        let id = id.ok_or_else(|| Failure::said(format!("No profile named {name}.")))?;
        self.sign_in()?.use_profile(Some(id.clone()), None);
        Ok(id)
    }

    /// As the profile with this name, else as the one that acted last, else as the only one there is.
    pub fn act_as_wanted(&self, name: Option<&str>) -> Done {
        if let Some(name) = name {
            self.act_as(name)?;
        } else if self.profile_id().is_none() {
            let profiles = self.profiles()?;
            let [Profile { id: Some(only), .. }] = profiles.as_slice() else {
                return Err(Failure::said("Name a profile in BALE_PROFILE."));
            };
            self.sign_in()?.use_profile(Some(only.clone()), None);
        }
        Ok(())
    }

    /// Whose account it is, which a play has to say.
    pub fn account(&self) -> Done<Option<Account>> {
        let asking = Asking {
            server: self.api.address(),
            acting: &ActingAs::Current,
            stop: &self.stop,
            renewal: Renewal::Once,
        };
        Ok(self.api.read_account(asking)?)
    }

    /// Signs out, here also when the server can't be told or has ended the login already.
    pub fn end(&self) -> Done {
        let _ = self.ask(logout);
        self.sign_in()?.forget();
        Ok(fs::remove_file(&self.path)?)
    }
}

pub fn wanted_profile() -> Option<String> {
    env::var("BALE_PROFILE")
        .ok()
        .filter(|name| !name.is_empty())
}

fn id_of(profiles: &[Profile], name: &str) -> Option<String> {
    let mut profiles = profiles.iter();
    let named = profiles.find(|profile| profile.name.as_deref() == Some(name));
    named?.id.clone()
}

/// In Unix seconds.
pub fn now() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |since| since.as_secs().cast_signed())
}
