//! Production D3D11 hardware video-decoder probe.
//!
//! Walks every decoder profile exposed by `ID3D11VideoDevice`, checks `NV12` and `P010` output
//! format support, and queries whether `1080p`, `4K`, and `8K` have at least one decoder
//! configuration. D3D11 only: D3D12 video queries removed the device on a Series X in app mode
//! (`docs/player-plan.md`).
//!
//! Console resource budget: one-shot probe at launch; creates a temporary D3D11 device, queries
//! capabilities, trims the device, and releases all COM interfaces before returning, leaving no
//! long-lived GPU allocations.

use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr;

/// Bumped whenever [`DecodeProbeReport`] or the decode-probe export signatures change.
pub const DECODE_PROBE_ABI_VERSION: u32 = 1;

/// `DXGI_FORMAT_NV12` (8-bit 4:2:0 decoder output).
pub const DXGI_FORMAT_NV12: i32 = 103;
/// `DXGI_FORMAT_P010` (10-bit 4:2:0 decoder output).
pub const DXGI_FORMAT_P010: i32 = 104;

/// Size bitmask flags in [`DecodeProbeProfile::nv12_sizes`] and [`DecodeProbeProfile::p010_sizes`].
pub const SIZE_1080P: u8 = 1 << 0;
pub const SIZE_4K: u8 = 1 << 1;
pub const SIZE_8K: u8 = 1 << 2;

#[cfg(any(windows, test))]
const SIZES: [(u8, u32, u32); 3] = [
    (SIZE_1080P, 1920, 1080),
    (SIZE_4K, 3840, 2160),
    (SIZE_8K, 7680, 4320),
];

/// Trace stage codes passed to [`TraceCallback`].
pub const TRACE_BEFORE_DEVICE_CREATION: u32 = 1;
pub const TRACE_BEFORE_PROFILE_LOOP: u32 = 2;
pub const TRACE_BEFORE_COM_RELEASE: u32 = 3;

/// Optional debug-breadcrumb callback: `(stage, value, context)`.
pub type TraceCallback = unsafe extern "C" fn(stage: u32, value: u32, context: *mut c_void);

#[cfg(windows)]
const E_POINTER: i32 = 0x8000_4003u32 as i32;
#[cfg(windows)]
const E_UNEXPECTED: i32 = 0x8000_FFFFu32 as i32;

/// One decoder profile's supported output formats and accepted sizes.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DecodeProbeProfile {
    /// Windows `GUID` bytes in standard in-memory layout.
    pub profile: [u8; 16],
    /// Non-zero when `DXGI_FORMAT_NV12` is supported for this profile.
    pub nv12_supported: u8,
    /// Bitmask of [`SIZE_1080P`], [`SIZE_4K`], [`SIZE_8K`] accepted for `NV12`.
    pub nv12_sizes: u8,
    /// Non-zero when `DXGI_FORMAT_P010` is supported for this profile.
    pub p010_supported: u8,
    /// Bitmask of [`SIZE_1080P`], [`SIZE_4K`], [`SIZE_8K`] accepted for `P010`.
    pub p010_sizes: u8,
}

/// One profile whose query failed and was skipped so the remaining profiles still report.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DecodeProbeProfileError {
    pub index: u32,
    /// Non-zero when `profile` was read before the failure occurred.
    pub has_profile: u32,
    pub profile: [u8; 16],
    pub hresult: i32,
}

/// Versioned result of [`bale_gpu_decode_probe`]. Free with [`bale_gpu_decode_probe_release`].
#[repr(C)]
#[derive(Debug)]
pub struct DecodeProbeReport {
    pub abi_version: u32,
    pub has_feature_level: u32,
    pub feature_level: i32,
    pub has_profile_count: u32,
    pub profile_count: u32,
    pub has_error: u32,
    pub error: i32,
    pub _pad: u32,
    pub profiles: *mut DecodeProbeProfile,
    pub profiles_len: u32,
    pub profile_errors_len: u32,
    pub profile_errors: *mut DecodeProbeProfileError,
}

impl Default for DecodeProbeReport {
    fn default() -> Self {
        Self {
            abi_version: DECODE_PROBE_ABI_VERSION,
            has_feature_level: 0,
            feature_level: 0,
            has_profile_count: 0,
            profile_count: 0,
            has_error: 0,
            error: 0,
            _pad: 0,
            profiles: ptr::null_mut(),
            profiles_len: 0,
            profile_errors_len: 0,
            profile_errors: ptr::null_mut(),
        }
    }
}

/// Abstraction over D3D11 video-device queries so the walk logic is unit-testable without a GPU.
#[cfg(any(windows, test))]
trait ProbeBackend {
    fn create_device(&mut self) -> Result<i32, i32>;
    fn open_video_device(&mut self) -> Result<u32, i32>;
    fn get_profile(&mut self, index: u32) -> Result<[u8; 16], i32>;
    fn check_format(&mut self, profile: &[u8; 16], format: i32) -> Result<bool, i32>;
    fn config_count(
        &mut self,
        profile: &[u8; 16],
        width: u32,
        height: u32,
        format: i32,
    ) -> Result<u32, i32>;
}

#[cfg(any(windows, test))]
fn run_probe<B: ProbeBackend>(
    backend: &mut B,
    mut trace: impl FnMut(u32, u32),
) -> DecodeProbeReport {
    let mut report = DecodeProbeReport::default();
    let mut profiles = Vec::new();
    let mut profile_errors = Vec::new();

    trace(TRACE_BEFORE_DEVICE_CREATION, 0);
    match backend.create_device() {
        Ok(level) => {
            report.has_feature_level = 1;
            report.feature_level = level;
        }
        Err(hr) => {
            report.has_error = 1;
            report.error = hr;
            return report;
        }
    }

    let count = match backend.open_video_device() {
        Ok(count) => {
            report.has_profile_count = 1;
            report.profile_count = count;
            count
        }
        Err(hr) => {
            report.has_error = 1;
            report.error = hr;
            return report;
        }
    };

    trace(TRACE_BEFORE_PROFILE_LOOP, count);
    for index in 0..count {
        let profile = match backend.get_profile(index) {
            Ok(guid) => guid,
            Err(hr) => {
                profile_errors.push(DecodeProbeProfileError {
                    index,
                    has_profile: 0,
                    profile: [0; 16],
                    hresult: hr,
                });
                continue;
            }
        };

        let mut entry = DecodeProbeProfile {
            profile,
            nv12_supported: 0,
            nv12_sizes: 0,
            p010_supported: 0,
            p010_sizes: 0,
        };

        let mut failed_hr = None;
        for (format, supported_slot, sizes_slot) in [
            (
                DXGI_FORMAT_NV12,
                &mut entry.nv12_supported,
                &mut entry.nv12_sizes,
            ),
            (
                DXGI_FORMAT_P010,
                &mut entry.p010_supported,
                &mut entry.p010_sizes,
            ),
        ] {
            match backend.check_format(&profile, format) {
                Ok(false) => continue,
                Ok(true) => {
                    *supported_slot = 1;
                    let mut mask = 0u8;
                    for &(bit, width, height) in &SIZES {
                        // A format can be supported while a particular size has no valid configuration.
                        if let Ok(configs) = backend.config_count(&profile, width, height, format)
                            && configs > 0
                        {
                            mask |= bit;
                        }
                    }
                    *sizes_slot = mask;
                }
                Err(hr) => {
                    failed_hr = Some(hr);
                    break;
                }
            }
        }

        if let Some(hr) = failed_hr {
            // One failing profile must not cost the others their measured limits.
            profile_errors.push(DecodeProbeProfileError {
                index,
                has_profile: u32::from(profile != [0; 16]),
                profile,
                hresult: hr,
            });
            continue;
        }

        profiles.push(entry);
    }

    if !profiles.is_empty() {
        report.profiles_len = profiles.len() as u32;
        report.profiles = Box::into_raw(profiles.into_boxed_slice()).cast();
    }
    if !profile_errors.is_empty() {
        report.profile_errors_len = profile_errors.len() as u32;
        report.profile_errors = Box::into_raw(profile_errors.into_boxed_slice()).cast();
    }
    report
}

#[cfg(windows)]
mod win {
    use super::*;
    use crate::lifecycle;
    use windows::Win32::Foundation::HMODULE;
    use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_FEATURE_LEVEL};
    use windows::Win32::Graphics::Direct3D11::{
        D3D11_CREATE_DEVICE_VIDEO_SUPPORT, D3D11_SDK_VERSION, D3D11_VIDEO_DECODER_DESC,
        D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11VideoDevice,
    };
    use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT;
    use windows::core::{GUID, Interface};

    pub(super) struct D3D11Backend<F: FnMut(u32, u32)> {
        // Drop order matters: video_device, then context, then trim + device.
        video_device: Option<ID3D11VideoDevice>,
        context: Option<ID3D11DeviceContext>,
        device: Option<ID3D11Device>,
        trace: F,
    }

    impl<F: FnMut(u32, u32)> D3D11Backend<F> {
        pub(super) fn new(trace: F) -> Self {
            Self {
                video_device: None,
                context: None,
                device: None,
                trace,
            }
        }
    }

    impl<F: FnMut(u32, u32)> Drop for D3D11Backend<F> {
        fn drop(&mut self) {
            if self.video_device.is_some() {
                (self.trace)(TRACE_BEFORE_COM_RELEASE, 0);
                self.video_device = None;
            }
            if self.context.is_some() {
                (self.trace)(TRACE_BEFORE_COM_RELEASE, 0);
                self.context = None;
            }
            if let Some(device) = self.device.take() {
                drop(lifecycle::Device(device.clone()));
                (self.trace)(TRACE_BEFORE_COM_RELEASE, 0);
                drop(device);
            }
        }
    }

    fn guid_to_bytes(guid: GUID) -> [u8; 16] {
        // SAFETY: `GUID` is `#[repr(C)]` with 16 bytes and no padding.
        unsafe { std::mem::transmute::<GUID, [u8; 16]>(guid) }
    }

    fn bytes_to_guid(bytes: &[u8; 16]) -> GUID {
        // SAFETY: `GUID` is `#[repr(C)]` with 16 bytes and no padding.
        unsafe { std::mem::transmute::<[u8; 16], GUID>(*bytes) }
    }

    impl<F: FnMut(u32, u32)> ProbeBackend for D3D11Backend<F> {
        fn create_device(&mut self) -> Result<i32, i32> {
            let mut device = None;
            let mut level = D3D_FEATURE_LEVEL::default();
            let mut context = None;
            // SAFETY: all out-pointers are valid locals; hardware-only, never WARP.
            unsafe {
                D3D11CreateDevice(
                    None,
                    D3D_DRIVER_TYPE_HARDWARE,
                    HMODULE::default(),
                    D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
                    None,
                    D3D11_SDK_VERSION,
                    Some(&mut device),
                    Some(&mut level),
                    Some(&mut context),
                )
            }
            .map_err(|err| err.code().0)?;
            self.device = device;
            self.context = context;
            Ok(level.0)
        }

        fn open_video_device(&mut self) -> Result<u32, i32> {
            let device = self.device.as_ref().ok_or(E_POINTER)?;
            let video: ID3D11VideoDevice = device.cast().map_err(|err| err.code().0)?;
            // SAFETY: `video` is a live `ID3D11VideoDevice`.
            let count = unsafe { video.GetVideoDecoderProfileCount() };
            self.video_device = Some(video);
            Ok(count)
        }

        fn get_profile(&mut self, index: u32) -> Result<[u8; 16], i32> {
            let video = self.video_device.as_ref().ok_or(E_POINTER)?;
            // SAFETY: `video` is a live `ID3D11VideoDevice`.
            let guid =
                unsafe { video.GetVideoDecoderProfile(index) }.map_err(|err| err.code().0)?;
            Ok(guid_to_bytes(guid))
        }

        fn check_format(&mut self, profile: &[u8; 16], format: i32) -> Result<bool, i32> {
            let video = self.video_device.as_ref().ok_or(E_POINTER)?;
            let guid = bytes_to_guid(profile);
            // SAFETY: `video` is a live `ID3D11VideoDevice` and `guid` is a valid local.
            let supported = unsafe { video.CheckVideoDecoderFormat(&guid, DXGI_FORMAT(format)) }
                .map_err(|err| err.code().0)?;
            Ok(supported.as_bool())
        }

        fn config_count(
            &mut self,
            profile: &[u8; 16],
            width: u32,
            height: u32,
            format: i32,
        ) -> Result<u32, i32> {
            let video = self.video_device.as_ref().ok_or(E_POINTER)?;
            let desc = D3D11_VIDEO_DECODER_DESC {
                Guid: bytes_to_guid(profile),
                SampleWidth: width,
                SampleHeight: height,
                OutputFormat: DXGI_FORMAT(format),
            };
            // SAFETY: `video` is a live `ID3D11VideoDevice` and `desc` is a valid local.
            unsafe { video.GetVideoDecoderConfigCount(&desc) }.map_err(|err| err.code().0)
        }
    }
}

/// Returns the decode-probe C ABI version ([`DECODE_PROBE_ABI_VERSION`]).
#[unsafe(no_mangle)]
pub extern "C" fn bale_gpu_decode_probe_abi_version() -> u32 {
    DECODE_PROBE_ABI_VERSION
}

/// Runs the production D3D11 hardware video-decoder probe and writes the versioned report to
/// `*out_report`. Always release `*out_report` with [`bale_gpu_decode_probe_release`].
///
/// # Safety
/// `out_report` must point to writable memory for one [`DecodeProbeReport`]. When `trace` is
/// `Some`, it and `trace_context` must remain valid for the duration of this call.
#[unsafe(no_mangle)]
#[cfg(windows)]
pub unsafe extern "C" fn bale_gpu_decode_probe(
    trace: Option<TraceCallback>,
    trace_context: *mut c_void,
    out_report: *mut DecodeProbeReport,
) -> i32 {
    // SAFETY: caller guarantees `out_report` is writable or null.
    let Some(out) = (unsafe { out_report.as_mut() }) else {
        return E_POINTER;
    };
    *out = DecodeProbeReport::default();

    let invoke_trace = |stage: u32, value: u32| {
        if let Some(cb) = trace {
            // SAFETY: caller guarantees `cb` and `trace_context` are valid for this call.
            unsafe { cb(stage, value, trace_context) };
        }
    };

    let result = catch_unwind(AssertUnwindSafe(|| {
        let mut backend = win::D3D11Backend::new(invoke_trace);
        run_probe(&mut backend, invoke_trace)
    }));

    match result {
        Ok(report) => {
            *out = report;
            0
        }
        Err(_) => {
            out.has_error = 1;
            out.error = E_UNEXPECTED;
            E_UNEXPECTED
        }
    }
}

/// Releases heap allocations owned by `*report` and clears its pointers and lengths.
/// Safe to call on a zeroed report, a null pointer, or more than once.
///
/// # Safety
/// `report` must be null or point to a [`DecodeProbeReport`] populated by
/// [`bale_gpu_decode_probe`] (or zero-initialized).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_gpu_decode_probe_release(report: *mut DecodeProbeReport) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: caller guarantees `report` is null or valid writable memory.
        let Some(report) = (unsafe { report.as_mut() }) else {
            return;
        };
        if !report.profiles.is_null() && report.profiles_len > 0 {
            let slice =
                ptr::slice_from_raw_parts_mut(report.profiles, report.profiles_len as usize);
            // SAFETY: `profiles` was created via `Box::into_raw(vec.into_boxed_slice())`.
            drop(unsafe { Box::from_raw(slice) });
        }
        report.profiles = ptr::null_mut();
        report.profiles_len = 0;

        if !report.profile_errors.is_null() && report.profile_errors_len > 0 {
            let slice = ptr::slice_from_raw_parts_mut(
                report.profile_errors,
                report.profile_errors_len as usize,
            );
            // SAFETY: `profile_errors` was created via `Box::into_raw(vec.into_boxed_slice())`.
            drop(unsafe { Box::from_raw(slice) });
        }
        report.profile_errors = ptr::null_mut();
        report.profile_errors_len = 0;
    }));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    const H264: [u8; 16] = [1; 16];
    const HEVC_MAIN10: [u8; 16] = [2; 16];
    const VP9: [u8; 16] = [3; 16];

    type ConfigKey = ([u8; 16], u32, u32, i32);

    struct MockBackend {
        device_result: Result<i32, i32>,
        video_result: Result<u32, i32>,
        profiles: HashMap<u32, Result<[u8; 16], i32>>,
        formats: HashMap<([u8; 16], i32), Result<bool, i32>>,
        configs: HashMap<ConfigKey, Result<u32, i32>>,
    }

    impl MockBackend {
        fn new() -> Self {
            Self {
                device_result: Ok(0xb000),
                video_result: Ok(0),
                profiles: HashMap::new(),
                formats: HashMap::new(),
                configs: HashMap::new(),
            }
        }
    }

    impl ProbeBackend for MockBackend {
        fn create_device(&mut self) -> Result<i32, i32> {
            self.device_result
        }

        fn open_video_device(&mut self) -> Result<u32, i32> {
            self.video_result
        }

        fn get_profile(&mut self, index: u32) -> Result<[u8; 16], i32> {
            *self.profiles.get(&index).unwrap_or(&Err(-1))
        }

        fn check_format(&mut self, profile: &[u8; 16], format: i32) -> Result<bool, i32> {
            *self.formats.get(&(*profile, format)).unwrap_or(&Ok(false))
        }

        fn config_count(
            &mut self,
            profile: &[u8; 16],
            width: u32,
            height: u32,
            format: i32,
        ) -> Result<u32, i32> {
            *self
                .configs
                .get(&(*profile, width, height, format))
                .unwrap_or(&Ok(0))
        }
    }

    #[test]
    fn abi_version_is_one() {
        assert_eq!(bale_gpu_decode_probe_abi_version(), 1);
    }

    #[test]
    fn device_creation_failure_stops_walk() {
        let mut backend = MockBackend::new();
        backend.device_result = Err(-2005270524); // DXGI_ERROR_UNSUPPORTED
        let mut stages = Vec::new();
        let mut report = run_probe(&mut backend, |s, v| stages.push((s, v)));

        assert_eq!(report.abi_version, DECODE_PROBE_ABI_VERSION);
        assert_eq!(report.has_feature_level, 0);
        assert_eq!(report.has_profile_count, 0);
        assert_eq!(report.has_error, 1);
        assert_eq!(report.error, -2005270524);
        assert_eq!(report.profiles_len, 0);
        assert!(report.profiles.is_null());
        assert_eq!(stages, vec![(TRACE_BEFORE_DEVICE_CREATION, 0)]);

        // SAFETY: `report` was produced by `run_probe`.
        unsafe { bale_gpu_decode_probe_release(&mut report) };
    }

    #[test]
    fn video_device_failure_keeps_feature_level() {
        let mut backend = MockBackend::new();
        backend.video_result = Err(-2147467262); // E_NOINTERFACE
        let mut report = run_probe(&mut backend, |_, _| {});

        assert_eq!(report.has_feature_level, 1);
        assert_eq!(report.feature_level, 0xb000);
        assert_eq!(report.has_profile_count, 0);
        assert_eq!(report.has_error, 1);
        assert_eq!(report.error, -2147467262);

        // SAFETY: `report` was produced by `run_probe`.
        unsafe { bale_gpu_decode_probe_release(&mut report) };
    }

    #[test]
    fn collects_profiles_formats_sizes_and_skips_failing_profiles() {
        let mut backend = MockBackend::new();
        backend.video_result = Ok(4);
        // Profile 0: H.264 NV12 1080p + 4K, P010 unsupported
        backend.profiles.insert(0, Ok(H264));
        backend.formats.insert((H264, DXGI_FORMAT_NV12), Ok(true));
        backend
            .configs
            .insert((H264, 1920, 1080, DXGI_FORMAT_NV12), Ok(2));
        backend
            .configs
            .insert((H264, 3840, 2160, DXGI_FORMAT_NV12), Ok(1));
        backend
            .configs
            .insert((H264, 7680, 4320, DXGI_FORMAT_NV12), Err(-1));
        // Profile 1: GetVideoDecoderProfile fails
        backend.profiles.insert(1, Err(-2147024809));
        // Profile 2: CheckVideoDecoderFormat fails on P010 -> whole profile skipped with GUID recorded
        backend.profiles.insert(2, Ok(VP9));
        backend.formats.insert((VP9, DXGI_FORMAT_NV12), Ok(true));
        backend
            .formats
            .insert((VP9, DXGI_FORMAT_P010), Err(-2147467259));
        // Profile 3: HEVC Main10 NV12 supported (no configs) and P010 1080p + 4K + 8K
        backend.profiles.insert(3, Ok(HEVC_MAIN10));
        backend
            .formats
            .insert((HEVC_MAIN10, DXGI_FORMAT_NV12), Ok(true));
        backend
            .formats
            .insert((HEVC_MAIN10, DXGI_FORMAT_P010), Ok(true));
        backend
            .configs
            .insert((HEVC_MAIN10, 1920, 1080, DXGI_FORMAT_P010), Ok(1));
        backend
            .configs
            .insert((HEVC_MAIN10, 3840, 2160, DXGI_FORMAT_P010), Ok(1));
        backend
            .configs
            .insert((HEVC_MAIN10, 7680, 4320, DXGI_FORMAT_P010), Ok(1));

        let mut stages = Vec::new();
        let mut report = run_probe(&mut backend, |s, v| stages.push((s, v)));

        assert_eq!(report.has_error, 0);
        assert_eq!(report.has_profile_count, 1);
        assert_eq!(report.profile_count, 4);
        assert_eq!(
            stages,
            vec![
                (TRACE_BEFORE_DEVICE_CREATION, 0),
                (TRACE_BEFORE_PROFILE_LOOP, 4)
            ]
        );

        assert_eq!(report.profiles_len, 2);
        // SAFETY: `profiles` has `profiles_len` valid entries.
        let profiles =
            unsafe { std::slice::from_raw_parts(report.profiles, report.profiles_len as usize) };
        assert_eq!(
            profiles[0],
            DecodeProbeProfile {
                profile: H264,
                nv12_supported: 1,
                nv12_sizes: SIZE_1080P | SIZE_4K,
                p010_supported: 0,
                p010_sizes: 0,
            }
        );
        assert_eq!(
            profiles[1],
            DecodeProbeProfile {
                profile: HEVC_MAIN10,
                nv12_supported: 1,
                nv12_sizes: 0,
                p010_supported: 1,
                p010_sizes: SIZE_1080P | SIZE_4K | SIZE_8K,
            }
        );

        assert_eq!(report.profile_errors_len, 2);
        // SAFETY: `profile_errors` has `profile_errors_len` valid entries.
        let errors = unsafe {
            std::slice::from_raw_parts(report.profile_errors, report.profile_errors_len as usize)
        };
        assert_eq!(
            errors[0],
            DecodeProbeProfileError {
                index: 1,
                has_profile: 0,
                profile: [0; 16],
                hresult: -2147024809,
            }
        );
        assert_eq!(
            errors[1],
            DecodeProbeProfileError {
                index: 2,
                has_profile: 1,
                profile: VP9,
                hresult: -2147467259,
            }
        );

        // Release twice and on null to verify idempotence.
        // SAFETY: `report` was produced by `run_probe`.
        unsafe {
            bale_gpu_decode_probe_release(&mut report);
            assert!(report.profiles.is_null());
            assert_eq!(report.profiles_len, 0);
            assert!(report.profile_errors.is_null());
            assert_eq!(report.profile_errors_len, 0);
            bale_gpu_decode_probe_release(&mut report);
            bale_gpu_decode_probe_release(ptr::null_mut());
        }
    }
}
