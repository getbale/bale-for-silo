//! Windows' stores: `ApplicationData` and `PasswordVault`.

use std::path::PathBuf;

use windows::Foundation::{IPropertyValue, PropertyType, PropertyValue};
use windows::Security::Credentials::{PasswordCredential, PasswordVault};
use windows::Storage::ApplicationData;
use windows::Win32::System::Com::CoIncrementMTAUsage;
use windows_core::{Error, HRESULT, HSTRING, IInspectable, Interface, Result};

use super::{Secrets, Settings, StoreError, Stores, Value};

/// What a collection says about a key it doesn't have.
const E_BOUNDS: HRESULT = HRESULT(0x8000_000B_u32 as i32);

struct LocalSettings;
struct Vault;

pub fn open() -> Stores {
    // The stores are called from any thread, and most of Rust's own never joined COM. This keeps the process's shared
    // apartment, which such a thread then belongs to, for as long as the app runs. Both stores can be called there.
    // SAFETY: it needs nothing of the calling thread, and its cookie is only for giving the apartment up again.
    let joined = unsafe { CoIncrementMTAUsage() };
    let folder = joined.and_then(|_| {
        let folder = ApplicationData::Current()?.LocalFolder()?;
        Ok(PathBuf::from(folder.Path()?.to_os_string()))
    });
    Stores {
        settings: Box::new(LocalSettings),
        secrets: Box::new(Vault),
        folder: folder.map_err(StoreError::from),
    }
}

impl From<Error> for StoreError {
    /// Only the code: Windows' own text can name what was asked for.
    fn from(error: Error) -> Self {
        StoreError(error.code().0)
    }
}

/// windows-rs makes an error with the code of a success out of an empty answer.
fn unless_empty<T>(answer: Result<T>) -> Result<Option<T>> {
    match answer {
        Ok(value) => Ok(Some(value)),
        Err(error) if error.code().is_ok() || error.code() == E_BOUNDS => Ok(None),
        Err(error) => Err(error),
    }
}

fn value(stored: &IInspectable) -> Result<Value> {
    let Ok(stored) = stored.cast::<IPropertyValue>() else {
        return Ok(Value::Other);
    };
    Ok(match stored.Type()? {
        PropertyType::String => Value::Text(stored.GetString()?.to_string_lossy()),
        PropertyType::Int32 => Value::Whole(stored.GetInt32()?),
        PropertyType::Boolean => Value::YesNo(stored.GetBoolean()?),
        PropertyType::Int64 => Value::Long(stored.GetInt64()?),
        _ => Value::Other,
    })
}

impl Settings for LocalSettings {
    fn read(&self, name: &str) -> std::result::Result<Option<Value>, StoreError> {
        let values = ApplicationData::Current()?.LocalSettings()?.Values()?;
        let stored = unless_empty(values.Lookup(&HSTRING::from(name)))?;
        Ok(stored.as_ref().map(value).transpose()?)
    }

    fn all(&self) -> std::result::Result<Vec<(String, Value)>, StoreError> {
        let values = ApplicationData::Current()?.LocalSettings()?.Values()?;
        let mut all = Vec::new();
        for entry in values {
            let stored = unless_empty(entry.Value())?;
            let value = stored.as_ref().map_or(Ok(Value::Other), value)?;
            all.push((entry.Key()?.to_string_lossy(), value));
        }
        Ok(all)
    }

    fn write(&self, name: &str, value: Value) -> std::result::Result<(), StoreError> {
        let boxed = match value {
            Value::Text(text) => PropertyValue::CreateString(&HSTRING::from(text))?,
            Value::Whole(number) => PropertyValue::CreateInt32(number)?,
            Value::YesNo(is_on) => PropertyValue::CreateBoolean(is_on)?,
            Value::Long(number) => PropertyValue::CreateInt64(number)?,
            // Nobody writes one.
            Value::Other => return Ok(()),
        };
        let values = ApplicationData::Current()?.LocalSettings()?.Values()?;
        values.Insert(&HSTRING::from(name), &boxed)?;
        Ok(())
    }

    fn remove(&self, name: &str) -> std::result::Result<(), StoreError> {
        let values = ApplicationData::Current()?.LocalSettings()?.Values()?;
        unless_empty(values.Remove(&HSTRING::from(name)))?;
        Ok(())
    }
}

impl Secrets for Vault {
    fn has(&self, resource: &str, key: &str) -> bool {
        // It fails when nothing is stored.
        let entry = PasswordVault::new()
            .and_then(|vault| vault.Retrieve(&HSTRING::from(resource), &HSTRING::from(key)));
        entry.is_ok()
    }

    fn read(&self, resource: &str, key: &str) -> Option<String> {
        let vault = PasswordVault::new().ok()?;
        let entry = vault
            .Retrieve(&HSTRING::from(resource), &HSTRING::from(key))
            .ok()?;
        entry.RetrievePassword().ok()?;
        Some(entry.Password().ok()?.to_string_lossy())
    }

    fn resources(&self) -> std::result::Result<Vec<String>, StoreError> {
        let mut resources = Vec::new();
        for entry in PasswordVault::new()?.RetrieveAll()? {
            resources.push(entry.Resource()?.to_string_lossy());
        }
        Ok(resources)
    }

    fn write(
        &self,
        resource: &str,
        key: &str,
        secret: &str,
    ) -> std::result::Result<(), StoreError> {
        self.forget(resource, key);
        let entry = PasswordCredential::CreatePasswordCredential(
            &HSTRING::from(resource),
            &HSTRING::from(key),
            &HSTRING::from(secret),
        )?;
        PasswordVault::new()?.Add(&entry)?;
        Ok(())
    }

    fn forget(&self, resource: &str, key: &str) {
        // It fails when nothing is stored.
        let _ = PasswordVault::new().and_then(|vault| {
            let entry = vault.Retrieve(&HSTRING::from(resource), &HSTRING::from(key))?;
            vault.Remove(&entry)
        });
    }
}
