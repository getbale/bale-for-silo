//! The film's picture on the page: the engine's swap chain in a visual of the page's.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use windows::UI::Composition::{CompositionStretch, ContainerVisual};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::WinRT::Composition::ICompositorInterop;
use windows_core::Interface;
use windows_numerics::Vector2;

use super::shared::{Shared, lock};

thread_local! {
    /// Where the open films show themselves, by their numbers. The visuals are the UI thread's.
    static PLACES: RefCell<HashMap<u64, ContainerVisual>> = RefCell::default();
}

/// Longer than any work of the UI thread's.
const PATIENCE: Duration = Duration::from_secs(5);
const S_OK: i32 = 0;
const E_POINTER: i32 = 0x8000_4003_u32.cast_signed();
const E_UNEXPECTED: i32 = 0x8000_FFFF_u32.cast_signed();
const E_ABORT: i32 = 0x8000_4004_u32.cast_signed();

/// UI thread. The film is as large as `place` has room for, whatever size the page gives it, and in its middle.
pub fn show_in(film: u64, place: ContainerVisual) {
    PLACES.with_borrow_mut(|places| places.insert(film, place));
}

/// UI thread. What is still on its way to the page doesn't arrive. The last picture stays until the page takes its visual
/// away.
pub fn let_go(film: u64) {
    PLACES.with_borrow_mut(|places| places.remove(&film));
}

/// Shows the swap chain alone in `place`. The compositor opens the surface for itself, so the handle is only borrowed.
fn put(place: &ContainerVisual, handle: HANDLE) -> windows_core::Result<()> {
    let compositor = place.Compositor()?;
    let interop: ICompositorInterop = compositor.cast()?;
    // SAFETY: the handle is a swap chain's and open for this call, as `attach`'s caller promised.
    let surface = unsafe { interop.CreateCompositionSurfaceForHandle(handle) }?;
    let brush = compositor.CreateSurfaceBrushWithSurface(&surface)?;
    // The swap chain is only as large as the picture: around it stays what is behind the place.
    brush.SetStretch(CompositionStretch::Uniform)?;
    brush.SetSnapToPixels(true)?;
    let video = compositor.CreateSpriteVisual()?;
    video.SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 1.0 })?;
    video.SetBrush(&brush)?;
    let shown = place.Children()?;
    shown.RemoveAll()?;
    shown.InsertAtTop(&video)
}

/// What [`attach`] needs to know.
pub struct Attaching {
    film: Arc<Shared>,
}

impl Attaching {
    pub fn new(film: &Arc<Shared>) -> Self {
        Self {
            film: Arc::clone(film),
        }
    }

    fn attach(&self, handle: isize) -> i32 {
        let (sends, answer) = channel();
        let gives_up = sends.clone();
        self.film.cancel.when_cancelled(move || {
            let _ = gives_up.send(E_ABORT);
        });
        // The handle is lent for this call only, so it is taken back before the call ends.
        let lent = Arc::new(Mutex::new(Some(handle)));
        let (taken, film) = (Arc::clone(&lent), self.film.number);
        self.film.urgently_on_ui_thread(move || {
            let handle = lock(&taken);
            let place = PLACES.with_borrow(|places| places.get(&film).cloned());
            // The handle is open while the lock is held.
            let answer = match (*handle, place) {
                (Some(handle), Some(place)) => put(&place, HANDLE(handle as *mut c_void))
                    .map_or_else(|error| error.code().0, |()| S_OK),
                _ => E_POINTER,
            };
            let _ = sends.send(answer);
        });
        let answer = answer.recv_timeout(PATIENCE).unwrap_or(E_UNEXPECTED);
        *lock(&lent) = None;
        answer
    }
}

/// The engine's callback, on the thread that opens it: puts its swap chain on the page.
///
/// # Safety
/// `context` is an [`Attaching`] that lives until this returns, and `handle` a swap chain's that is open until then.
pub unsafe extern "C" fn attach(context: *mut c_void, handle: isize) -> i32 {
    // SAFETY: the caller's promise.
    let attaching = unsafe { &*context.cast::<Attaching>() };
    catch_unwind(AssertUnwindSafe(|| attaching.attach(handle))).unwrap_or(E_UNEXPECTED)
}
