//! The memory that `mem-pressure` takes and watches, and what the system says of it.

use std::alloc::{GlobalAlloc, Layout, System};
use std::ffi::c_void;
use std::ptr::{NonNull, null_mut};
use std::sync::LazyLock;
use std::thread;
use std::time::Duration;

use bale_app::debug_server::memory::AppMemory;
use bale_app::debug_server::memory_pressure::{
    Graphics, Machine, Pressure, Probe, Segment, Step, log_watching,
};
use ui::win::ms_since_process_start;
use windows::Foundation::EventHandler;
use windows::System::MemoryManager;
use windows::Win32::System::LibraryLoader::{LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows_core::{Ref, w};

use crate::app_log;
use crate::gpu_layer::Missing;
use crate::gpu_library::{export, library};
use crate::gpu_probes::{MEMPROBE_ABI, MemprobeFunctions, ProbeSample, ProbeSegment};

pub static PRESSURE: LazyLock<Pressure> = LazyLock::new(Pressure::default);
const PAGE: usize = 4096;
/// Between two looks at the app's memory while something is held.
const WATCH: Duration = Duration::from_millis(500);
/// .NET's words for a library or a function that isn't there: scripts have always read them.
const NO_LIBRARY: i32 = 0x8013_1524_u32.cast_signed();
const NO_FUNCTION: i32 = 0x8013_1523_u32.cast_signed();
const WRONG_VERSION: i32 = 0x8013_1509_u32.cast_signed();

/// The Xbox that this runs on.
pub struct Here;

impl Machine for Here {
    fn log(&self, line: &str) {
        app_log::info(line);
    }

    fn now_ms(&self) -> u64 {
        ms_since_process_start() as u64
    }

    fn app_memory(&self) -> Result<AppMemory, i32> {
        let read = || {
            Ok(AppMemory {
                usage: MemoryManager::AppMemoryUsage()?,
                limit: MemoryManager::AppMemoryUsageLimit()?,
                level: MemoryManager::AppMemoryUsageLevel()?.0,
            })
        };
        read().map_err(|error: windows_core::Error| error.code().0)
    }

    fn hold_block(&self, bytes: u64) -> Option<Box<dyn Send>> {
        Some(Box::new(Block::touched(usize::try_from(bytes).ok()?)?))
    }

    fn open_probe(&self, graphics: Graphics) -> Result<Box<dyn Probe>, i32> {
        let library =
            library(c"bale_memprobe_abi_version", MEMPROBE_ABI).map_err(
                |missing| match missing {
                    Missing::Library => NO_LIBRARY,
                    Missing::Function => NO_FUNCTION,
                    Missing::Abi(_) => WRONG_VERSION,
                },
            )?;
        // SAFETY: the library is bale_gpu.dll, in the version whose functions these are.
        let functions = unsafe { MemprobeFunctions::find(|name| export(library, name)) };
        let functions = functions.ok_or(NO_FUNCTION)?;
        let (api, module) = match graphics {
            Graphics::D3d11 => (11, null_mut()),
            Graphics::D3d12 => (12, d3d12()?),
        };
        let mut handle = null_mut();
        // SAFETY: the module is that of Direct3D 12, 11 needs none, and the handle is written before the call returns.
        let hr = unsafe { (functions.bale_memprobe_create)(api, module, &mut handle) };
        let probe = GpuProbe { functions, handle };
        if hr < 0 {
            return Err(hr);
        }
        Ok(Box::new(probe))
    }

    fn watch_pressure(&self) {
        let watches = thread::Builder::new()
            .name("memory pressure".to_owned())
            .spawn(|| {
                while {
                    thread::sleep(WATCH);
                    PRESSURE.look(&Self)
                } {}
            });
        if let Err(error) = watches {
            let hr = error.raw_os_error().unwrap_or_default();
            app_log::info(&format!("Memory pressure: watch failed hr=0x{hr:08X}"));
        }
    }
}

/// Memory that Bale's own heap doesn't count: it stands for that of the system and of others.
struct Block {
    begins: NonNull<u8>,
    layout: Layout,
}

// SAFETY: nobody but the block uses its memory.
unsafe impl Send for Block {}

impl Block {
    /// Each page is written, so that it is this program's alone and in memory.
    fn touched(bytes: usize) -> Option<Self> {
        let layout = Layout::from_size_align(bytes, 16).ok()?;
        if bytes == 0 {
            return None;
        }
        // SAFETY: the layout has a size.
        let begins = NonNull::new(unsafe { System.alloc_zeroed(layout) })?;
        for page in (0..bytes).step_by(PAGE) {
            // SAFETY: within the block that was just allocated.
            unsafe { begins.as_ptr().add(page).write_volatile(0xA5) };
        }
        Some(Self { begins, layout })
    }
}

impl Drop for Block {
    fn drop(&mut self) {
        // SAFETY: allocated by the same allocator with this layout, and freed once.
        unsafe { System.dealloc(self.begins.as_ptr(), self.layout) };
    }
}

/// Direct3D 12's library, which stays from its first use on.
fn d3d12() -> Result<*mut c_void, i32> {
    // SAFETY: a system library, from the system's folder.
    let library = unsafe { LoadLibraryExW(w!("d3d12.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) };
    library
        .map(|library| library.0)
        .map_err(|error| error.code().0)
}

struct GpuProbe {
    functions: MemprobeFunctions,
    handle: *mut c_void,
}

// SAFETY: the probe's device takes calls from any thread, one at a time, which `&mut self` sees to.
unsafe impl Send for GpuProbe {}

impl Probe for GpuProbe {
    fn step(&mut self, bytes: u64) -> Step {
        let mut sample = ProbeSample::default();
        // SAFETY: the handle is a probe's until it is dropped, and the sample is written before the call returns.
        let hresult =
            unsafe { (self.functions.bale_memprobe_step)(self.handle, bytes, &mut sample) };
        Step {
            hresult,
            stage: sample.stage,
            removed: sample.removed_hr,
            bytes: sample.bytes,
            copy_ms: sample.copy_ms,
            local: segment(&sample.local),
            non_local: segment(&sample.non_local),
        }
    }
}

fn segment(read: &ProbeSegment) -> Segment {
    Segment {
        budget: read.budget,
        usage: read.usage,
        available: read.available,
        reservation: read.reservation,
        hresult: read.hr,
    }
}

impl Drop for GpuProbe {
    fn drop(&mut self) {
        // SAFETY: the function takes null, and a probe's handle once.
        unsafe { (self.functions.bale_memprobe_destroy)(self.handle) };
    }
}

/// The log has what the system says of the app's memory from now on. Once.
pub fn watch_events() {
    log_watching(subscribe().map_err(|error| error.code().0), &Here);
}

fn subscribe() -> windows_core::Result<()> {
    for is_up in [true, false] {
        let changes = EventHandler::<windows_core::IInspectable>::new(move |_, _| {
            PRESSURE.level_changes(is_up, &Here);
            Ok(())
        });
        if is_up {
            MemoryManager::AppMemoryUsageIncreased(&changes)?;
        } else {
            MemoryManager::AppMemoryUsageDecreased(&changes)?;
        }
    }
    MemoryManager::AppMemoryUsageLimitChanging(&EventHandler::new(
        |_, change: Ref<windows::System::AppMemoryUsageLimitChangingEventArgs>| {
            let change = change.ok()?;
            PRESSURE.limit_changes(change.OldLimit()?, change.NewLimit()?, &Here);
            Ok(())
        },
    ))?;
    Ok(())
}
