//! What bale_gpu.dll, rav1g.dll and FFmpegInteropX.dll answer.

use std::ffi::{CStr, CString, c_void};
use std::ptr::null_mut;

use bale_core::av1_decoder::LIBRARY_EXPORTS;
use bale_core::hardware::{Profile, ProfileError, Report, guid_text};
use bale_core::windows_threads;
use windows::Win32::Foundation::{FreeLibrary, GetLastError, HMODULE};
use windows::Win32::System::LibraryLoader::LoadPackagedLibrary;
use windows_core::w;

use super::{Missing, Rav1gLibrary};
use crate::gpu_layer::{self, Export};
use crate::gpu_library::{export, library};

// What .NET said when a library or a function of it wasn't there. The log still does.
const NO_LIBRARY: i32 = 0x8013_1524_u32 as i32;
const NO_FUNCTION: i32 = 0x8013_1523_u32 as i32;
/// A library of another version.
const E_NOINTERFACE: i32 = 0x8000_4002_u32 as i32;

fn code_of(missing: gpu_layer::Missing) -> i32 {
    match missing {
        gpu_layer::Missing::Library => NO_LIBRARY,
        gpu_layer::Missing::Function => NO_FUNCTION,
        gpu_layer::Missing::Abi(_) => E_NOINTERFACE,
    }
}

/// bale_gpu.dll's stage has one version, and so has everything that came with it later.
const STAGE_ABI: u32 = 1;
const STAGE_VERSION: &CStr = c"bale_tonemap_abi_version";

// ---- The video decoders (native/bale-gpu/src/decode_probe.rs)

#[repr(C)]
#[derive(Clone, Copy)]
struct ProbedProfile {
    id: [u8; 16],
    is_nv12: u8,
    nv12_sizes: u8,
    is_p010: u8,
    p010_sizes: u8,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct ProbedError {
    index: u32,
    has_id: u32,
    id: [u8; 16],
    code: i32,
}

#[repr(C)]
struct Probed {
    abi: u32,
    has_feature_level: u32,
    feature_level: i32,
    has_profile_count: u32,
    profile_count: u32,
    has_error: u32,
    error: i32,
    pad: u32,
    profiles: *const ProbedProfile,
    profiles_length: u32,
    errors_length: u32,
    errors: *const ProbedError,
}

const _: () = assert!(
    size_of::<ProbedProfile>() == 20 && size_of::<ProbedError>() == 28 && size_of::<Probed>() == 56
);

type Trace = unsafe extern "C" fn(u32, u32, *mut c_void);
type Probe = unsafe extern "C" fn(Option<Trace>, *mut c_void, *mut Probed) -> i32;
type Release = unsafe extern "C" fn(*mut Probed);

/// Asks the video hardware on a device of its own, which is gone afterwards.
pub fn decoders(trace: Option<&dyn Fn(u32, u32)>) -> Report {
    match probe(trace) {
        Ok(report) => report,
        Err(code) => Report {
            error: Some(code),
            ..Report::default()
        },
    }
}

fn probe(mut trace: Option<&dyn Fn(u32, u32)>) -> Result<Report, i32> {
    let library = library(c"bale_gpu_decode_probe_abi_version", 1).map_err(code_of)?;
    let probe = export(library, c"bale_gpu_decode_probe").ok_or(NO_FUNCTION)?;
    let release = export(library, c"bale_gpu_decode_probe_release").ok_or(NO_FUNCTION)?;
    // SAFETY: the library is in the version whose functions these are.
    let (probe, release) = unsafe {
        (
            std::mem::transmute::<Export, Probe>(probe),
            std::mem::transmute::<Export, Release>(release),
        )
    };
    let mut found = Probed {
        abi: 0,
        has_feature_level: 0,
        feature_level: 0,
        has_profile_count: 0,
        profile_count: 0,
        has_error: 0,
        error: 0,
        pad: 0,
        profiles: null_mut(),
        profiles_length: 0,
        errors_length: 0,
        errors: null_mut(),
    };
    let hears: Option<Trace> = trace.is_some().then_some(on_step);
    // SAFETY: `found` is writable and `trace` lives through the call, which is the only time `on_step` runs.
    let code = unsafe { probe(hears, (&raw mut trace).cast(), &mut found) };
    // SAFETY: the library's own lists, which last until they are released.
    let (profiles, errors) = unsafe {
        (
            list(found.profiles, found.profiles_length),
            list(found.errors, found.errors_length),
        )
    };
    let report = Report {
        feature_level: (found.has_feature_level != 0).then_some(found.feature_level),
        profile_count: (found.has_profile_count != 0).then_some(found.profile_count),
        profiles: profiles.iter().map(profile).collect(),
        error: if found.has_error != 0 {
            Some(found.error)
        } else {
            (code < 0).then_some(code)
        },
        profile_errors: errors.iter().map(profile_error).collect(),
    };
    // SAFETY: what the library wrote; nothing borrows its lists any more.
    unsafe { release(&mut found) };
    Ok(report)
}

/// # Safety
/// `first` is null, or points to `length` items that live and don't change while the result is used.
unsafe fn list<'a, T>(first: *const T, length: u32) -> &'a [T] {
    if first.is_null() {
        return &[];
    }
    // SAFETY: the caller's promise.
    unsafe { std::slice::from_raw_parts(first, length as usize) }
}

fn profile(probed: &ProbedProfile) -> Profile {
    Profile {
        id: guid_text(probed.id),
        nv12: (probed.is_nv12 != 0).then_some(probed.nv12_sizes),
        p010: (probed.is_p010 != 0).then_some(probed.p010_sizes),
    }
}

fn profile_error(probed: &ProbedError) -> ProfileError {
    ProfileError {
        index: probed.index,
        id: (probed.has_id != 0).then(|| guid_text(probed.id)),
        code: probed.code,
    }
}

/// `context` points to an `Option<&dyn Fn(u32, u32)>`, as [`probe`] gives it.
unsafe extern "C" fn on_step(stage: u32, value: u32, context: *mut c_void) {
    // SAFETY: what `probe` gave, which is still in that call.
    let trace = unsafe { *context.cast::<Option<&dyn Fn(u32, u32)>>() };
    if let Some(trace) = trace {
        // A panic must not get into the library.
        _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| trace(stage, value)));
    }
}

// ---- The tone-map stage and the sound output

pub fn stage_formats() -> Option<u32> {
    let library = library(STAGE_VERSION, STAGE_ABI).ok()?;
    let has = |name| export(library, name).is_some();
    // FFmpegInteropX calls these.
    let is_whole =
        has(c"bale_tonemap_create") && has(c"bale_tonemap_apply") && has(c"bale_tonemap_destroy");
    let formats = export(library, c"bale_tonemap_output_formats");
    is_whole.then(|| {
        formats.map_or(0, |formats| {
            // SAFETY: it takes nothing and answers a number in every version that has it.
            unsafe { std::mem::transmute::<Export, unsafe extern "C" fn() -> u32>(formats)() }
        })
    })
}

pub fn compile_shader(display_width: u32, is_sdr: bool, step: u32) -> i32 {
    type Prepare = unsafe extern "C" fn(u32, u32, u32) -> i32;
    let library = match library(STAGE_VERSION, STAGE_ABI) {
        Ok(library) => library,
        Err(missing) => return code_of(missing),
    };
    let Some(prepare) = export(library, c"bale_tonemap_prepare") else {
        return NO_FUNCTION;
    };
    // SAFETY: the function as every version of the library that has it declares it: three numbers.
    unsafe { std::mem::transmute::<Export, Prepare>(prepare)(display_width, is_sdr.into(), step) }
}

pub fn sound_output() -> i32 {
    // It activates an audio client, which needs a thread that belongs to COM.
    if let Err(error) = windows_threads::join() {
        return error.code().0;
    }
    let library = match library(STAGE_VERSION, STAGE_ABI) {
        Ok(library) => library,
        Err(missing) => return code_of(missing),
    };
    let Some(ask) = export(library, c"bale_gpu_dolby_output") else {
        return NO_FUNCTION;
    };
    // SAFETY: it takes nothing and answers a number.
    unsafe { std::mem::transmute::<Export, unsafe extern "C" fn() -> i32>(ask)() }
}

// ---- rav1g.dll

/// A library that is let go of again.
struct Loaded(HMODULE);

impl Drop for Loaded {
    fn drop(&mut self) {
        // SAFETY: loaded once for this, and nothing of it is used any more.
        _ = unsafe { FreeLibrary(self.0) };
    }
}

pub fn look_at_rav1g() -> Result<Rav1gLibrary, u32> {
    // As FFmpegInteropX does. LoadLibraryEx refused the packaged rav1g.dll on the console (2026-11-26).
    // SAFETY: a library of this package, whose start does nothing by itself.
    let loaded = unsafe { LoadPackagedLibrary(w!("rav1g.dll"), None) };
    let library = loaded.map(Loaded).map_err(|_| {
        // SAFETY: the calling thread's last error, which the failed call has just set.
        unsafe { GetLastError() }.0
    })?;
    let has = |name: &str| CString::new(name).is_ok_and(|name| export(library.0, &name).is_some());
    let missing_export = LIBRARY_EXPORTS.iter().copied().find(|name| !has(name));
    let version = match missing_export {
        None => export(library.0, c"rav1g_abi_version"),
        Some(_) => None,
    };
    let abi_version = version.map(|version| {
        // SAFETY: it answers a constant, and nothing else of the library runs (rav1g's docs/integration.md).
        unsafe { std::mem::transmute::<Export, unsafe extern "C" fn() -> u32>(version)() }
    });
    Ok(Rav1gLibrary {
        missing_export,
        abi_version,
    })
}

/// It returns at once: the work is done on threads of FFmpegInteropX's own, and waits for no film's.
pub fn warm_rav1g(prepare: Option<u32>) -> Result<i32, Missing> {
    // SAFETY: a library of this package. It stays loaded until the process ends.
    let library = unsafe { LoadPackagedLibrary(w!("FFmpegInteropX.dll"), None) }
        .map_err(|_| Missing::Library)?;
    let name = match prepare {
        Some(_) => c"bale_rav1g_prewarm_prepare",
        None => c"bale_rav1g_prewarm",
    };
    let ask = export(library, name).ok_or(Missing::Function)?;
    // SAFETY: the functions as FFmpegInteropX's bale/README.md declares them; it finds rav1g.dll itself.
    Ok(unsafe {
        match prepare {
            Some(bits) => {
                std::mem::transmute::<Export, unsafe extern "C" fn(u32) -> i32>(ask)(bits)
            }
            None => std::mem::transmute::<Export, unsafe extern "C" fn() -> i32>(ask)(),
        }
    })
}
