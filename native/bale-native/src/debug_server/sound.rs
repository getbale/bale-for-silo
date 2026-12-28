//! The debug server's tools for sound: what they need of Windows and of bale_gpu.

use std::cell::Cell;
use std::ffi::c_void;
use std::sync::OnceLock;

use bale_app::debug_server::answer::Answer;
use bale_app::debug_server::audio_out::abi::{Format, OpenInfo, Stats};
use bale_app::debug_server::audio_probe::{Spatial, SpatialFormat};
use bale_app::debug_server::audio_tap::{EffectInfo, Part, Point, State, Tap};
use bale_app::debug_server::probe_gate::ProbeGate;
use bale_app::debug_server::request::Request;
use bale_app::debug_server::sound::{Opened, Output, Sound};
use bale_app::debug_server::stage_probes::NoGpu;
use bale_core::windows_threads;
use windows::Media::Audio::{
    SpatialAudioDeviceConfiguration as Configuration, SpatialAudioFormatSubtype as Subtype,
};
use windows::Media::Devices::{AudioDeviceRole, MediaDevice};
use windows::Win32::Foundation::{FreeLibrary, HMODULE};
use windows::Win32::System::LibraryLoader::{
    GetModuleHandleW, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows_core::{HSTRING, PCWSTR, Result as Windows, w};

use super::Server;
use super::graphics::{find, report};
use crate::app_log;
use crate::film::performance_counter;
use crate::gpu_probes::{SoundOutputFunctions, SoundProbeFunctions, SoundTapFunctions};

const PROBE_BYTES: usize = 16 * 1024;
const VARIANT_BYTES: usize = 32 * 1024;

static QUESTIONS: ProbeGate = ProbeGate::new();

impl Sound for Server {
    fn questions(&self) -> &ProbeGate {
        &QUESTIONS
    }

    fn output_formats(&self) -> Result<String, NoGpu> {
        static FOUND: OnceLock<Result<SoundProbeFunctions, NoGpu>> = OnceLock::new();
        // SAFETY: the library is bale_gpu.dll, in the version whose functions these are.
        let gpu = find(&FOUND, |export| unsafe {
            SoundProbeFunctions::find(export)
        })?;
        let devices = Library::devices(|error| {
            app_log::info(&format!("Debug audio-probe: {error}"));
        });
        join_com();
        Ok(report(PROBE_BYTES, |to, room| {
            // SAFETY: the library is loaded until this returns, and there is room for as many bytes as are said.
            unsafe { (gpu.bale_gpu_audio_probe)(devices.pointer(), to, room) }
        }))
    }

    fn spatial(&self) -> Result<Option<Spatial>, i32> {
        spatial().map_err(|error| error.code().0)
    }

    fn open_output(&self, format: &Format, ring_ms: u32) -> Result<Opened, NoGpu> {
        let gpu = output_functions()?;
        let devices = Library::devices(|_| {});
        // The thread that plays asks Windows for more of the processor through it, if it is there.
        let scheduler = Library::load(w!("avrt.dll")).ok();
        join_com();
        let (mut id, mut info) = (0, OpenInfo::default());
        // SAFETY: the library is loaded as long as the output is open, and the numbers are writable.
        let hr = unsafe {
            (gpu.bale_audio_out_create)(devices.pointer(), format, ring_ms, &mut id, &mut info)
        };
        let is_open = hr >= 0 && id != 0;
        let open = || OpenOutput {
            gpu,
            id,
            is_closed: Cell::new(false),
            _libraries: (devices, scheduler),
        };
        Ok(Opened {
            hr,
            id,
            info,
            output: is_open.then(|| Box::new(open()) as Box<dyn Output>),
        })
    }

    fn output_variants(&self) -> Result<String, NoGpu> {
        let gpu = output_functions()?;
        let devices = Library::devices(|_| {});
        join_com();
        Ok(report(VARIANT_BYTES, |to, room| {
            // SAFETY: the library is loaded until this returns, and there is room for as many bytes as are said.
            unsafe { (gpu.bale_audio_out_init_variants)(devices.pointer(), to, room) }
        }))
    }

    fn ui_sounds(&self, set: Option<&str>) -> Result<Option<String>, Answer> {
        let Some(host) = self.host else {
            return Ok(None);
        };
        let query = set.map_or_else(String::new, |state| format!("?state={state}"));
        let request = Request::read(&format!("GET /ui-sounds{query} HTTP/1.1"));
        let answer = request.map(|request| host.ask(&request));
        let answer = answer.ok_or_else(Answer::panicked)?;
        if !answer.is_ok() {
            return Err(answer);
        }
        Ok(Some(String::from_utf8_lossy(&answer.body).into_owned()))
    }

    fn tap(&self) -> Result<&dyn Tap, NoGpu> {
        static FOUND: OnceLock<Result<SoundTapFunctions, NoGpu>> = OnceLock::new();
        // SAFETY: the library is bale_gpu.dll, in the version whose functions these are.
        find(&FOUND, |export| unsafe { SoundTapFunctions::find(export) })?;
        match FOUND.get() {
            Some(Ok(functions)) => Ok(functions),
            _ => Err(NoGpu::Function),
        }
    }
}

/// Without it the calls below say so themselves.
fn join_com() {
    _ = windows_threads::join();
}

/// One of Windows', which bale_gpu doesn't load by itself.
struct Library {
    handle: HMODULE,
    /// Not one that somebody else loaded, which isn't ours to free.
    is_ours: bool,
}

impl Library {
    /// From System32 alone: an app's own search path doesn't have it.
    fn load(name: PCWSTR) -> Windows<Self> {
        // SAFETY: a library of Windows' own, freed when this is dropped.
        let handle = unsafe { LoadLibraryExW(name, None, LOAD_LIBRARY_SEARCH_SYSTEM32) }?;
        Ok(Self {
            handle,
            is_ours: true,
        })
    }

    /// mmdevapi.dll, or else the one that Media Foundation has loaded for its own sound. Without any, bale_gpu says that it is missing.
    fn devices(log: impl FnOnce(&str)) -> Self {
        const NAME: PCWSTR = w!("mmdevapi.dll");
        Self::load(NAME).unwrap_or_else(|error| {
            // SAFETY: it only looks for a library that is loaded.
            let handle = unsafe { GetModuleHandleW(NAME) }.unwrap_or_default();
            let found = if handle.is_invalid() {
                "missing"
            } else {
                "found"
            };
            // The code of Windows' error is the lower half of the HRESULT.
            let code = error.code().0 & 0xFFFF;
            log(&format!(
                "System32 load failed (error {code}); in-process module {found}"
            ));
            Self {
                handle,
                is_ours: false,
            }
        })
    }

    fn pointer(&self) -> *mut c_void {
        self.handle.0
    }
}

impl Drop for Library {
    fn drop(&mut self) {
        if self.is_ours {
            // SAFETY: loaded by `load`, and nothing has a function of it any more.
            _ = unsafe { FreeLibrary(self.handle) };
        }
    }
}

// ---- Spatial sound

fn spatial() -> Windows<Option<Spatial>> {
    join_com();
    let id = MediaDevice::GetDefaultAudioRenderId(AudioDeviceRole::Default)?;
    if id.is_empty() {
        return Ok(None);
    }
    let output = Configuration::GetForDeviceId(&id)?;
    let mut formats = Vec::new();
    for (name, subtype) in [
        ("WindowsSonic", Subtype::WindowsSonic()),
        (
            "DolbyAtmosForHeadphones",
            Subtype::DolbyAtmosForHeadphones(),
        ),
        (
            "DolbyAtmosForHomeTheater",
            Subtype::DolbyAtmosForHomeTheater(),
        ),
        ("DolbyAtmosForSpeakers", Subtype::DolbyAtmosForSpeakers()),
        ("DTSHeadphoneX", Subtype::DTSHeadphoneX()),
        ("DTSXUltra", Subtype::DTSXUltra()),
        ("DTSXForHomeTheater", Subtype::DTSXForHomeTheater()),
    ] {
        // Windows knows the last one since 10.0.20348.
        let Ok(subtype) = subtype else { continue };
        formats.push(SpatialFormat {
            name,
            is_supported: output.IsSpatialAudioFormatSupported(&subtype)?,
            subtype: subtype.to_string_lossy(),
        });
    }
    let text = |subtype: HSTRING| subtype.to_string_lossy();
    Ok(Some(Spatial {
        is_supported: output.IsSpatialAudioSupported()?,
        active: text(output.ActiveSpatialAudioFormat()?),
        default: text(output.DefaultSpatialAudioFormat()?),
        formats,
    }))
}

// ---- An output that plays

fn output_functions() -> Result<SoundOutputFunctions, NoGpu> {
    static FOUND: OnceLock<Result<SoundOutputFunctions, NoGpu>> = OnceLock::new();
    // SAFETY: the library is bale_gpu.dll, in the version whose functions these are.
    find(&FOUND, |export| unsafe {
        SoundOutputFunctions::find(export)
    })
}

struct OpenOutput {
    gpu: SoundOutputFunctions,
    id: u32,
    is_closed: Cell<bool>,
    /// bale_gpu uses them while the output is open.
    _libraries: (Library, Option<Library>),
}

impl OpenOutput {
    fn destroy(&self) -> i32 {
        self.is_closed.set(true);
        // SAFETY: every call takes any number, at any time, and refuses one that names no output. So it is below.
        unsafe { (self.gpu.bale_audio_out_destroy)(self.id) }
    }
}

impl Drop for OpenOutput {
    fn drop(&mut self) {
        if !self.is_closed.get() {
            self.destroy();
        }
    }
}

impl Output for OpenOutput {
    fn write(&self, bytes: &[u8], pts_100ns: i64) -> u32 {
        let (data, length) = (bytes.as_ptr().cast(), bytes.len() as u32);
        // SAFETY: there are as many bytes as are said.
        unsafe { (self.gpu.bale_audio_out_write)(self.id, data, length, pts_100ns) }
    }

    fn start(&self) -> i32 {
        // SAFETY: as above.
        unsafe { (self.gpu.bale_audio_out_start)(self.id) }
    }

    fn pause(&self) -> i32 {
        // SAFETY: as above.
        unsafe { (self.gpu.bale_audio_out_pause)(self.id) }
    }

    fn sync(&self, position_100ns: i64, count: i64) -> i32 {
        // SAFETY: as above.
        unsafe { (self.gpu.bale_audio_out_sync)(self.id, position_100ns, count) }
    }

    fn stats(&self) -> Option<Stats> {
        let mut stats = Stats::default();
        // SAFETY: the numbers are writable.
        let read = unsafe { (self.gpu.bale_audio_out_stats)(self.id, &mut stats) };
        (read >= 0).then_some(stats)
    }

    fn close(self: Box<Self>) -> i32 {
        self.destroy()
    }

    fn clock(&self) -> (i64, i64) {
        performance_counter()
    }
}

// ---- What is recorded

impl Tap for SoundTapFunctions {
    fn version(&self) -> u32 {
        // SAFETY: these calls take any number, at any time. So it is below.
        unsafe { (self.bale_audio_tap_abi_version)() }
    }

    fn arm(&self, point: Point, seconds: u32) -> i32 {
        // SAFETY: as above.
        unsafe { (self.bale_audio_tap_arm)(point as u32, seconds) }
    }

    fn state(&self, point: Point) -> State {
        let mut state = State::default();
        // SAFETY: the numbers are writable. They stay zero where it can't be read.
        unsafe { (self.bale_audio_tap_state)(point as u32, &mut state) };
        state
    }

    fn stop(&self, point: Point) {
        // SAFETY: as above.
        unsafe { (self.bale_audio_tap_stop)(point as u32) };
    }

    fn disarm(&self, point: Point) {
        // SAFETY: as above.
        unsafe { (self.bale_audio_tap_disarm)(point as u32) };
    }

    fn take(&self, point: Point, part: Part, into: &mut [u8]) -> (i32, u64) {
        let take = match part {
            Part::Wav => self.bale_audio_tap_take_wav,
            Part::Log => self.bale_audio_tap_take_log,
        };
        let to = if into.is_empty() {
            std::ptr::null_mut()
        } else {
            into.as_mut_ptr()
        };
        let mut size = 0;
        // SAFETY: there is room for as many bytes as are said, and the number is writable.
        let result = unsafe { take(point as u32, to, into.len() as u64, &mut size) };
        (result, size)
    }

    fn effect(&self, is_on: Option<bool>) -> EffectInfo {
        let mode = is_on.map_or(-1, i32::from);
        let mut info = EffectInfo::default();
        // SAFETY: the numbers are writable.
        unsafe { (self.bale_audio_tap_effect)(mode, &mut info) };
        info
    }
}
