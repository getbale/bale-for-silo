//! The device that Media Foundation draws with. A film holds it until everything of the film that uses it has closed, so
//! that what the device frees then is really free when the next film opens.

use std::ffi::c_void;
use std::sync::{Arc, Mutex};

use windows::Foundation::TypedEventHandler;
use windows::Media::Core::MediaStreamSource;
use windows_core::Interface;

use super::gpu::{DeviceFunctions, LIFECYCLE_ABI};
use super::shared::{Shared, lock};
use crate::gpu_library::{export, library};

/// A reference to the device, given back when it is dropped.
pub struct RendererDevice {
    device: *mut c_void,
    functions: DeviceFunctions,
}

// SAFETY: a counted reference, which any thread may give back. Nothing is drawn with it.
unsafe impl Send for RendererDevice {}

impl Drop for RendererDevice {
    fn drop(&mut self) {
        // SAFETY: the reference that `hold` got.
        unsafe { (self.functions.bale_gpu_media_device_release)(self.device) };
    }
}

fn hold(film: &Shared, source: &MediaStreamSource) -> Option<RendererDevice> {
    let library = library(c"bale_gpu_lifecycle_abi_version", LIFECYCLE_ABI).ok()?;
    // SAFETY: the library is bale_gpu.dll, in the version whose functions these are.
    let functions = unsafe { DeviceFunctions::find(|name| export(library, name)) }?;
    let mut device = std::ptr::null_mut();
    // SAFETY: a live source, and a place for the answer.
    let answer = unsafe { (functions.bale_gpu_media_device_hold)(source.as_raw(), &mut device) };
    if answer < 0 {
        film.log(&format!("player: hold renderer device hr=0x{answer:08X}"));
    }
    (!device.is_null()).then_some(RendererDevice { device, functions })
}

#[derive(Default)]
struct Held {
    device: Option<RendererDevice>,
    is_over: bool,
}

/// Waits for the source to start, which is when it knows the device. At the film's end it may have forgotten it already.
pub struct DeviceHold {
    film: Arc<Shared>,
    source: MediaStreamSource,
    starting: i64,
    held: Arc<Mutex<Held>>,
}

impl DeviceHold {
    pub fn new(film: &Arc<Shared>, source: &MediaStreamSource) -> windows_core::Result<Self> {
        let held = Arc::<Mutex<Held>>::default();
        let (holds, holder) = (Arc::clone(&held), Arc::downgrade(film));
        let starts = move |source: windows_core::Ref<MediaStreamSource>,
                           _: windows_core::Ref<_>| {
            let mut held = lock(&holds);
            if held.device.is_none()
                && !held.is_over
                && let (Some(film), Some(source)) = (holder.upgrade(), source.as_ref())
            {
                held.device = hold(&film, source);
            }
            Ok(())
        };
        Ok(Self {
            film: Arc::clone(film),
            starting: source.Starting(&TypedEventHandler::new(starts))?,
            source: source.clone(),
            held,
        })
    }

    /// Before the engine closes. The source tells of its device no more.
    pub fn take(self) -> Option<RendererDevice> {
        let device = {
            let mut held = lock(&self.held);
            held.is_over = true;
            held.device.take()
        };
        let device = device.or_else(|| hold(&self.film, &self.source));
        if let Err(error) = self.source.RemoveStarting(self.starting) {
            let code = error.code().0;
            self.film.log(&format!(
                "player resources: detach renderer device hr=0x{code:08X}"
            ));
        }
        device
    }
}
