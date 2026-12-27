//! Stores that last as long as the program, for tests and for programs outside the app.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use super::{Secrets, Settings, StoreError, Stores, Value};

/// Clones share what is stored.
#[derive(Clone, Default)]
pub struct MemorySettings {
    values: Arc<Mutex<BTreeMap<String, Value>>>,
}

/// By resource and key. Clones share what is stored.
#[derive(Clone, Default)]
pub struct MemorySecrets {
    entries: Arc<Mutex<BTreeMap<(String, String), String>>>,
}

pub fn open() -> Stores {
    Stores {
        settings: Box::new(MemorySettings::default()),
        secrets: Box::new(MemorySecrets::default()),
        folder: Err(StoreError(0)),
    }
}

fn lock<T>(store: &Mutex<T>) -> MutexGuard<'_, T> {
    store.lock().unwrap_or_else(PoisonError::into_inner)
}

impl MemorySettings {
    pub fn put(&self, name: &str, value: Value) {
        lock(&self.values).insert(name.to_owned(), value);
    }
}

impl Settings for MemorySettings {
    fn read(&self, name: &str) -> Result<Option<Value>, StoreError> {
        Ok(lock(&self.values).get(name).cloned())
    }

    fn all(&self) -> Result<Vec<(String, Value)>, StoreError> {
        let values = lock(&self.values);
        Ok(values.iter().map(|(n, v)| (n.clone(), v.clone())).collect())
    }

    fn write(&self, name: &str, value: Value) -> Result<(), StoreError> {
        self.put(name, value);
        Ok(())
    }

    fn remove(&self, name: &str) -> Result<(), StoreError> {
        lock(&self.values).remove(name);
        Ok(())
    }
}

impl MemorySecrets {
    pub fn put(&self, resource: &str, key: &str, secret: &str) {
        let entry = (resource.to_owned(), key.to_owned());
        lock(&self.entries).insert(entry, secret.to_owned());
    }
}

impl Secrets for MemorySecrets {
    fn has(&self, resource: &str, key: &str) -> bool {
        self.read(resource, key).is_some()
    }

    fn read(&self, resource: &str, key: &str) -> Option<String> {
        let entry = (resource.to_owned(), key.to_owned());
        lock(&self.entries).get(&entry).cloned()
    }

    fn resources(&self) -> Result<Vec<String>, StoreError> {
        let entries = lock(&self.entries);
        Ok(entries.keys().map(|(name, _)| name.clone()).collect())
    }

    fn write(&self, resource: &str, key: &str, secret: &str) -> Result<(), StoreError> {
        self.put(resource, key, secret);
        Ok(())
    }

    fn forget(&self, resource: &str, key: &str) {
        let entry = (resource.to_owned(), key.to_owned());
        lock(&self.entries).remove(&entry);
    }
}
