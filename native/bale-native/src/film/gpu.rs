//! bale_gpu.dll's media engine, and its hold on the renderer's device.

use std::ffi::c_void;

use bale_core::film_order::watch::{EngineEvent, EngineState};
#[cfg(feature = "debug-probes")]
use bale_core::frames::FrameRecord;

use crate::gpu_layer::functions;

type Pointer = *mut c_void;
/// Hands over the engine's swap chain, whose handle is borrowed for the call. Answers an HRESULT.
pub type Attach = unsafe extern "C" fn(context: Pointer, handle: isize) -> i32;

/// bale_gpu.dll's versions of what is called here.
pub const ENGINE_ABI: u32 = 18;
pub const LIFECYCLE_ABI: u32 = 1;

functions! {
    EngineFunctions {
        bale_gpu_engine_session_open_target: fn(
            *const u16, u32, Pointer, *const u16, u32, u32, u32, Option<Attach>, Pointer, f64, u32, u32, u32, *const i32,
            *mut Pointer, *mut u8, u32
        ) -> u32;
        bale_gpu_engine_session_play: fn(Pointer) -> i32;
        bale_gpu_engine_session_pause: fn(Pointer) -> i32;
        bale_gpu_engine_session_seek: fn(Pointer, f64, u32) -> i32;
        bale_gpu_engine_session_resize: fn(Pointer, u32, u32) -> i32;
        bale_gpu_engine_session_state: fn(Pointer, *mut EngineState) -> i32;
        bale_gpu_engine_session_events: fn(Pointer, *mut EngineEvent, u32, *mut u32, *mut f64, *mut u32) -> i32;
        bale_gpu_engine_session_stream_count: fn(Pointer, *mut u32) -> i32;
        bale_gpu_engine_session_stream_info: fn(Pointer, u32, *mut EngineStream) -> i32;
        bale_gpu_engine_session_select_stream: fn(Pointer, u32) -> i32;
        bale_gpu_engine_session_close: fn(Pointer, *mut u8, u32) -> u32;
    }
}

functions! {
    /// The device that Media Foundation draws with.
    DeviceFunctions {
        bale_gpu_media_device_hold: fn(Pointer, *mut Pointer) -> i32;
        bale_gpu_media_device_release: fn(Pointer);
    }
}

#[cfg(feature = "debug-probes")]
functions! {
    /// What only the debug server looks at.
    EngineProbes {
        bale_gpu_engine_session_frame_log: fn(Pointer, u32) -> i32;
        bale_gpu_engine_session_notify_lines: fn(Pointer, *mut u8, u32, *mut u32) -> i32;
        bale_frame_observer_create: fn(Pointer, Pointer, *mut Pointer) -> i32;
        bale_frame_observer_attach_engine: fn(Pointer, Pointer) -> i32;
        bale_frame_observer_mark: fn(Pointer, u32) -> i32;
        bale_frame_observer_drain: fn(Pointer, *mut FrameRecord, u32, *mut u64) -> u32;
        bale_frame_observer_status: fn(Pointer) -> i32;
        bale_frame_observer_destroy: fn(Pointer);
    }
}

/// One of the source's streams as the engine lists it. The texts end at their first zero.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct EngineStream {
    /// 1 is sound, 2 a picture.
    pub kind: u32,
    pub selected: u32,
    pub channels: u32,
    pub subtype: [u8; 16],
    pub language: [u16; 32],
    pub name: [u16; 128],
}

impl Default for EngineStream {
    fn default() -> Self {
        Self {
            kind: 0,
            selected: 0,
            channels: 0,
            subtype: [0; 16],
            language: [0; 32],
            name: [0; 128],
        }
    }
}

#[cfg(test)]
#[path = "gpu_tests.rs"]
pub mod tests;
