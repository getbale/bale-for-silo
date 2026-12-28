//! Who has the app's memory: what `mem` asks of .NET, of the Xbox and of Bale's libraries.

use std::sync::OnceLock;

use bale_app::debug_server::answer::Answer;
use bale_app::debug_server::memory::{Counts, Entry, Managed, XboxMemory};
use bale_app::debug_server::request::Request;
use bale_app::film_measures::picture_memory::Change;
use serde::Deserialize;
use windows::Win32::System::LibraryLoader::LoadPackagedLibrary;
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessHandleCount};
use windows::Win32::System::WinRT::RoGetActivationFactory;
use windows_core::{HRESULT, HSTRING, IUnknown, IUnknown_Vtbl, interface, w};

use super::host::Host;
use crate::abi::program::films;
use crate::console;
use crate::gpu_layer::{Export, Missing};
use crate::gpu_library::{export, library};
use crate::gpu_probes::{CountFunctions, LEDGER_ABI, LedgerEntry, LedgerFunctions};

/// bale_gpu has fewer kinds.
const KINDS: usize = 64;

/// What the C# side says of .NET.
#[derive(Deserialize)]
struct Net {
    heap: u64,
    heap_size: u64,
    committed: u64,
    fragmented: u64,
    collections: [u32; 3],
    idle_releases: u32,
}

/// `collects`: first, .NET collects everything and runs its finalizers.
pub fn managed(host: Option<Host>, collects: bool) -> Result<Option<Managed>, Answer> {
    let Some(host) = host else {
        return Ok(None);
    };
    let query = if collects { "?gc=1" } else { "" };
    let request = Request::read(&format!("GET /managed-memory{query} HTTP/1.1"));
    let answer = request.map(|request| host.ask(&request));
    let answer = answer.ok_or_else(Answer::panicked)?;
    if !answer.is_ok() {
        return Err(answer);
    }
    let net: Net = serde_json::from_slice(&answer.body).map_err(|_| Answer::panicked())?;
    Ok(Some(Managed {
        heap: net.heap,
        heap_size: net.heap_size,
        committed: net.committed,
        fragmented: net.fragmented,
        collections: net.collections,
        idle_releases: net.idle_releases,
    }))
}

pub fn handles() -> Option<u32> {
    let mut handles = 0;
    // SAFETY: the pseudo handle needs no closing, and the count is written before the call returns.
    let counted = unsafe { GetProcessHandleCount(GetCurrentProcess(), &mut handles) };
    counted.is_ok().then_some(handles)
}

pub fn counts() -> Counts {
    let gpu = count_functions();
    let mut devices = (0, 0);
    if let Some(gpu) = &gpu {
        // SAFETY: both numbers are writable.
        unsafe { (gpu.bale_gpu_device_release_counts)(&mut devices.0, &mut devices.1) };
    }
    Counts {
        devices,
        handles: handles(),
        idle_releases: films::idle_releases(),
        trimmed: films::counts(),
        is_rav1g_warm: console::here().is_some_and(console::Console::is_rav1g_warm),
        core: Some(bale_core::heap_bytes()),
        // SAFETY: the function takes nothing and only reads a number.
        gpu: gpu.map(|gpu| unsafe { (gpu.bale_gpu_debug_heap_bytes)() }),
        ffmpeg: ffmpeg_heap(),
    }
}

fn count_functions() -> Option<CountFunctions> {
    static FOUND: OnceLock<Option<CountFunctions>> = OnceLock::new();
    *FOUND.get_or_init(|| {
        let library = library(c"bale_mem_abi_version", LEDGER_ABI).ok()?;
        // SAFETY: the library is bale_gpu.dll.
        unsafe { CountFunctions::find(|name| export(library, name)) }
    })
}

/// What Bale's own FFmpeg holds: only that build has the function.
fn ffmpeg_heap() -> Option<u64> {
    static FOUND: OnceLock<Option<unsafe extern "C" fn() -> u64>> = OnceLock::new();
    let read = FOUND.get_or_init(|| {
        // SAFETY: a library of this package. It stays loaded until the process ends.
        let library = unsafe { LoadPackagedLibrary(w!("avutil-61.dll"), None) }.ok()?;
        let read = export(library, c"av_bale_heap_bytes")?;
        // SAFETY: the function of that name takes nothing and answers a number.
        Some(unsafe { std::mem::transmute::<Export, unsafe extern "C" fn() -> u64>(read) })
    });
    // SAFETY: a function of a library that stays loaded; it only reads a number.
    read.map(|read| unsafe { read() })
}

fn ledger_functions() -> Result<LedgerFunctions, Missing> {
    static FOUND: OnceLock<Result<LedgerFunctions, Missing>> = OnceLock::new();
    *FOUND.get_or_init(|| {
        let library = library(c"bale_mem_abi_version", LEDGER_ABI)?;
        // SAFETY: the library is bale_gpu.dll, in the version whose functions these are.
        unsafe { LedgerFunctions::find(|name| export(library, name)) }.ok_or(Missing::Function)
    })
}

pub fn gpu_ledger() -> Option<Vec<Entry>> {
    let gpu = ledger_functions().ok()?;
    // As many as there can be: a kind that is used for the first time can't come between a count and a reading.
    let mut read = [LedgerEntry::default(); KINDS];
    // SAFETY: there is room for as many entries as are said.
    let count = unsafe { (gpu.bale_mem_snapshot)(read.as_mut_ptr(), KINDS as u32) };
    let entry = |entry: &LedgerEntry| Entry {
        category: entry.category,
        count: entry.count,
        bytes: entry.bytes,
        peak: entry.peak_bytes,
        // SAFETY: the function takes any number and only reads.
        underflows: unsafe { (gpu.bale_mem_underflows)(entry.category) },
    };
    let read = read.iter().take(count as usize);
    Some(read.map(entry).collect())
}

/// Media Foundation's surfaces for the film's picture, by the count's number for them.
const PICTURES: u32 = 32;

pub fn count_picture(change: Change) {
    if let Ok(gpu) = ledger_functions() {
        // SAFETY: the function takes any numbers, at any time.
        unsafe { (gpu.bale_mem_account)(PICTURES, change.bytes, change.surfaces) };
    }
}

pub fn reset_gpu_peaks() -> bool {
    let gpu = ledger_functions();
    // SAFETY: the function takes nothing, and may be called at any time.
    gpu.is_ok_and(|gpu| unsafe {
        (gpu.bale_mem_reset_peaks)();
        true
    })
}

// ---- The Xbox's own count

/// Not in any published metadata: from Microsoft's page "4K video playback for UWP apps on Xbox".
#[interface("dd36a017-b640-45f7-a023-1615cf098923")]
unsafe trait IApplicationResourcesStatics2: IUnknown {
    // IInspectable's, which are never called.
    fn get_iids(&self) -> HRESULT;
    fn get_runtime_class_name(&self) -> HRESULT;
    fn get_trust_level(&self) -> HRESULT;

    fn get_extended_memory_info(&self, info: *mut ExtendedMemoryInfo) -> HRESULT;
}

#[repr(C)]
#[derive(Default)]
struct ExtendedMemoryInfo {
    app_usage: u64,
    app_limit: u64,
    /// The part that only graphics have. Bale has none: an app that plays HEVC has one pool, where textures count too.
    extended_usage: u64,
    extended_limit: u64,
}

pub fn xbox() -> Result<XboxMemory, i32> {
    let class = HSTRING::from("Windows.Xbox.ApplicationModel.ApplicationResources");
    let mut info = ExtendedMemoryInfo::default();
    // SAFETY: the interface is the class's, and the numbers are written before the call returns.
    let read = unsafe {
        RoGetActivationFactory::<IApplicationResourcesStatics2>(&class)
            .and_then(|resources| resources.get_extended_memory_info(&mut info).ok())
    };
    read.map_err(|error| error.code().0)?;
    Ok(XboxMemory {
        general: (info.app_usage, info.app_limit),
        graphics: (info.extended_usage, info.extended_limit),
    })
}
