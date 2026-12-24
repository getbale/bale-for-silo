//! The compute pass's shaders, compiled ahead of the film that needs one. The driver compiles a shader when it
//! first runs: 0.2 to 0.8 s each on a Series X (2026-12-24), which the first film would spend before its first
//! picture. It keeps the result for every device of the process, so running each once on a private device, while
//! nothing plays, is enough. Nothing survives the app's end: every start needs it again.
use super::{gpu::ToneMapGpu, types::*};
use crate::grain::gpu::{texture, texture_desc};
use windows::Win32::Foundation::{E_POINTER, HMODULE};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_FEATURE_LEVEL};
use windows::Win32::Graphics::Direct3D10::ID3D10Multithread;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::{Interface, Result};

const PQ: u8 = 16;
const HLG: u8 = 18;
const SDR: u8 = 1;

/// One of the pass's builds: source pixels per output pixel and axis, and the source's H.273 transfer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Build {
    ratio: u32,
    transfer: u8,
}

/// The builds films can need on this display, the likeliest first. 4K is drawn at half its size on a 1080p
/// display only; everything else keeps its size or needs the pixel passes. HDR is tone mapped for SDR displays
/// only. `width` 0: an unknown display, which may be 1080p.
fn builds(width: u32, sdr_display: bool) -> impl Iterator<Item = Build> {
    let halves = matches!(width, 0 | 1920);
    let transfers = [PQ, SDR, HLG];
    let wanted = transfers
        .into_iter()
        .filter(move |&t| sdr_display || t == SDR);
    wanted.flat_map(move |transfer| {
        let ratios = [2, 1].into_iter().filter(move |&r| halves || r == 1);
        ratios.map(move |ratio| Build { ratio, transfer })
    })
}

/// Compiles build number `step` for this display on a hardware device of its own and waits for it. False: there
/// are no more. An error, or a build the GPU can't be trusted with, costs a film nothing: its stage finds out
/// itself and draws with the pixel passes.
pub(super) fn run(width: u32, sdr_display: bool, step: u32) -> Result<bool> {
    match builds(width, sdr_display).nth(step as usize) {
        Some(build) => compile(&create_device()?, build).map(|_| true),
        None => Ok(false),
    }
}

/// Fresh default-adapter hardware device, as the engine session makes one per open; also the debug probes'.
pub(crate) fn create_device() -> Result<ID3D11Device> {
    let mut device = None;
    // SAFETY: plain hardware device creation with a live output slot.
    unsafe {
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_VIDEO_SUPPORT | D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut device),
            Some(&mut D3D_FEATURE_LEVEL::default()),
            None,
        )?
    };
    device.ok_or_else(|| E_POINTER.into())
}

/// Draws a tiny picture with `build`: the stage's self-test runs the shader first and waits for its result.
/// True if the compute pass drew it.
fn compile(device: &ID3D11Device, build: Build) -> Result<bool> {
    let (width, height) = (16, 8);
    let source = (build.ratio * width, build.ratio * height);
    let config = BaleToneMapConfig {
        width,
        height,
        curve: 1,
        source_peak_nits: 1000.0,
        target_white_nits: 100.0,
        reserved: [source.0, source.1, 0, 0],
        ..Default::default()
    };
    let colours = if build.transfer == SDR { 1 } else { 9 };
    let frame = BaleToneMapFrameInfo {
        transfer: build.transfer,
        primaries: colours,
        matrix: colours,
        ..Default::default()
    };
    let make = |(width, height), bind: D3D11_BIND_FLAG| {
        let desc = texture_desc(width, height, DXGI_FORMAT_NV12, bind.0 as u32);
        texture(crate::memledger::TONE_MAP, device, &desc, None)
    };
    let input = make(source, D3D11_BIND_SHADER_RESOURCE)?;
    let output = make(
        (width, height),
        D3D11_BIND_RENDER_TARGET | D3D11_BIND_SHADER_RESOURCE | D3D11_BIND_UNORDERED_ACCESS,
    )?;
    let multithread: ID3D10Multithread = device.cast()?;
    // SAFETY: live interfaces; this thread is the device's only user.
    let context = unsafe {
        let _ = multithread.SetMultithreadProtected(true);
        device.GetImmediateContext()?
    };
    let mut stage = ToneMapGpu::create_unrecorded(device, config, "")?;
    stage.apply(&context, &input, 0, &output, &frame)?;
    // SAFETY: live context; nothing else uses this device.
    unsafe {
        context.ClearState();
        context.Flush();
    }
    Ok(stage.drew_with_compute())
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_WARP;

    fn listed(width: u32, sdr_display: bool) -> Vec<(u32, u8)> {
        let builds = builds(width, sdr_display);
        builds.map(|b| (b.ratio, b.transfer)).collect()
    }

    #[test]
    fn a_display_gets_the_builds_its_films_can_need() {
        let all = [(2, PQ), (1, PQ), (2, SDR), (1, SDR), (2, HLG), (1, HLG)];
        assert_eq!(listed(1920, true), all);
        assert_eq!(listed(0, true), all, "an unknown display");
        for other in [1280, 2560, 3840] {
            assert_eq!(listed(other, true), [(1, PQ), (1, SDR), (1, HLG)]);
        }
        assert_eq!(listed(1920, false), [(2, SDR), (1, SDR)]);
        assert_eq!(listed(3840, false), [(1, SDR)]);
    }

    #[test]
    fn every_build_is_compiled_by_the_compute_pass() {
        let mut device = None;
        // SAFETY: software device creation with a live output slot.
        unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_WARP,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_FLAG(0),
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                None,
            )
            .unwrap()
        };
        let device = device.unwrap();
        for build in builds(1920, true) {
            assert!(compile(&device, build).unwrap(), "{build:?}");
        }
    }
}
