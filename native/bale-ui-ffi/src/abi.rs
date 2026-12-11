use std::cell::RefCell;
use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::Once;
use std::time::Instant;

use serde_json::{Value, json};
use ui::input::{Action, HoldGate};
use ui::log;
use ui::win::home::{self, HomeView};
use ui::win::{UiThread, ms_since_process_start, picture_workers, sample};
use windows::UI::Composition::{Compositor, ContainerVisual};
use windows_core::{IInspectable, Interface, Result};
use windows_numerics::Vector3;

use crate::{Reply, reply};

/// Bumped whenever an export's signature or meaning changes; C# refuses a mismatched DLL.
const ABI_VERSION: u32 = 1;

const OK: i32 = 0;
const E_UNEXPECTED: i32 = 0x8000_FFFF_u32 as i32;
const E_INVALIDARG: i32 = 0x8007_0057_u32 as i32;
const E_POINTER: i32 = 0x8000_4003_u32 as i32;
/// The handle's page is closed.
const E_HANDLE: i32 = 0x8007_0006_u32 as i32;
/// Another page is open: there is one at a time.
const E_ILLEGAL_STATE: i32 = 0x8000_000E_u32 as i32;

/// How many of the newest keys' times are kept.
const KEY_TIMES: usize = 1000;

struct Open {
    handle: u64,
    /// The page's parent visual, inside the host's container: it turns the page's physical pixels into the host's units.
    root: ContainerVisual,
    container: ContainerVisual,
    gate: HoldGate,
    /// When the page was asked for, in milliseconds since the process started, and how long the call took.
    asked: f64,
    open_ms: f32,
    /// UI-thread milliseconds of each key that did something.
    key_ms: Vec<f32>,
}

impl Drop for Open {
    fn drop(&mut self) {
        if let Err(error) = self
            .container
            .Children()
            .and_then(|children| children.Remove(&self.root))
        {
            log::write(&format!("the host's container: {error}"));
        }
    }
}

/// The calling thread's page, and how many there have been.
#[derive(Default)]
struct State {
    open: Option<Open>,
    opened: u64,
    closed: u64,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}

/// Runs an export. A panic ends the page.
fn guard(what: &str, work: impl FnOnce() -> i32) -> i32 {
    catch_unwind(AssertUnwindSafe(work)).unwrap_or_else(|_| {
        log::write(&format!("{what} panicked"));
        let _ = catch_unwind(close);
        E_UNEXPECTED
    })
}

/// Runs `work` on the state of `handle`'s page, if that is still there.
fn page(handle: u64, what: &str, work: impl FnOnce(&mut Open) -> i32) -> i32 {
    guard(what, || {
        STATE.with_borrow_mut(|state| match &mut state.open {
            Some(open) if open.handle == handle && home::installed() => work(open),
            _ => E_HANDLE,
        })
    })
}

/// Runs `work` on the page. It may be gone afterwards: `home::with` closes one that panics.
fn view(what: &str, work: impl FnOnce(&mut HomeView) -> Result<()>) -> i32 {
    if home::with(what, work).is_some() {
        OK
    } else {
        E_UNEXPECTED
    }
}

fn close() {
    home::uninstall();
    // Dropped outside the borrow.
    let open = STATE.with_borrow_mut(|state| {
        let open = state.open.take();
        state.closed += u64::from(open.is_some());
        open
    });
    drop(open);
}

/// The size in physical pixels, if the host's numbers make one.
fn pixels(width: f32, height: f32, scale: f32) -> Option<(f32, f32)> {
    let size = ((width * scale).round(), (height * scale).round());
    // Also false for NaN and infinities.
    let sane = |v: f32| (1.0..=16_384.0).contains(&v);
    (sane(size.0) && sane(size.1) && (0.1..=16.0).contains(&scale)).then_some(size)
}

fn to_host_units(root: &ContainerVisual, scale: f32) -> Result<()> {
    root.SetScale(Vector3 {
        X: 1.0 / scale,
        Y: 1.0 / scale,
        Z: 1.0,
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_abi_version() -> u32 {
    ABI_VERSION
}

/// Opens the Home page in `container`, at `width` x `height` of the host's units, each `scale` physical pixels.
/// `assets`: the folder with `Fonts` and `RustHome`, in UTF-8. Call `bale_ui_close` with the handle.
///
/// # Safety
/// `compositor` and `container` are the XAML window's `Compositor` and a `ContainerVisual` of it, as `IInspectable`
/// pointers that live through the call; `assets` points to `assets_length` bytes; `handle` is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_open(
    compositor: *mut c_void,
    container: *mut c_void,
    width: f32,
    height: f32,
    scale: f32,
    assets: *const u8,
    assets_length: usize,
    handle: *mut u64,
) -> i32 {
    static HOOK: Once = Once::new();
    HOOK.call_once(log::install_panic_hook);
    if compositor.is_null() || container.is_null() || assets.is_null() || handle.is_null() {
        return E_POINTER;
    }
    guard("open", || {
        // SAFETY: non-null and, as the caller promises, live through this call; only borrowed here.
        let (compositor, container) = unsafe {
            (
                IInspectable::from_raw_borrowed(&compositor),
                IInspectable::from_raw_borrowed(&container),
            )
        };
        // SAFETY: the caller's promise.
        let assets = unsafe { std::slice::from_raw_parts(assets, assets_length) };
        let (Some(compositor), Some(container), Ok(assets), Some(size)) = (
            compositor,
            container,
            std::str::from_utf8(assets),
            pixels(width, height, scale),
        ) else {
            return E_INVALIDARG;
        };
        if STATE.with_borrow(|state| state.open.is_some()) {
            if home::installed() {
                return E_ILLEGAL_STATE;
            }
            // A panic ended that page.
            close();
        }
        match open(compositor, container, size, scale, Path::new(assets)) {
            Ok(opened) => {
                // SAFETY: checked non-null; writable as the caller promises.
                unsafe { handle.write(opened) };
                OK
            }
            Err(error) => {
                log::write(&format!("no page: {error}"));
                error.code().0
            }
        }
    })
}

fn open(
    compositor: &IInspectable,
    container: &IInspectable,
    size: (f32, f32),
    scale: f32,
    assets: &Path,
) -> Result<u64> {
    let (asked, started) = (ms_since_process_start(), Instant::now());
    let compositor: Compositor = compositor.cast()?;
    let container: ContainerVisual = container.cast()?;
    let root = compositor.CreateContainerVisual()?;
    to_host_units(&root, scale)?;
    let view = HomeView::new(
        &compositor,
        &root,
        size,
        &assets.join("Fonts"),
        UiThread::current()?,
        sample::home(&assets.join("RustHome"), false),
    )?;
    container.Children()?.InsertAtTop(&root)?;
    home::install(view);
    log::write(&format!("page opened: {size:?} at {scale}"));
    STATE.with_borrow_mut(|state| {
        state.opened += 1;
        state.open = Some(Open {
            handle: state.opened,
            root,
            container,
            gate: HoldGate::default(),
            asked,
            open_ms: started.elapsed().as_secs_f32() * 1000.0,
            key_ms: Vec::new(),
        });
        Ok(state.opened)
    })
}

/// A key as XAML reports it: `KeyRoutedEventArgs.OriginalKey`, down or up, and whether it repeats. Returns a [`Reply`].
#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_key(handle: u64, key: i32, is_down: i32, is_repeat: i32) -> i32 {
    page(handle, "key", |open| {
        let Some(action) = Action::from_key(key) else {
            return Reply::NotHandled as i32;
        };
        let now = ms_since_process_start() as u64;
        if is_down == 0 || !open.gate.accept(action, is_repeat != 0, now) {
            return Reply::Handled as i32;
        }
        let started = Instant::now();
        let Some(changed) = home::with("key", |view| view.input(action)) else {
            return E_UNEXPECTED;
        };
        if changed {
            if open.key_ms.len() == KEY_TIMES {
                open.key_ms.remove(0);
            }
            open.key_ms.push(started.elapsed().as_secs_f32() * 1000.0);
        }
        reply(action == Action::Up, action == Action::Back, changed) as i32
    })
}

/// The host's focus came to the page (non-zero) or left it.
#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_focus(handle: u64, focused: i32) -> i32 {
    page(handle, "focus", |_| {
        view("focus", |view| view.set_active(focused != 0))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_resize(handle: u64, width: f32, height: f32, scale: f32) -> i32 {
    page(handle, "resize", |open| {
        let Some(size) = pixels(width, height, scale) else {
            return E_INVALIDARG;
        };
        if let Err(error) = to_host_units(&open.root, scale) {
            return error.code().0;
        }
        view("resize", |view| view.resize(size))
    })
}

/// The app is being suspended: gives back what the driver caches.
#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_suspend(handle: u64) -> i32 {
    page(handle, "suspend", |_| {
        view("suspend", |view| {
            view.trim();
            Ok(())
        })
    })
}

/// The app is back: the page draws itself again if its graphics device went meanwhile.
#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_resume(handle: u64) -> i32 {
    page(handle, "resume", |_| {
        view("resume", |view| {
            view.check_device();
            Ok(())
        })
    })
}

/// Measurements as UTF-8 JSON, of the page if `handle` is an open one's. Give the text back to `bale_ui_free`.
///
/// # Safety
/// `text` and `length` are writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_stats(handle: u64, text: *mut *mut u8, length: *mut usize) -> i32 {
    if text.is_null() || length.is_null() {
        return E_POINTER;
    }
    guard("stats", || {
        let json = stats(handle).to_string().into_bytes().into_boxed_slice();
        // SAFETY: checked non-null; writable as the caller promises.
        unsafe {
            length.write(json.len());
            text.write(Box::into_raw(json).cast());
        }
        OK
    })
}

/// Frees `bale_ui_stats`'s text. From any thread.
///
/// # Safety
/// `text` and `length` are what one `bale_ui_stats` call wrote, not freed yet, or `text` is null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_free(text: *mut u8, length: usize) {
    if !text.is_null() {
        // SAFETY: the box `bale_ui_stats` gave away, which had `length` bytes.
        drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(text, length)) });
    }
}

/// Closes the page. A second call, or a stale handle, does nothing.
#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_close(handle: u64) -> i32 {
    guard("close", || {
        if STATE.with_borrow(|state| state.open.as_ref().is_some_and(|o| o.handle == handle)) {
            close();
            log::write("page closed");
        }
        OK
    })
}

fn stats(handle: u64) -> Value {
    STATE.with_borrow(|state| {
        let open = state.open.as_ref().filter(|open| open.handle == handle);
        let lines = log::lines();
        json!({
            "opened": state.opened,
            "closed": state.closed,
            // Two while a page is open.
            "picture_workers": picture_workers(),
            "page": open.and_then(page_stats),
            "log": lines[lines.len().saturating_sub(20)..],
        })
    })
}

fn page_stats(open: &Open) -> Option<Value> {
    let (at, memory, gpu, startup) = home::with("stats", |view| {
        Ok((
            view.place(),
            view.memory(),
            view.gpu_memory()?,
            view.startup(),
        ))
    })?;
    let since = |ms: Option<f64>| ms.map(|ms| ms - open.asked);
    let mut keys = open.key_ms.clone();
    keys.sort_by(f32::total_cmp);
    Some(json!({
        "row": at.row,
        "column": at.column,
        "zone": format!("{:?}", at.zone),
        "pending_pictures": at.pending,
        "realised_cards": at.realised_cards,
        "surfaces": memory.surfaces,
        "surface_bytes": memory.surface_bytes,
        "process_gpu_bytes": gpu.usage,
        "process_gpu_budget_bytes": gpu.budget,
        // Since the page was asked for.
        "open_call_ms": open.open_ms,
        "first_commit_ms": since(startup.first_commit),
        "all_visible_pictures_ms": since(startup.all_pictures),
        "key_ui_thread_ms": {
            "count": keys.len(),
            "p50": keys.get(keys.len() / 2),
            "max": keys.last(),
        },
    }))
}
