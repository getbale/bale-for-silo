//! The pictures' folder: the app opens it once, and the pages ask it for files.

use crate::catalog::address::Address;
use crate::pictures::Store;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

static STORE: OnceLock<Arc<Store>> = OnceLock::new();

/// Opens the folder, or makes it. False: it can't be used, or one is open already.
pub fn open(folder: PathBuf) -> bool {
    Store::open(folder).is_ok_and(|store| STORE.set(store).is_ok())
}

/// Deletes the oldest files when the folder has grown too large, on a thread of its own.
pub fn trim() {
    if let Some(store) = STORE.get() {
        store.trim();
    }
}

type FileDone = Box<dyn FnOnce(Option<PathBuf>, bool) + Send>;

/// The file of a picture, for a Rust page. `done` gets it at once when it is on disk (then `true`), else from a worker
/// thread once it is downloaded; None when it can't be had.
pub fn file(address: &Address, done: FileDone) {
    // Whoever has the answer first takes it.
    let done = Arc::new(Mutex::new(Some(done)));
    let later = Arc::clone(&done);
    let queued = STORE.get().map(|store| {
        store.get(
            address.url(),
            address.key(),
            Box::new(move |path, _| tell(&later, path, false)),
            |path| {
                tell(&done, Some(path), true);
                true
            },
        )
    });
    if queued != Some(0) {
        tell(&done, None, false);
    }
}

fn tell(done: &Mutex<Option<FileDone>>, path: Option<&Path>, cached: bool) {
    let done = done.lock().unwrap_or_else(PoisonError::into_inner).take();
    if let Some(done) = done {
        done(path.map(Path::to_path_buf), cached);
    }
}

/// What was counted, as JSON, for the debug server. None before there is a store.
#[cfg(feature = "debug-probes")]
pub fn stats() -> Option<String> {
    STORE.get().map(|store| store.stats())
}

/// Takes the pictures off this Xbox and begins to count anew, for the debug server.
#[cfg(feature = "debug-probes")]
pub fn clear() {
    if let Some(store) = STORE.get() {
        store.clear();
    }
}
