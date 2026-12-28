//! The functions of Bale's own libraries that a film needs, looked up in the DLLs build.sh takes from a Bale package.
//! The signatures are those of native/bale-gpu and native/bale-core; the C# app calls the same ones.

use std::ffi::c_void;
use std::sync::OnceLock;

use windows::Win32::Foundation::HMODULE;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadPackagedLibrary};
use windows_core::{HSTRING, PCSTR};

type Pointer = *mut c_void;
/// Hands over the engine's swap chain as a handle that is borrowed for the call; answers with an HRESULT.
pub type Attach = unsafe extern "C" fn(context: Pointer, handle: isize) -> i32;

macro_rules! library {
    ($(#[$note:meta])* $name:ident, $file:literal, { $($function:ident: fn($($argument:ty),*) $(-> $answer:ty)?;)* }) => {
        $(#[$note])*
        pub struct $name {
            $(pub $function: unsafe extern "C" fn($($argument),*) $(-> $answer)?,)*
        }

        impl $name {
            pub fn get() -> Result<&'static Self, String> {
                static LOADED: OnceLock<Result<$name, String>> = OnceLock::new();
                LOADED.get_or_init(Self::load).as_ref().map_err(Clone::clone)
            }

            fn load() -> Result<Self, String> {
                // SAFETY: a library of this package; it stays loaded until the process ends.
                let module = unsafe { LoadPackagedLibrary(&HSTRING::from($file), None) }
                    .map_err(|error| format!("{}: {error}", $file))?;
                Ok(Self {
                    $($function: {
                        let found = function(module, concat!(stringify!($function), "\0"))?;
                        // SAFETY: the export of that name has this signature (see the module's note).
                        unsafe {
                            std::mem::transmute::<
                                unsafe extern "system" fn() -> isize,
                                unsafe extern "C" fn($($argument),*) $(-> $answer)?,
                            >(found)
                        }
                    },)*
                })
            }
        }
    };
}

fn function(
    module: HMODULE,
    name: &'static str,
) -> Result<unsafe extern "system" fn() -> isize, String> {
    // SAFETY: a loaded module, and a name that ends in a zero byte.
    unsafe { GetProcAddress(module, PCSTR(name.as_ptr())) }
        .ok_or_else(|| format!("no {}", name.trim_end_matches('\0')))
}

library! {
    /// The media engine and the subtitle layer.
    Gpu, "bale_gpu.dll", {
        bale_gpu_abi_version: fn() -> u32;
        bale_gpu_engine_session_open_target: fn(
            *const u16, u32, Pointer, *const u16, u32, u32, u32, Option<Attach>, Pointer, f64, u32, u32, u32,
            *const i32, *mut Pointer, *mut u8, u32
        ) -> u32;
        bale_gpu_engine_session_play: fn(Pointer) -> i32;
        bale_gpu_engine_session_pause: fn(Pointer) -> i32;
        bale_gpu_engine_session_seek: fn(Pointer, f64, u32) -> i32;
        bale_gpu_engine_session_resize: fn(Pointer, u32, u32) -> i32;
        bale_gpu_engine_session_state: fn(Pointer, *mut SessionState) -> i32;
        bale_gpu_engine_session_close: fn(Pointer, *mut u8, u32) -> u32;
        bale_sub_abi_version: fn() -> u32;
        bale_sub_overlay_create: fn(Pointer, u32, u32, *mut Pointer) -> i32;
        bale_sub_overlay_set_layout: fn(Pointer, u32, u32, f32, f32, f32, f32, f32, f32) -> i32;
        bale_sub_overlay_load_text_styled: fn(Pointer, u32, *const u8, usize, Pointer, *const u8, usize) -> i32;
        bale_sub_overlay_set_clock: fn(Pointer, i64, f64, u32) -> i32;
        bale_sub_overlay_stats: fn(Pointer, *mut SubtitleStats) -> i32;
        bale_sub_overlay_destroy: fn(Pointer);
    }
}

library! {
    /// The reader of a film the server has as a file.
    Reader, "bale_native.dll", {
        bale_core_range_open: fn(
            *const u8, usize, *const u8, usize, u32, f64, f64, *mut Pointer, *mut u64, *mut u8
        ) -> i32;
        bale_core_range_winrt: fn(Pointer) -> Pointer;
        bale_core_range_close: fn(Pointer);
        bale_core_range_destroy: fn(Pointer);
    }
}

/// native/bale-gpu/src/engine_session.rs `SessionState`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct SessionState {
    pub position: f64,
    pub duration: f64,
    pub frames_per_second: f64,
    pub jitter: f64,
    pub frame_delay: f64,
    pub frames_rendered: u64,
    pub frames_dropped: u64,
    pub frames_corrupted: u64,
    pub width: u32,
    pub height: u32,
    /// Bit 0 paused, 1 ended, 2 error, 3 seeking, 4 waiting for data.
    pub flags: u32,
    pub ready_state: u32,
}

/// native/bale-gpu/src/subs/mod.rs `BaleSubStats`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct SubtitleStats {
    pub presents: u64,
    pub renders: u64,
    pub last_render_us: u32,
    pub max_render_us: u32,
    pub images: u32,
    pub events: u32,
    pub width: u32,
    pub height: u32,
}
