//! What [`Console`](super::Console) asks of the system, of the other DLLs and of the C# side of the app.

#[cfg(windows)]
mod display;
#[cfg(windows)]
mod icu;
#[cfg(windows)]
mod libraries;
#[cfg(windows)]
mod region;
#[cfg(windows)]
mod registry;
#[cfg(windows)]
mod windows;

use bale_core::client_identity::DeviceFacts;
use bale_core::evidence::VersionMatch;
use bale_core::hardware::Report;
use bale_core::models::DisplayMode;
use bale_core::region_formats::Languages;
use bale_core::time_zone::{LocalZone, Registry};

#[cfg(windows)]
pub use self::windows::{HostCalls, Windows};

/// Nothing here fails: what can't be found out has its own answer, or the HRESULT that says why.
pub trait System: Send + Sync {
    /// For the app's log. Codes only, never a system's or a server's text.
    fn log(&self, line: &str);
    /// Milliseconds since some time in the past.
    fn now_ms(&self) -> u64;
    /// Runs it there later.
    fn on_ui_thread(&self, work: Box<dyn FnOnce() + Send>);
    /// The thread that calls works only while the others have nothing to do.
    fn yield_to_others(&self);

    // The app

    /// A film is there, or one is on its way in or out.
    fn film_runs(&self) -> bool;
    fn av1(&self) -> Av1Switches;
    /// Hardware Decoding is 4K Only.
    fn decodes_only_4k_in_hardware(&self) -> bool;
    /// Auto goes by this now.
    fn show_match(&self, found: Option<&VersionMatch>);
    /// The id this installation tells servers.
    fn device_id(&self) -> Result<String, i32>;

    // The console

    /// What the processor says of AVX2, and what Windows does.
    fn avx2(&self) -> [bool; 2];
    /// "Xbox Series X", for instance. None: it can't be read.
    fn device_form(&self) -> Option<String>;
    fn device(&self) -> Result<DeviceFacts, i32>;

    // bale_gpu.dll

    /// `trace` hears how far it is.
    fn decoders(&self, trace: Option<&dyn Fn(u32, u32)>) -> Report;
    /// What `bale_tonemap_output_formats` says, 0 from a library without it. None: there is no stage that Bale knows.
    fn stage_formats(&self) -> Option<u32>;
    /// `bale_tonemap_prepare`: 0 did program number `step`, 1 there are no more, negative failed.
    fn compile_shader(&self, display_width: u32, is_sdr: bool, step: u32) -> i32;
    /// `bale_gpu_dolby_output`, or the code of what went wrong.
    fn sound_output(&self) -> i32;
    /// `changed` hears of every other sound output from now on, on any thread.
    fn watch_sound_output(&self, changed: Box<dyn Fn() + Send + Sync>) -> Result<(), i32>;

    // rav1g.dll and FFmpegInteropX.dll

    /// The package has rav1g.dll.
    fn has_rav1g(&self) -> bool;
    /// Loads it, looks at it and lets go of it. Err: the system's error, not an HRESULT.
    fn look_at_rav1g(&self) -> Result<Rav1gLibrary, u32>;
    /// Asks FFmpegInteropX to make rav1g ready, with the bits that say what comes first.
    fn warm_rav1g(&self, prepare: Option<u32>) -> Result<i32, Missing>;

    // The display, on the UI thread

    /// None: they can't be read, all of them.
    fn display_modes(&self) -> Option<Vec<DisplayMode>>;
    /// The one it is in; None when there is no HDMI display to ask.
    fn display_mode(&self) -> Result<Option<CurrentMode>, i32>;
    /// It shows HDR now. None: that can't be read.
    fn is_display_hdr(&self) -> Option<bool>;

    fn region(&self) -> &dyn Region;
}

/// The viewer's language, region and time zone. From any thread.
pub trait Region: Languages + Registry {
    /// The region that Windows is set to: "de-AT".
    fn name(&self) -> Option<String>;
    /// The languages of Windows' own texts, each with a NUL behind it, and one more at the end.
    fn preferred_languages(&self) -> Option<String>;
    /// The time it is, in milliseconds since 1970.
    fn unix_ms(&self) -> i64;
    /// None: it can't say.
    fn time_zone(&self) -> Option<LocalZone>;
    /// The internet's name for a time zone of Windows'. None: ICU knows none.
    fn iana_zone(&self, windows: &str) -> Option<String>;
}

/// Which AV1 decoder the next film gets. Only the debug server changes it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Av1Switches {
    pub uses_rav1g: bool,
    /// The claims have rav1g's 2160p60.
    pub claims_rav1g: bool,
}

/// A rav1g.dll that could be loaded.
#[derive(Clone, Copy, Debug)]
pub struct Rav1gLibrary {
    /// The first of [`LIBRARY_EXPORTS`](bale_core::av1_decoder::LIBRARY_EXPORTS) that it doesn't have.
    pub missing_export: Option<&'static str>,
    pub abi_version: Option<u32>,
}

/// Why a library's function can't be called.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Missing {
    Library,
    Function,
}

#[derive(Clone, Copy, Debug)]
pub struct CurrentMode {
    pub width: u32,
    pub height: u32,
    pub refresh_rate: f64,
    /// None: it doesn't say.
    pub bits_per_pixel: Option<u16>,
}
