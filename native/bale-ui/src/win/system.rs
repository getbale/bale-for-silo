//! The UI thread's queue, the process clock and the process's end.

use std::sync::{Mutex, PoisonError};

use windows::System::{DispatcherQueue, DispatcherQueueHandler, DispatcherQueuePriority};
use windows::Win32::Foundation::FILETIME;
use windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes, TerminateProcess};

use crate::log;

/// Posts work to the thread a window runs on, a CoreWindow's or a XAML app's.
#[derive(Clone)]
pub struct UiThread(DispatcherQueue);

impl UiThread {
    /// The calling thread.
    pub fn current() -> windows_core::Result<Self> {
        DispatcherQueue::GetForCurrentThread().map(Self)
    }

    /// Runs `work` after the input already waiting.
    pub fn post_idle(&self, work: impl FnOnce() + Send + 'static) {
        self.run(DispatcherQueuePriority::Low, work);
    }

    /// Runs `work` in turn with input.
    pub fn post(&self, work: impl FnOnce() + Send + 'static) {
        self.run(DispatcherQueuePriority::Normal, work);
    }

    /// Runs `work` before input and everything else waiting: as soon as the thread is free.
    pub fn post_urgent(&self, work: impl FnOnce() + Send + 'static) {
        self.run(DispatcherQueuePriority::High, work);
    }

    fn run(&self, priority: DispatcherQueuePriority, work: impl FnOnce() + Send + 'static) {
        let work = Mutex::new(Some(work));
        let handler = DispatcherQueueHandler::new(move || {
            let work = work.lock().unwrap_or_else(PoisonError::into_inner).take();
            if let Some(work) = work {
                work();
            }
            Ok(())
        });
        match self.0.TryEnqueueWithPriority(priority, &handler) {
            Ok(true) => {}
            Ok(false) => log::write("the UI thread takes no more work"),
            Err(error) => log::write(&format!("TryEnqueue failed: {error}")),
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
    /// Drop shadows on drawn surfaces, and an estimate of what the compositor holds for them: the mask and the
    /// blurred result, each the surface grown by the blur on every side, at 4 bytes a pixel.
    pub shadows: usize,
    pub shadow_bytes: usize,
}

/// When the system created this process, and now, in 100 ns ticks since 1601.
fn process_times() -> Option<(u64, u64)> {
    let (mut created, mut unused) = (FILETIME::default(), [FILETIME::default(); 3]);
    let [exit, kernel, user] = &mut unused;
    // SAFETY: every pointer is to a live local; the pseudo handle needs no closing.
    let now = unsafe {
        GetProcessTimes(GetCurrentProcess(), &mut created, exit, kernel, user).ok()?;
        GetSystemTimeAsFileTime()
    };
    let ticks = |t: FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
    Some((ticks(created), ticks(now)))
}

/// Milliseconds since the system created this process.
pub fn ms_since_process_start() -> f64 {
    process_times().map_or(0.0, |(created, now)| {
        now.saturating_sub(created) as f64 / 10_000.0
    })
}

/// When the system created this process, in milliseconds since 1970.
pub fn process_created_unix_ms() -> Option<u64> {
    const UNIX_EPOCH_TICKS: u64 = 116_444_736_000_000_000;
    let (created, _) = process_times()?;
    Some(created.checked_sub(UNIX_EPOCH_TICKS)? / 10_000)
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
