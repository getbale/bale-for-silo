//! What the debug server reads of bale_gpu and has it measure, beside its count of memory (`memory.rs`).

use std::sync::OnceLock;

use bale_app::debug_server::stage_probes::NoGpu;
use bale_app::debug_server::suboverlay::Renderer;
use bale_app::film_measures::{stage_timing, tone_map_peak};
use windows::Win32::Foundation::HMODULE;

use crate::film::gpu::ENGINE_ABI;
use crate::gpu_layer::{Export, Missing};
use crate::gpu_library::{export, library};
use crate::gpu_probes::{
    BenchFunctions, EventFunctions, PeakFunctions, SubtitleEventFunctions,
    SubtitleRendererFunctions, TimingFunctions,
};

const BENCH_BYTES: usize = 16 * 1024;
const EVENT_BYTES: usize = 128 * 1024;
const RENDERER_BYTES: usize = 4 * 1024;

fn gpu() -> Result<HMODULE, NoGpu> {
    library(c"bale_gpu_abi_version", ENGINE_ABI).map_err(|missing| match missing {
        Missing::Function => NoGpu::Function,
        Missing::Library | Missing::Abi(_) => NoGpu::Library,
    })
}

type Exports<'a> = &'a dyn Fn(&std::ffi::CStr) -> Option<Export>;

/// Once for each table, whether or not it is there.
pub(super) fn find<T: Copy>(
    found: &OnceLock<Result<T, NoGpu>>,
    table: impl FnOnce(Exports<'_>) -> Option<T>,
) -> Result<T, NoGpu> {
    *found.get_or_init(|| {
        let library = gpu()?;
        table(&|name| export(library, name)).ok_or(NoGpu::Function)
    })
}

fn timing() -> Result<TimingFunctions, NoGpu> {
    static FOUND: OnceLock<Result<TimingFunctions, NoGpu>> = OnceLock::new();
    // SAFETY: the library is bale_gpu.dll, in the version whose functions these are.
    find(&FOUND, |export| unsafe { TimingFunctions::find(export) })
}

/// The next stages are timed.
pub fn time_stage(is_on: bool) -> Result<(), NoGpu> {
    // SAFETY: it takes any number, at any time.
    match unsafe { (timing()?.bale_tonemap_debug_timing_enable)(is_on.into()) } {
        failed if failed < 0 => Err(NoGpu::Refused(failed)),
        _ => Ok(()),
    }
}

/// Every engine keeps what it says from now on, and the film's own thread writes it to the log (`film/probes.rs`).
pub fn log_engine_events(is_on: bool) -> Result<(), NoGpu> {
    static FOUND: OnceLock<Result<EventFunctions, NoGpu>> = OnceLock::new();
    // SAFETY: the library is bale_gpu.dll, in the version whose functions these are.
    let gpu = find(&FOUND, |export| unsafe { EventFunctions::find(export) })?;
    // SAFETY: it takes any number, at any time.
    match unsafe { (gpu.bale_gpu_engine_notify_log)(is_on.into()) } {
        failed if failed < 0 => Err(NoGpu::Refused(failed)),
        _ => Ok(()),
    }
}

/// None: it is busy, or can't.
pub fn stage_timing() -> Option<stage_timing::Stats> {
    let mut stats = stage_timing::Stats::default();
    // SAFETY: the numbers are writable.
    let read = unsafe { (timing().ok()?.bale_tonemap_debug_timing_read)(&mut stats) };
    (read == 0).then_some(stats)
}

pub fn tone_map_peak() -> Option<tone_map_peak::Info> {
    static FOUND: OnceLock<Result<PeakFunctions, NoGpu>> = OnceLock::new();
    // SAFETY: the library is bale_gpu.dll, in the version whose functions these are.
    let gpu = find(&FOUND, |export| unsafe { PeakFunctions::find(export) }).ok()?;
    let mut info = tone_map_peak::Info::default();
    // SAFETY: the numbers are writable.
    let read = unsafe { (gpu.bale_tonemap_peak_read)(&mut info) };
    (read == 0).then_some(info)
}

/// Takes seconds.
pub fn bench_stage(frames: u32) -> Result<String, NoGpu> {
    static FOUND: OnceLock<Result<BenchFunctions, NoGpu>> = OnceLock::new();
    // SAFETY: the library is bale_gpu.dll, in the version whose functions these are.
    let gpu = find(&FOUND, |export| unsafe { BenchFunctions::find(export) })?;
    Ok(report(BENCH_BYTES, |to, room| {
        // SAFETY: there is room for as many bytes as are said.
        unsafe { (gpu.bale_tonemap_debug_bench)(frames, to, room) }
    }))
}

pub fn subtitle_events(count: u32) -> Result<String, NoGpu> {
    static FOUND: OnceLock<Result<SubtitleEventFunctions, NoGpu>> = OnceLock::new();
    // SAFETY: the library is bale_gpu.dll, in the version whose functions these are.
    let gpu = find(&FOUND, |export| unsafe {
        SubtitleEventFunctions::find(export)
    })?;
    Ok(report(EVENT_BYTES, |to, room| {
        // SAFETY: there is room for as many bytes as are said.
        unsafe { (gpu.bale_sub_debug_bitmap_events)(count, to, room) }
    }))
}

/// What bale_gpu says of its subtitle renderers. `next` draws what is loaded from now on.
pub fn subtitle_renderer(next: Option<Renderer>) -> Result<String, NoGpu> {
    static FOUND: OnceLock<Result<SubtitleRendererFunctions, NoGpu>> = OnceLock::new();
    // SAFETY: the library is bale_gpu.dll, in the version whose functions these are.
    let gpu = find(&FOUND, |export| unsafe {
        SubtitleRendererFunctions::find(export)
    })?;
    let choice = match next {
        None => 0,
        Some(Renderer::Libass) => 1,
        Some(Renderer::AssRs) => 2,
    };
    Ok(report(RENDERER_BYTES, |to, room| {
        // SAFETY: there is room for as many bytes as are said.
        unsafe { (gpu.bale_sub_debug_renderer)(choice, to, room) }
    }))
}

/// The text that `write` puts there, of which it answers the length.
pub(super) fn report(room: usize, write: impl FnOnce(*mut u8, u32) -> u32) -> String {
    let mut text = vec![0; room];
    let written = write(text.as_mut_ptr(), room as u32) as usize;
    String::from_utf8_lossy(&text[..written.min(room)]).into_owned()
}
