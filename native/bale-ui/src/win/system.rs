//! The UI thread's dispatcher, the process clock and the process's end.

use std::sync::{Mutex, PoisonError};

use windows::UI::Core::{CoreDispatcher, CoreDispatcherPriority, DispatchedHandler};
use windows::Win32::Foundation::FILETIME;
use windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes, TerminateProcess};

use crate::log;

/// Posts work to the thread of the CoreWindow.
#[derive(Clone)]
pub struct UiThread(CoreDispatcher);

impl UiThread {
    pub fn new(dispatcher: CoreDispatcher) -> Self {
        Self(dispatcher)
    }

    /// Runs `work` after the input already waiting.
    pub fn post_idle(&self, work: impl FnOnce() + Send + 'static) {
        self.run(CoreDispatcherPriority::Low, work);
    }

    /// Runs `work` in turn with input.
    pub fn post(&self, work: impl FnOnce() + Send + 'static) {
        self.run(CoreDispatcherPriority::Normal, work);
    }

    fn run(&self, priority: CoreDispatcherPriority, work: impl FnOnce() + Send + 'static) {
        let work = Mutex::new(Some(work));
        let handler = DispatchedHandler::new(move || {
            let work = work.lock().unwrap_or_else(PoisonError::into_inner).take();
            if let Some(work) = work {
                work();
            }
            Ok(())
        });
        if let Err(error) = self.0.RunAsync(priority, &handler) {
            log::write(&format!("RunAsync failed: {error}"));
        }
    }
}

/// Process memory as the GPU driver sees it: the DXGI local segment.
#[derive(Clone, Copy, Debug, Default)]
pub struct GpuMemory {
    pub usage: u64,
    pub budget: u64,
}

/// The app's drawing surfaces.
#[derive(Clone, Copy, Debug, Default)]
pub struct Memory {
    pub surfaces: usize,
    pub surface_bytes: usize,
}

/// Milliseconds since the system created this process.
pub fn ms_since_process_start() -> f64 {
    let (mut created, mut unused) = (FILETIME::default(), [FILETIME::default(); 3]);
    let [exit, kernel, user] = &mut unused;
    // SAFETY: every pointer is to a live local; the pseudo handle needs no closing.
    let now = unsafe {
        if GetProcessTimes(GetCurrentProcess(), &mut created, exit, kernel, user).is_err() {
            return 0.0;
        }
        GetSystemTimeAsFileTime()
    };
    let ticks = |t: FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
    ticks(now).saturating_sub(ticks(created)) as f64 / 10_000.0
}

/// Ends the process at once. The view's thread keeps Direct3D and composition objects in thread-local values, and
/// their destructors must not run under the loader lock (as FerroUI's UWP host found).
pub fn end_process(code: u32) -> ! {
    // SAFETY: the process handle is the process's own.
    unsafe {
        let _ = TerminateProcess(GetCurrentProcess(), code);
    }
    std::process::abort()
}
