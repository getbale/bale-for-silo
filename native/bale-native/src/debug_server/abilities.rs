//! What Windows says of this console, for `caps`.

use bale_app::debug_server::answer::Answer;
use bale_app::debug_server::caps::{Abilities, Colour, Display, Hdmi, Mix, Mode, Model, NoModel};
use bale_app::debug_server::memory::XboxMemory;
use bale_core::display::hdr_of;
use bale_core::windows_threads;
use windows::Devices::Enumeration::DeviceInformation;
use windows::Graphics::Display::Core::{HdmiDisplayInformation, HdmiDisplayMode};
use windows::Graphics::Display::{AdvancedColorKind, DisplayInformation};
use windows::Media::Audio::{AudioGraph, AudioGraphCreationStatus, AudioGraphSettings};
use windows::Media::Devices::{AudioDeviceRole, MediaDevice};
use windows::Media::Render::AudioRenderCategory;
use windows::System::MemoryManager;
use windows::System::Profile::AnalyticsInfo;
use windows::Win32::System::LibraryLoader::{LOAD_LIBRARY_SEARCH_DEFAULT_DIRS, LoadLibraryExW};
use windows_core::{Error, Result as Windows, w};

use super::{Server, memory, ui_thread};
use crate::console;
use crate::gpu_layer::Export;
use crate::gpu_library::export;

impl Abilities for Server {
    fn display(&self) -> Result<Display, Answer> {
        ui_thread::ask(&self.ui, display)
    }

    fn device_form(&self) -> Option<String> {
        console::here()?.device_form()
    }

    fn decodes_in_software(&self) -> bool {
        console::here().is_some_and(console::Console::software_video)
    }

    fn model(&self) -> Result<Model, NoModel> {
        model()
    }

    fn system_version(&self) -> Result<String, i32> {
        system_version().map_err(code)
    }

    fn app_memory(&self) -> [Result<u64, i32>; 3] {
        [
            MemoryManager::AppMemoryUsage(),
            MemoryManager::AppMemoryUsageLimit(),
            MemoryManager::ExpectedAppMemoryUsageLimit(),
        ]
        .map(|bytes| bytes.map_err(code))
    }

    fn xbox_memory(&self) -> Result<XboxMemory, i32> {
        memory::xbox()
    }

    fn sound_output(&self) -> Result<Option<String>, i32> {
        sound_output().map_err(code)
    }

    fn sound_mix(&self) -> Result<Mix, i32> {
        sound_mix().map_err(code)
    }
}

fn code(error: Error) -> i32 {
    error.code().0
}

/// What Windows answers with nothing, and without an error, isn't there.
fn if_there<T>(read: Windows<T>) -> Windows<Option<T>> {
    match read {
        Ok(found) => Ok(Some(found)),
        Err(error) if error.code().is_ok() => Ok(None),
        Err(error) => Err(error),
    }
}

// ---- The display. The window's thread

fn display() -> Display {
    let claims = console::here().map_or_else(|| hdr_of(None).0, console::Console::display_hdr);
    Display {
        claims,
        hdmi: hdmi().map_err(code),
        colour: colour().map_err(code),
    }
}

fn hdmi() -> Windows<Option<Hdmi>> {
    let Some(display) = if_there(HdmiDisplayInformation::GetForCurrentView())? else {
        return Ok(None);
    };
    let current = if_there(display.GetCurrentDisplayMode())?;
    let supported = display.GetSupportedDisplayModes()?;
    let supported: Windows<_> = supported.into_iter().map(|mode| read_mode(&mode)).collect();
    Ok(Some(Hdmi {
        current: current.as_ref().map(read_mode).transpose()?,
        supported: supported?,
    }))
}

fn read_mode(mode: &HdmiDisplayMode) -> Windows<Mode> {
    Ok(Mode {
        size: (
            mode.ResolutionWidthInRawPixels()?,
            mode.ResolutionHeightInRawPixels()?,
        ),
        refresh_rate: mode.RefreshRate()?,
        bits_per_pixel: mode.BitsPerPixel()?,
        colour_space: mode.ColorSpace()?.0,
        pixel_encoding: mode.PixelEncoding()?.0,
        has_pq: mode.IsSmpte2084Supported()?,
        has_metadata: mode.Is2086MetadataSupported()?,
        has_dolby_vision: mode.IsDolbyVisionLowLatencySupported().ok(),
    })
}

fn colour() -> Windows<Option<Colour>> {
    let view = DisplayInformation::GetForCurrentView()?;
    let Some(colour) = if_there(view.GetAdvancedColorInfo())? else {
        return Ok(None);
    };
    let has = |kind| colour.IsAdvancedColorKindAvailable(kind);
    Ok(Some(Colour {
        kind: colour.CurrentAdvancedColorKind()?.0,
        is_hdr_available: has(AdvancedColorKind::HighDynamicRange)?,
        is_wide_available: has(AdvancedColorKind::WideColorGamut)?,
        sdr_white: colour.SdrWhiteLevelInNits()?,
        darkest: colour.MinLuminanceInNits()?,
        brightest: colour.MaxLuminanceInNits()?,
        brightest_frame: colour.MaxAverageFullFrameLuminanceInNits()?,
    }))
}

// ---- The console

/// `GAMING_DEVICE_MODEL_INFORMATION` of the Windows SDK's gamingdeviceinformation.h.
#[repr(C)]
#[derive(Default)]
struct GamingDevice {
    vendor: u32,
    device: u32,
}

/// Looked up by name: only some of Windows' editions have it.
fn model() -> Result<Model, NoModel> {
    type Ask = unsafe extern "system" fn(*mut GamingDevice) -> i32;
    // SAFETY: a library of Windows' own. It stays loaded until the program ends.
    let library = unsafe {
        LoadLibraryExW(
            w!("api-ms-win-gaming-deviceinformation-l1-1-0.dll"),
            None,
            LOAD_LIBRARY_SEARCH_DEFAULT_DIRS,
        )
    };
    let library = library.map_err(|_| NoModel::Library)?;
    let ask = export(library, c"GetGamingDeviceModelInformation").ok_or(NoModel::Function)?;
    let mut found = GamingDevice::default();
    // SAFETY: the function as the header declares it, and `found` is written before the call returns.
    let hr = unsafe { std::mem::transmute::<Export, Ask>(ask)(&mut found) };
    if hr < 0 {
        return Err(NoModel::Refused(hr));
    }
    Ok(Model {
        vendor: found.vendor,
        device: found.device,
    })
}

/// Windows has it as one number, with 16 bits for each part.
fn system_version() -> Windows<String> {
    let version = AnalyticsInfo::VersionInfo()?.DeviceFamilyVersion()?;
    let version = version.to_string_lossy();
    Ok(match version.parse::<u64>() {
        Ok(number) => {
            let parts = [48, 32, 16, 0].map(|bits| (number >> bits & 0xFFFF).to_string());
            parts.join(".")
        }
        Err(_) => version,
    })
}

// ---- The sound

fn sound_output() -> Windows<Option<String>> {
    windows_threads::join()?;
    let id = MediaDevice::GetDefaultAudioRenderId(AudioDeviceRole::Default)?;
    if id.is_empty() {
        return Ok(None);
    }
    let device = DeviceInformation::CreateFromIdAsync(&id)?.join()?;
    Ok(Some(device.Name()?.to_string_lossy()))
}

/// Nothing plays, and the sound goes where it went.
fn sound_mix() -> Windows<Mix> {
    windows_threads::join()?;
    let settings = AudioGraphSettings::Create(AudioRenderCategory::Media)?;
    let created = AudioGraph::CreateAsync(&settings)?.join()?;
    let status = created.Status()?;
    if status != AudioGraphCreationStatus::Success {
        return Ok(Mix::Refused(status.0));
    }
    let graph = created.Graph()?;
    let read = || {
        let format = graph.EncodingProperties()?;
        Ok(Mix::Format {
            channels: format.ChannelCount()?,
            rate: format.SampleRate()?,
            bits: format.BitsPerSample()?,
            subtype: format.Subtype()?.to_string_lossy(),
        })
    };
    let mix = read();
    _ = graph.Close();
    mix
}
