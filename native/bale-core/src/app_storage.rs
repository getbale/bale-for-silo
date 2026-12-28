//! What Bale keeps on this device: settings, sign-ins and a few files. [`names`] is the one list of all of it.
//!
//! An installed app is updated over its old version, so names, types and files stay as they are. A value of another type
//! than expected counts as missing: whoever wrote it meant something else.
//!
//! Values, and the parts of names that say whose they are, are private: never in a log or an error text.

mod calls;
pub mod device;
pub mod files;
pub mod legacy;
#[cfg(feature = "debug-probes")]
pub mod listing;
#[cfg(any(test, not(windows), feature = "test-server"))]
pub mod memory;
pub mod names;
pub mod profile;
pub mod server;
pub mod sign_ins;
#[cfg(windows)]
mod windows_stores;

use std::path::PathBuf;

pub use calls::call;

/// A stored setting, with the type it has in the store.
#[derive(Clone, PartialEq)]
pub enum Value {
    Text(String),
    Whole(i32),
    YesNo(bool),
    Long(i64),
    /// Of a type Bale doesn't write.
    Other,
}

/// What Windows said when a store refused. It holds no name and no value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StoreError(pub i32);

/// The settings kept on this device.
pub trait Settings: Send + Sync {
    /// None when nothing is stored under this name.
    fn read(&self, name: &str) -> Result<Option<Value>, StoreError>;

    /// All of them. The names can hold ids and addresses.
    fn all(&self) -> Result<Vec<(String, Value)>, StoreError>;

    fn write(&self, name: &str, value: Value) -> Result<(), StoreError>;

    /// Nothing happens when there is none.
    fn remove(&self, name: &str) -> Result<(), StoreError>;
}

impl dyn Settings + '_ {
    /// None also for a value of another type.
    pub fn text(&self, name: &str) -> Result<Option<String>, StoreError> {
        Ok(match self.read(name)? {
            Some(Value::Text(text)) => Some(text),
            _ => None,
        })
    }

    pub fn yes_no(&self, name: &str) -> Result<Option<bool>, StoreError> {
        Ok(match self.read(name)? {
            Some(Value::YesNo(is_on)) => Some(is_on),
            _ => None,
        })
    }

    /// Removes the value for None.
    pub fn keep_text(&self, name: &str, text: Option<&str>) -> Result<(), StoreError> {
        match text {
            Some(text) => self.write(name, Value::Text(text.to_owned())),
            None => self.remove(name),
        }
    }
}

/// The system's vault for sign-ins: a secret for each resource and key.
pub trait Secrets: Send + Sync {
    /// Whether there is one. The secret itself isn't read.
    fn has(&self, resource: &str, key: &str) -> bool;

    /// None also when the vault can't be read: it doesn't tell the two apart.
    fn read(&self, resource: &str, key: &str) -> Option<String>;

    /// The resource of every entry.
    fn resources(&self) -> Result<Vec<String>, StoreError>;

    /// Puts the secret in the place of the one before.
    fn write(&self, resource: &str, key: &str, secret: &str) -> Result<(), StoreError>;

    /// Nothing happens when there is none.
    fn forget(&self, resource: &str, key: &str);
}

/// The stores of this device.
pub struct Stores {
    pub settings: Box<dyn Settings>,
    pub secrets: Box<dyn Secrets>,
    /// The app's private folder.
    pub folder: Result<PathBuf, StoreError>,
}

/// Windows' own on the Xbox. Elsewhere, for the .NET tests and bale-cli, they last as long as the program.
pub fn here() -> &'static Stores {
    static HERE: std::sync::OnceLock<Stores> = std::sync::OnceLock::new();
    #[cfg(windows)]
    let open = windows_stores::open;
    #[cfg(not(windows))]
    let open = memory::open;
    HERE.get_or_init(open)
}

#[cfg(test)]
pub(crate) mod tests;
