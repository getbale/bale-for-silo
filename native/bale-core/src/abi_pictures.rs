//! The pictures' folder: the app opens it once, and the pages ask it for files.

use crate::catalog::address::Address;
use crate::pictures::Store;
use std::panic::catch_unwind;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

static STORE: OnceLock<Arc<Store>> = OnceLock::new();

/// Opens or creates the cache folder. Returns zero on success.
///
/// # Safety
/// `folder` must be readable for `len` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_pictures_open(folder: *const u8, len: usize) -> i32 {
    catch_unwind(|| {
        // SAFETY: the caller supplies the readable buffer.
        let Some(folder) = (unsafe { input(folder, len) }) else {
            return -1;
        };
        let path = PathBuf::from(folder);
        let Ok(store) = Store::open(path) else {
            return -1;
        };
        STORE.set(store).map_or(-1, |()| 0)
    })
    .unwrap_or(-1)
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

unsafe fn input<'a>(bytes: *const u8, len: usize) -> Option<&'a str> {
    if bytes.is_null() || len == 0 || len > isize::MAX as usize {
        return None;
    }
    // SAFETY: the caller supplies the readable buffer for this call.
    let bytes = unsafe { std::slice::from_raw_parts(bytes, len) };
    std::str::from_utf8(bytes)
        .ok()
        .filter(|input| !input.contains('\0'))
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_pictures_trim() {
    let _ = catch_unwind(|| {
        if let Some(store) = STORE.get() {
            store.trim();
        }
    });
}

/// Returns the UTF-8 JSON length. Copies the JSON when the output buffer fits.
///
/// # Safety
/// A non-null `out` must be writable for `capacity` bytes.
#[cfg(feature = "debug-probes")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_pictures_stats(out: *mut u8, capacity: usize) -> i32 {
    catch_unwind(|| {
        let Some(store) = STORE.get() else { return -1 };
        let json = store.stats();
        if !out.is_null() && json.len() <= capacity {
            // SAFETY: the caller supplies a writable buffer and the JSON fits.
            unsafe { std::ptr::copy_nonoverlapping(json.as_ptr(), out, json.len()) };
        }
        i32::try_from(json.len()).unwrap_or(-1)
    })
    .unwrap_or(-1)
}

#[cfg(feature = "debug-probes")]
#[unsafe(no_mangle)]
pub extern "C" fn bale_core_pictures_clear() {
    let _ = catch_unwind(|| {
        if let Some(store) = STORE.get() {
            store.clear();
        }
    });
}
