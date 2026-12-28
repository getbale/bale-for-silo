//! [`System`] on the Xbox.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use bale_core::app_storage::{self, device};
use bale_core::client_identity::DeviceFacts;
use bale_core::connection_speed::Link;
use bale_core::evidence::VersionMatch;
use bale_core::hardware::Report;
use bale_core::models::DisplayMode;
use bale_core::system_captions::CaptionProperties;
use ui::win::{UiThread, ms_since_process_start};
use windows::ApplicationModel::Package;
use windows::Foundation::{TypedEventHandler, Uri};
use windows::Media::Devices::MediaDevice;
use windows::Security::ExchangeActiveSyncProvisioning::EasClientDeviceInformation;
use windows::Storage::ApplicationData;
use windows::System::Launcher;
use windows::System::Profile::AnalyticsInfo;
use windows::Win32::System::Threading::{
    GetCurrentThread, IsProcessorFeaturePresent, PF_AVX2_INSTRUCTIONS_AVAILABLE, SetThreadPriority,
    THREAD_PRIORITY_BELOW_NORMAL,
};
use windows_core::HSTRING;
use windows_future::{AsyncOperationCompletedHandler, IAsyncOperation};

use crate::film::holders;

use super::region::WindowsRegion;
use super::{
    Av1Switches, CurrentMode, Missing, Rav1gLibrary, Region, System, captions, contrast, display,
    libraries, network,
};

/// The C# side of the app. The functions stay callable until the process ends.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct HostCalls {
    /// A line for the log. From any thread.
    pub log: Option<extern "C" fn(*const u8, usize)>,
    /// The debug server's switches: bit 0 when rav1g is the AV1 decoder, bit 1 when the claims have its entry. From any thread;
    /// null in a build without the server, where both are on.
    pub av1: Option<extern "C" fn() -> i32>,
    /// What Auto goes by now (`DisplayVersionMatch` as JSON), or null. On the UI thread.
    pub display_match: Option<extern "C" fn(*const u8, usize)>,
}

const _: () = assert!(size_of::<HostCalls>() == 24);

type Log = Box<dyn Fn(&str) + Send + Sync>;

pub struct Windows {
    ui: UiThread,
    log: Log,
    av1: Option<extern "C" fn() -> i32>,
    /// None: nobody but Rust wants to know it.
    display_match: Option<extern "C" fn(*const u8, usize)>,
    region: WindowsRegion,
}

impl Windows {
    /// For the app in C#. None: a function is missing.
    pub fn new(ui: UiThread, calls: HostCalls) -> Option<Self> {
        let log = calls.log?;
        let log = Box::new(move |line: &str| log(line.as_ptr(), line.len()));
        Some(Self {
            av1: calls.av1,
            display_match: Some(calls.display_match?),
            ..Self::of_program(ui, log)
        })
    }

    /// For the program in Rust, which has none of the debug server's switches.
    pub fn of_program(ui: UiThread, log: Log) -> Self {
        Self {
            ui,
            log,
            av1: None,
            display_match: None,
            region: WindowsRegion::default(),
        }
    }
}

impl System for Windows {
    fn log(&self, line: &str) {
        (self.log)(line);
    }

    fn now_ms(&self) -> u64 {
        ms_since_process_start() as u64
    }

    fn on_ui_thread(&self, work: Box<dyn FnOnce() + Send>) {
        self.ui.post(work);
    }

    fn yield_to_others(&self) {
        // SAFETY: the calling thread's own handle, which needs no closing. Without it the thread is as the others.
        _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) };
    }

    fn film_runs(&self) -> bool {
        holders::film_runs()
    }

    fn av1(&self) -> Av1Switches {
        let bits = self.av1.map_or(3, |switches| switches());
        Av1Switches {
            uses_rav1g: bits & 1 != 0,
            claims_rav1g: bits & 2 != 0,
        }
    }

    fn decodes_only_4k_in_hardware(&self) -> bool {
        device::hardware_decoding(app_storage::here()) == device::HARDWARE_ABOVE_1080P
    }

    fn show_match(&self, found: Option<&VersionMatch>) {
        let Some(display_match) = self.display_match else {
            return;
        };
        let json = found.and_then(|found| serde_json::to_vec(found).ok());
        match json {
            Some(json) => display_match(json.as_ptr(), json.len()),
            None => display_match(std::ptr::null(), 0),
        }
    }

    fn device_id(&self) -> Result<String, i32> {
        device::device_id(app_storage::here()).map_err(|error| error.0)
    }

    fn avx2(&self) -> [bool; 2] {
        // SAFETY: a question about the processor.
        let windows = unsafe { IsProcessorFeaturePresent(PF_AVX2_INSTRUCTIONS_AVAILABLE) };
        [is_x86_feature_detected!("avx2"), windows.as_bool()]
    }

    fn device_form(&self) -> Option<String> {
        Some(AnalyticsInfo::DeviceForm().ok()?.to_string_lossy())
    }

    fn device(&self) -> Result<DeviceFacts, i32> {
        device_facts().map_err(|error| error.code().0)
    }

    fn decoders(&self, trace: Option<&dyn Fn(u32, u32)>) -> Report {
        libraries::decoders(trace)
    }

    fn stage_formats(&self) -> Option<u32> {
        libraries::stage_formats()
    }

    fn compile_shader(&self, display_width: u32, is_sdr: bool, step: u32) -> i32 {
        libraries::compile_shader(display_width, is_sdr, step)
    }

    fn sound_output(&self) -> i32 {
        libraries::sound_output()
    }

    fn watch_sound_output(&self, changed: Box<dyn Fn() + Send + Sync>) -> Result<(), i32> {
        let changed = TypedEventHandler::new(move |_, _| {
            changed();
            Ok(())
        });
        // It is watched until the app ends.
        let watched = MediaDevice::DefaultAudioRenderDeviceChanged(&changed);
        watched.map(drop).map_err(|error| error.code().0)
    }

    fn has_rav1g(&self) -> bool {
        let folder = || Package::Current()?.InstalledLocation()?.Path();
        folder().is_ok_and(|path| {
            let path = std::path::PathBuf::from(path.to_os_string());
            path.join("rav1g.dll").is_file()
        })
    }

    fn look_at_rav1g(&self) -> Result<Rav1gLibrary, u32> {
        libraries::look_at_rav1g()
    }

    fn warm_rav1g(&self, prepare: Option<u32>) -> Result<i32, Missing> {
        libraries::warm_rav1g(prepare)
    }

    fn display_modes(&self) -> Option<Vec<DisplayMode>> {
        display::modes()
    }

    fn display_mode(&self) -> Result<Option<CurrentMode>, i32> {
        display::mode()
    }

    fn is_display_hdr(&self) -> Option<bool> {
        display::is_hdr()
    }

    fn high_contrast_text(&self) -> Option<u32> {
        contrast::text_colour().ok().flatten()
    }

    fn watch_high_contrast(&self, changed: Box<dyn Fn() + Send + Sync>) -> Result<(), i32> {
        contrast::watch(self.ui.clone(), changed).map_err(|error| error.code().0)
    }

    fn connectivity(&self) -> Result<Vec<i32>, i32> {
        network::connectivity().map_err(|error| error.code().0)
    }

    fn link(&self) -> Result<Option<Link>, i32> {
        network::link().map_err(|error| error.code().0)
    }

    fn watch_network(&self, changed: Box<dyn Fn() + Send + Sync>) -> Result<(), i32> {
        network::watch(changed).map_err(|error| error.code().0)
    }

    fn region(&self) -> &dyn Region {
        &self.region
    }

    fn captions(&self) -> Result<CaptionProperties, i32> {
        captions::read().map_err(|error| error.code().0)
    }

    fn open_link(&self, url: &str, done: Box<dyn FnOnce(Result<bool, i32>) + Send>) {
        let ui = self.ui.clone();
        let done = Mutex::new(Some(done));
        let answer = Arc::new(move |opened: windows_core::Result<bool>| {
            let done = done.lock().unwrap_or_else(PoisonError::into_inner).take();
            if let Some(done) = done {
                let opened = opened.map_err(|error| error.code().0);
                ui.post(move || done(opened));
            }
        });
        let answer_later = Arc::clone(&answer);
        let completed = AsyncOperationCompletedHandler::<bool>::new(move |launching, _| {
            answer_later(launching.ok().and_then(IAsyncOperation::GetResults));
            Ok(())
        });
        let launched = Uri::CreateUri(&HSTRING::from(url))
            .and_then(|uri| Launcher::LaunchUriAsync(&uri))
            .and_then(|launching| launching.SetCompleted(&completed));
        if let Err(error) = launched {
            answer(Err(error));
        }
    }

    fn picture_folder(&self) -> Result<PathBuf, i32> {
        let folder = || ApplicationData::Current()?.LocalCacheFolder()?.Path();
        let path = folder().map_err(|error| error.code().0)?;
        Ok(PathBuf::from(path.to_os_string()).join("art"))
    }
}

fn device_facts() -> windows_core::Result<DeviceFacts> {
    let device = EasClientDeviceInformation::new()?;
    let version = Package::Current()?.Id()?.Version()?;
    Ok(DeviceFacts {
        is_xbox: AnalyticsInfo::VersionInfo()?.DeviceFamily()? == "Windows.Xbox",
        // The console's own name: Settings › System › Console info.
        friendly_name: device.FriendlyName()?.to_string_lossy(),
        product_name: device.SystemProductName()?.to_string_lossy(),
        version: [version.Major, version.Minor, version.Build],
    })
}
