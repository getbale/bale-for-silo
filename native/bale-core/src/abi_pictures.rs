//! Picture-cache ABI. Callback paths are borrowed until the callback returns.

use crate::catalog::address::Address;
use crate::pictures::Store;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

static STORE: OnceLock<Arc<Store>> = OnceLock::new();

type Done = unsafe extern "C" fn(*mut std::ffi::c_void, *const u8, usize);

struct Callback {
    done: Done,
    context: usize,
}

impl Callback {
    fn call(self, path: Option<&Path>, status: u16) {
        let (bytes, len) = path
            .and_then(Path::to_str)
            .map_or((std::ptr::null(), usize::from(status)), |path| {
                (path.as_ptr(), path.len())
            });
        // SAFETY: the caller keeps its context and callback alive until completion.
        unsafe { (self.done)(self.context as *mut _, bytes, len) }
    }
}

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

/// Returns 1 for a synchronous hit, 0 for a queued callback, -404 or -410 for
/// a remembered missing picture, or -1 for an unusable request.
/// When a callback path is null, its length is the HTTP error status or zero.
/// Paths are UTF-8 byte sequences without a terminating NUL.
///
/// # Safety
/// Input lengths must describe valid readable buffers. The output buffer and length
/// must be writable and disjoint from each other and the inputs. The callback and its
/// context must remain valid until it returns, and the callback must not unwind.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_pictures_get(
    url: *const u8,
    url_len: usize,
    identity: *const u8,
    identity_len: usize,
    done: Option<Done>,
    context: *mut std::ffi::c_void,
    path_out: *mut u8,
    capacity: usize,
    path_len: *mut usize,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        if path_out.is_null() || path_len.is_null() || capacity == 0 {
            return -1;
        }
        // SAFETY: the caller provides the writable length.
        unsafe { path_len.write(0) };
        // SAFETY: the caller supplies both readable buffers.
        let (Some(url), Some(identity)) =
            (unsafe { (input(url, url_len), input(identity, identity_len)) })
        else {
            return -1;
        };
        let (Some(store), Some(done)) = (STORE.get(), done) else {
            return -1;
        };
        let callback = Callback {
            done,
            context: context as usize,
        };
        store.get(
            url,
            identity,
            Box::new(move |path, status| callback.call(path, status)),
            |path| {
                let Some(path) = path.to_str().filter(|path| path.len() <= capacity) else {
                    return false;
                };
                // SAFETY: both outputs are writable and disjoint, and the path fits.
                unsafe {
                    std::ptr::copy_nonoverlapping(path.as_ptr(), path_out, path.len());
                    path_len.write(path.len());
                }
                true
            },
        )
    }))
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
