//! Two D3D11.1 passes: luma, with each pixel's light into an intermediate on the side, then chroma from
//! that intermediate. All fallible preparation precedes caller-output writes.
//! The C owner serializes calls and holds the MF device's multithread protection.
use super::{cpu, types::*};
use crate::grain::gpu::{
    ContextGuard, readback_bytes, render_view, same_device, shader_view, texture, texture_desc,
};
use std::{marker::PhantomData, rc::Rc};
use windows::Win32::Foundation::{E_FAIL, E_INVALIDARG, E_NOTIMPL};
use windows::Win32::Graphics::Direct3D::{
    D3D_FEATURE_LEVEL_11_0, D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST, D3D_SRV_DIMENSION_TEXTURE2DARRAY,
};
use windows::Win32::Graphics::Direct3D10::ID3D10Multithread;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::{HRESULT, Interface, Result};

const VS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/fullscreen_vs.cso"));
// The luma pass per NV12 dither: the area average of a downscale, and one source pixel per output
// pixel ("one"). Built without BALE_DITHER_R2 they quantise NV12 with the static 8x8 Bayer threshold:
// the stage's default from 2026-11-19, now only under debug `bayerdither`.
const Y_PS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/tonemap_luma_ps.cso"));
const Y_ONE_PS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/tonemap_luma_one_ps.cso"));
const UV_PS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/tonemap_chroma_ps.cso"));
// The same built with BALE_DITHER_R2: rav1g's NV12 threshold, the stage's default since 2026-11-26.
const Y_R2_PS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/tonemap_luma_r2_ps.cso"));
const Y_ONE_R2_PS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/tonemap_luma_one_r2_ps.cso"));
const UV_R2_PS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/tonemap_chroma_r2_ps.cso"));
/// The intermediate between the passes: per output pixel its unclipped linear light (or its encoded
/// Y'CbCr under the legacy math), as half floats. Only chroma reads it. Full floats, or finer ones packed
/// into the same 8 bytes, cost the whole stage 30 to 60 % more GPU time at 4K 1:1 on the console
/// (2026-12-23, docs/gpu-tone-map.md).
const VALUES_FORMAT: DXGI_FORMAT = DXGI_FORMAT_R16G16B16A16_FLOAT;
/// The self-test's output size; its source is the same, or twice as wide and high for a downscale.
const SELF_TEST: (u32, u32) = (16, 8);

#[repr(C)]
#[derive(Clone, Copy, PartialEq)]
struct Constants {
    geometry: [u32; 4],
    flags: [u32; 4],
    tone_curve: [f32; 4],
    params: [f32; 4],
    output: [u32; 4],
}
struct Scratch {
    width: u32,
    height: u32,
    format: DXGI_FORMAT,
    texture: ID3D11Texture2D,
    views: [ID3D11ShaderResourceView; 2],
}
/// The two pass shaders of one NV12 dither, for the stage's own path (downscale or not): the driver
/// compiles a shader when it is first drawn with, 0.1 to 0.2 s each on the console, so the stage
/// creates and tests none that its film doesn't use. A dither is a shader permutation, not a cbuffer
/// bit, so neither pays for the other (P010 output is the same in both).
struct PlaneShaders {
    dither: cpu::Dither,
    y: ID3D11PixelShader,
    uv: ID3D11PixelShader,
}

impl PlaneShaders {
    fn create(device: &ID3D11Device1, dither: cpu::Dither, downscale: bool) -> Result<Self> {
        let blobs = match (dither, downscale) {
            // The default (owner, 2026-11-26): the codes rav1g's display pass writes.
            (cpu::Dither::R2, true) => [Y_R2_PS, UV_R2_PS],
            (cpu::Dither::R2, false) => [Y_ONE_R2_PS, UV_R2_PS],
            (cpu::Dither::Bayer, true) => [Y_PS, UV_PS],
            (cpu::Dither::Bayer, false) => [Y_ONE_PS, UV_PS],
        };
        let [y, uv] = blobs.map(|blob| {
            let mut shader = None;
            // SAFETY: embedded fxc bytecode; local output slot on the retained device.
            unsafe { device.CreatePixelShader(blob, None, Some(&mut shader)) }
                .and_then(|()| shader.ok_or_else(|| E_FAIL.into()))
        });
        Ok(Self {
            dither,
            y: y?,
            uv: uv?,
        })
    }
}
/// The intermediate between the two passes, as large as the output. The views keep it alive.
#[derive(Clone)]
struct Values {
    target: ID3D11RenderTargetView,
    view: ID3D11ShaderResourceView,
}

/// One picture to convert: what `apply` was given, or a self-test's.
struct Job<'a> {
    config: BaleToneMapConfig,
    input: &'a ID3D11Texture2D,
    subresource: u32,
    output: &'a ID3D11Texture2D,
    frame: &'a BaleToneMapFrameInfo,
}

/// Exclusive serialized C-ABI owner; retains the device, never the caller's textures.
pub struct ToneMapGpu {
    device: ID3D11Device1,
    config: BaleToneMapConfig,
    /// None under the debug `nostate` switch: explicit save/restore of our bindings instead.
    state: Option<ID3DDeviceContextState>,
    vs: ID3D11VertexShader,
    /// The passes of `options.dither`.
    planes: PlaneShaders,
    constants: ID3D11Buffer,
    scratch: Option<Scratch>,
    values: Values,
    /// The output formats whose self-test has passed. It runs before the first frame of a format
    /// (none under debug `noselftest`): only that frame says which format the film's output has.
    tested: Vec<DXGI_FORMAT>,
    self_test: bool,
    /// Current math, or the debug A/B words (`gammachroma`, `fixedpeak`, `bilinearchroma`,
    /// `bayerdither`).
    options: cpu::Options,
    /// The cubic's co-sited fast path (`cpu::cosited_bits`); off only in a test comparing both.
    cosited_fast_path: bool,
    /// What the constant buffer holds: apply uploads only when a frame needs other constants (a new
    /// peak from the stream's metadata, another size or colour description), normally once per stream.
    uploaded: Option<Constants>,
    /// Constant buffer uploads so far (test hook).
    uploads: u64,
    /// This stage's number in the peak report (`peak::start`), and the peak it last reported.
    stage: u64,
    peak: Option<(u32, cpu::PeakSource)>,
    #[cfg(feature = "stage-timing")]
    timing: Option<super::timing_gpu::Timing>,
    _not_send_sync: PhantomData<Rc<()>>,
}

impl ToneMapGpu {
    pub(super) fn create(device: &ID3D11Device, config: BaleToneMapConfig) -> Result<Self> {
        Self::create_with(device, config, DebugSwitches::read())
    }

    /// Test and bench hook: [`create`](Self::create) with the debug switch words `words` (the syntax
    /// of BALE_TONEMAP_DEBUG) instead of the process environment's, so that a WARP test can create a
    /// `bayerdither` stage, its create self-test included, without changing what other tests read.
    #[doc(hidden)]
    pub fn create_with_switches(
        device: &ID3D11Device,
        config: BaleToneMapConfig,
        words: &str,
    ) -> Result<Self> {
        Self::create_with(device, config, DebugSwitches::parse(words))
    }

    #[cfg(feature = "stage-timing")]
    /// The bench's stage: `words` as `create_with_switches`, but it takes no stage number and never
    /// publishes a peak, so a bench run leaves playback's peak report as it was.
    pub(super) fn create_unrecorded(
        device: &ID3D11Device,
        config: BaleToneMapConfig,
        words: &str,
    ) -> Result<Self> {
        let mut debug = DebugSwitches::parse(words);
        debug.unrecorded = true;
        Self::create_with(device, config, debug)
    }

    fn create_with(
        device: &ID3D11Device,
        config: BaleToneMapConfig,
        debug: DebugSwitches,
    ) -> Result<Self> {
        config.validate().map_err(HRESULT)?;
        if cfg!(bale_grain_no_shaders) {
            return Err(E_NOTIMPL.into());
        }
        // SAFETY: live borrowed device, metadata-only queries.
        if unsafe { device.GetFeatureLevel() }.0 < D3D_FEATURE_LEVEL_11_0.0
            || config.width > D3D11_REQ_TEXTURE2D_U_OR_V_DIMENSION
            || config.height > D3D11_REQ_TEXTURE2D_U_OR_V_DIMENSION
        {
            return Err(E_INVALIDARG.into());
        }
        let device: ID3D11Device1 = device.cast()?;
        let options = debug.options();
        let mut state = None;
        let mut vs = None;
        let mut constants = None;
        // SAFETY: valid bytecode/initialized descriptor, local output slots, retained device.
        unsafe {
            if !debug.no_state {
                device.CreateDeviceContextState(
                    0,
                    &[device.GetFeatureLevel()],
                    D3D11_SDK_VERSION,
                    &ID3D11Device::IID,
                    None,
                    Some(&mut state),
                )?;
            }
            device.CreateVertexShader(VS, None, Some(&mut vs))?;
            device.CreateBuffer(
                &D3D11_BUFFER_DESC {
                    ByteWidth: size_of::<Constants>() as u32,
                    Usage: D3D11_USAGE_DEFAULT,
                    BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
                    ..Default::default()
                },
                None,
                Some(&mut constants),
            )?;
        }
        let constants = constants.ok_or(E_FAIL)?;
        crate::memledger::track_buffer(&constants, crate::memledger::TONE_MAP)?;
        let planes = PlaneShaders::create(&device, options.dither, downscales(&config))?;
        let values = Values::create(&device, config.width, config.height)?;
        let mut gpu = Self {
            device,
            config,
            state: match (debug.no_state, state) {
                (true, _) => None,
                (false, Some(state)) => Some(state),
                (false, None) => return Err(E_FAIL.into()),
            },
            vs: vs.ok_or(E_FAIL)?,
            planes,
            constants,
            scratch: None,
            values,
            tested: Vec::new(),
            self_test: !debug.no_self_test,
            options,
            cosited_fast_path: true,
            uploaded: None,
            uploads: 0,
            stage: 0,
            peak: None,
            #[cfg(feature = "stage-timing")]
            timing: None,
            _not_send_sync: PhantomData,
        };
        #[cfg(feature = "stage-timing")]
        {
            gpu.timing = super::timing_gpu::Timing::create(&gpu.device);
        }
        // Stage numbers start at 1; 0 marks a stage that never reports (the bench's).
        if !debug.unrecorded {
            gpu.stage = super::peak::start(&gpu.config, gpu.options.fixed_peak);
        }
        Ok(gpu)
    }

    pub(super) fn apply(
        &mut self,
        context: &ID3D11DeviceContext,
        input: &ID3D11Texture2D,
        subresource: u32,
        output: &ID3D11Texture2D,
        frame: &BaleToneMapFrameInfo,
    ) -> Result<()> {
        let job = Job {
            config: self.config,
            input,
            subresource,
            output,
            frame,
        };
        let format = self.check(context, &job)?;
        if self.self_test && !self.tested.contains(&format) {
            self.run_self_test(context, format)?;
            self.tested.push(format);
        }
        let values = self.values.clone();
        self.draw(context, &job, &values)?;
        self.note_peak(frame);
        Ok(())
    }

    /// Reports this stage's peak when it changes (the first PQ or HLG frame, or new metadata), for
    /// Bale's once-per-stream log line. SDR frames have no tone curve and leave it as it was.
    fn note_peak(&mut self, frame: &BaleToneMapFrameInfo) {
        if self.stage == 0 || cpu::mode(frame.transfer) == cpu::MODE_SDR {
            return;
        }
        let (nits, source) = cpu::source_peak(&self.config, frame, self.options.fixed_peak);
        if self.peak != Some((nits.to_bits(), source)) {
            self.peak = Some((nits.to_bits(), source));
            super::peak::publish(self.stage, frame, (nits, source), self.options.fixed_peak);
        }
    }

    /// Test hook: switch between the current math and the legacy one (debug `gammachroma`) on one
    /// handle, so a WARP test can compare both on the same frame.
    #[doc(hidden)]
    pub fn set_method(&mut self, method: cpu::Method) {
        self.options.method = method;
    }

    /// Test hook: all debug A/B options at once (`gammachroma`, `fixedpeak`, `bilinearchroma`,
    /// `bayerdither`). Another dither creates that dither's plane shaders.
    #[doc(hidden)]
    pub fn set_options(&mut self, options: cpu::Options) -> Result<()> {
        if options.dither != self.planes.dither {
            self.planes =
                PlaneShaders::create(&self.device, options.dither, downscales(&self.config))?;
        }
        self.options = options;
        Ok(())
    }

    /// The stage's NV12 dither (tests).
    #[doc(hidden)]
    pub fn dither(&self) -> cpu::Dither {
        self.planes.dither
    }

    /// Test hook: turn the cubic's co-sited fast path off, so a WARP test can check that it gives
    /// exactly what the full 16-tap filter gives.
    #[doc(hidden)]
    pub fn set_cosited_fast_path(&mut self, on: bool) {
        self.cosited_fast_path = on;
    }

    /// Test hook: this stage's number in the peak report (`bale_tonemap_peak_read`).
    #[doc(hidden)]
    pub fn peak_stage(&self) -> u64 {
        self.stage
    }

    /// Test hook: how often a draw uploaded the constant buffer (self-test draws included).
    #[doc(hidden)]
    pub fn constant_uploads(&self) -> u64 {
        self.uploads
    }

    /// Everything `apply` can refuse, before any work; gives the output's format.
    fn check(&self, context: &ID3D11DeviceContext, job: &Job) -> Result<DXGI_FORMAT> {
        job.frame.validate().map_err(HRESULT)?;
        // SAFETY: live borrowed resources; COM metadata queries only.
        unsafe {
            if context.GetType() != D3D11_DEVICE_CONTEXT_IMMEDIATE
                || !same_device(&self.device, &context.GetDevice()?)?
                || !same_device(&self.device, &job.input.GetDevice()?)?
                || !same_device(&self.device, &job.output.GetDevice()?)?
            {
                return Err(E_INVALIDARG.into());
            }
        }
        let (src, dst) = descriptions(job);
        validate_descs(&job.config, &src, &dst, job.subresource)?;
        Ok(dst.Format)
    }

    /// The two passes, for a job that passed [`Self::check`] (or a self-test's own textures), with an
    /// intermediate as large as its output.
    fn draw(&mut self, context: &ID3D11DeviceContext, job: &Job, values: &Values) -> Result<()> {
        let Job {
            config,
            input,
            subresource,
            output,
            frame,
        } = job;
        let (src, dst) = descriptions(job);
        let context: ID3D11DeviceContext1 = context.cast()?;
        let multithread: ID3D10Multithread = context.cast()?;
        // Views and all allocation are prepared before a copy, draw or context swap.
        // ABI 2: the output's own format picks the plane views and the shaders' quantization.
        let ten_bit = dst.Format == DXGI_FORMAT_P010;
        let (luma_view, chroma_view) = if ten_bit {
            (DXGI_FORMAT_R16_UNORM, DXGI_FORMAT_R16G16_UNORM)
        } else {
            (DXGI_FORMAT_R8_UNORM, DXGI_FORMAT_R8G8_UNORM)
        };
        let targets = [
            render_view(&self.device, output, luma_view)?,
            render_view(&self.device, output, chroma_view)?,
        ];
        // Read shader-readable sources in place (e.g. rav1g's output textures). Decoder arrays are
        // always copied first, even with an SRV bind: desktop D3D11 refuses such views, and on the
        // Xbox reading d3d11va arrays through SRVs cost more memory than the copy (retired 2026-11-24).
        let eight_bit_input = src.Format == DXGI_FORMAT_NV12;
        let direct = read_in_place(src.BindFlags);
        let views = if direct {
            source_views(&self.device, input, *subresource, eight_bit_input)?
        } else {
            if self.scratch.as_ref().is_none_or(|s| {
                s.width != src.Width || s.height != src.Height || s.format != src.Format
            }) {
                let texture = texture(
                    crate::memledger::TONE_MAP,
                    &self.device,
                    &texture_desc(
                        src.Width,
                        src.Height,
                        src.Format,
                        D3D11_BIND_SHADER_RESOURCE.0 as u32,
                    ),
                    None,
                )?;
                let views = source_views(&self.device, &texture, 0, eight_bit_input)?;
                self.scratch = Some(Scratch {
                    width: src.Width,
                    height: src.Height,
                    format: src.Format,
                    texture,
                    views,
                });
            }
            self.scratch.as_ref().ok_or(E_FAIL)?.views.clone()
        };
        let (source_width, source_height) = config.source_size();
        // PQ: the stream's MaxCLL / mastering peak (debug `fixedpeak`: the config's).
        let (source_peak, _) = cpu::source_peak(config, frame, self.options.fixed_peak);
        let constants = Constants {
            geometry: [source_width, source_height, src.Width, src.Height],
            flags: [
                config.curve,
                u32::from(frame.matrix == 9),
                u32::from(frame.full_range),
                cpu::mode(frame.transfer),
            ],
            tone_curve: cpu::curve_constants(source_peak, config.target_white_nits, config.curve),
            params: [
                config.target_white_nits,
                config.desat,
                if ten_bit { 1.0 } else { 0.0 },
                0.0,
            ],
            output: [
                config.width,
                config.height,
                u32::from(eight_bit_input),
                cpu::method_word(frame, self.options)
                    | if self.cosited_fast_path {
                        cpu::cosited_bits(config)
                    } else {
                        0
                    },
            ],
        };
        // Fail before queueing work, never return an error after changing the caller's output.
        // D3D11 Draw/Copy/Update queue void commands; asynchronous loss belongs to the caller.
        // SAFETY: `self.device` is owned by the stage; GetDeviceRemovedReason only reads its state.
        unsafe { self.device.GetDeviceRemovedReason()? };
        let copy_source = if direct {
            None
        } else {
            Some(&self.scratch.as_ref().ok_or(E_FAIL)?.texture)
        };
        // Private state isolates all bindings and is restored even if Rust unwinds. The debug
        // `nostate` path saves and restores only what the draw touches, without ClearState.
        let guard = match &self.state {
            Some(state) => {
                let guard = Guard::Swapped(ContextGuard::enter(&context, &multithread, state));
                // SAFETY: our private context state is current; clearing it leaves the caller's intact.
                unsafe { context.ClearState() };
                guard
            }
            None => Guard::Saved(Box::new(SavedBindings::enter(&context, &multithread))),
        };
        // Debug timing ends its start event here, before the stage's first command, and its end
        // event after the last draw, inside this lock and private state (timing_gpu.rs).
        #[cfg(feature = "stage-timing")]
        let timing_slot = self.timing.as_mut().and_then(|t| t.begin(&context));
        // SAFETY: descriptors, devices, slice, dimensions and binds checked above. No flush in apply
        // (a measured apply of a stage-timing build requests two submissions, timing_gpu.rs).
        unsafe {
            if let Some(copy_source) = copy_source {
                context.CopySubresourceRegion(copy_source, 0, 0, 0, 0, *input, *subresource, None);
            }
            // The buffer keeps its contents across context-state swaps: upload only what changed.
            if self.uploaded != Some(constants) {
                context.UpdateSubresource(
                    &self.constants,
                    0,
                    None,
                    (&constants as *const Constants).cast(),
                    0,
                    0,
                );
                self.uploaded = Some(constants);
                self.uploads += 1;
            }
            context.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            context.VSSetShader(&self.vs, None);
            context.PSSetConstantBuffers(0, Some(&[Some(self.constants.clone())]));
            context.PSSetShaderResources(0, Some(&views.map(Some)));
            for (plane, shader) in [&self.planes.y, &self.planes.uv].into_iter().enumerate() {
                context.RSSetViewports(Some(&[D3D11_VIEWPORT {
                    Width: (config.width >> plane) as f32,
                    Height: (config.height >> plane) as f32,
                    MinDepth: 0.0,
                    MaxDepth: 1.0,
                    ..Default::default()
                }]));
                let target = Some(targets[plane].clone());
                if plane == 0 {
                    context.OMSetRenderTargets(Some(&[target, Some(values.target.clone())]), None);
                } else {
                    context.OMSetRenderTargets(Some(&[target]), None);
                    // Bound only now that the intermediate is no longer a render target.
                    context.PSSetShaderResources(2, Some(&[Some(values.view.clone())]));
                }
                context.PSSetShader(shader, None);
                context.Draw(3, 0);
            }
        }
        #[cfg(feature = "stage-timing")]
        if let (Some(timing), Some(slot)) = (&mut self.timing, timing_slot) {
            timing.end(&context, slot);
        }
        drop(guard);
        Ok(())
    }

    /// Draws a small pattern of known colours to an output of `format` and compares it with the CPU's
    /// result, before the stage's first picture of that format. It takes the film's own path (the same
    /// shaders, a downscale if the film has one), so what the driver compiles for it is what the film
    /// needs, and nothing else: until 2026-12-23 every stage tested the 1:1 path, which a downscaled film
    /// never used, and the first film after the app's start waited 2.9 s for those shaders on the console.
    fn run_self_test(&mut self, context: &ID3D11DeviceContext, format: DXGI_FORMAT) -> Result<()> {
        // Not a picture: no stage timing (it counts applies).
        #[cfg(feature = "stage-timing")]
        let timing = self.timing.take();
        let result = self.self_test_draws(context, format);
        // The film's first picture chooses the size of the copy that is kept.
        self.scratch = None;
        #[cfg(feature = "stage-timing")]
        {
            self.timing = timing;
        }
        result
    }

    fn self_test_draws(
        &mut self,
        context: &ID3D11DeviceContext,
        format: DXGI_FORMAT,
    ) -> Result<()> {
        let (width, height) = SELF_TEST;
        let ((source_width, source_height), reserved) = if downscales(&self.config) {
            let source = (2 * width, 2 * height);
            (source, [source.0, source.1, 0, 0])
        } else {
            (SELF_TEST, [0; 4])
        };
        let config = BaleToneMapConfig {
            width,
            height,
            reserved,
            ..self.config
        };
        let values = Values::create(&self.device, width, height)?;
        let ten_bit = format == DXGI_FORMAT_P010;
        for full_range in [0, 1] {
            let frame = BaleToneMapFrameInfo {
                transfer: 16,
                primaries: 9,
                matrix: 9,
                full_range,
                ..Default::default()
            };
            let pattern = cpu::test_pattern(source_width, source_height, true, full_range == 1);
            let data = D3D11_SUBRESOURCE_DATA {
                pSysMem: pattern.as_ptr().cast(),
                SysMemPitch: 2 * source_width,
                SysMemSlicePitch: 0,
            };
            for bind in [0, D3D11_BIND_SHADER_RESOURCE.0 as u32] {
                let input = texture(
                    crate::memledger::TONE_MAP,
                    &self.device,
                    &texture_desc(source_width, source_height, DXGI_FORMAT_P010, bind),
                    Some(&data),
                )?;
                let output = texture(
                    crate::memledger::TONE_MAP,
                    &self.device,
                    &texture_desc(
                        width,
                        height,
                        format,
                        (D3D11_BIND_RENDER_TARGET | D3D11_BIND_SHADER_RESOURCE).0 as u32,
                    ),
                    None,
                )?;
                let job = Job {
                    config,
                    input: &input,
                    subresource: 0,
                    output: &output,
                    frame: &frame,
                };
                self.draw(context, &job, &values)?;
                let mut read_desc = texture_desc(width, height, format, 0);
                read_desc.Usage = D3D11_USAGE_STAGING;
                read_desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
                let readback = texture(crate::memledger::TONE_MAP, &self.device, &read_desc, None)?;
                // SAFETY: private matching resources on the caller's protected immediate context.
                unsafe { context.CopyResource(&readback, &output) };
                let (bytes_per_row, rows) = (
                    width as usize * if ten_bit { 2 } else { 1 },
                    height as usize * 3 / 2,
                );
                let actual = readback_bytes(context, &readback, bytes_per_row, rows)?;
                let (sw, sh, options) = (source_width, source_height, self.options);
                if ten_bit {
                    cpu::reference_p010_with(&config, &frame, &pattern, sw, sh, options)
                        .and_then(|expected| compare_self_test_p010(&actual, &expected))
                } else {
                    cpu::reference_with(&config, &frame, &pattern, sw, sh, options)
                        .and_then(|expected| compare_self_test(&actual, &expected))
                }
                .map_err(HRESULT)?;
            }
        }
        Ok(())
    }
}

/// The descriptions of a job's two textures.
fn descriptions(job: &Job) -> (D3D11_TEXTURE2D_DESC, D3D11_TEXTURE2D_DESC) {
    let mut src = D3D11_TEXTURE2D_DESC::default();
    let mut dst = D3D11_TEXTURE2D_DESC::default();
    // SAFETY: live borrowed textures; local descriptors.
    unsafe {
        job.input.GetDesc(&mut src);
        job.output.GetDesc(&mut dst);
    }
    (src, dst)
}

/// The configured output is smaller than the visible source (area downscale).
fn downscales(config: &BaleToneMapConfig) -> bool {
    config.source_size() != (config.width, config.height)
}

impl Values {
    fn create(device: &ID3D11Device1, width: u32, height: u32) -> Result<Self> {
        let texture = texture(
            crate::memledger::TONE_MAP,
            device,
            &texture_desc(
                width,
                height,
                VALUES_FORMAT,
                (D3D11_BIND_RENDER_TARGET | D3D11_BIND_SHADER_RESOURCE).0 as u32,
            ),
            None,
        )?;
        Ok(Self {
            target: render_view(device, &texture, VALUES_FORMAT)?,
            view: shader_view(device, &texture, VALUES_FORMAT)?,
        })
    }
}

fn validate_descs(
    config: &BaleToneMapConfig,
    src: &D3D11_TEXTURE2D_DESC,
    dst: &D3D11_TEXTURE2D_DESC,
    subresource: u32,
) -> Result<()> {
    let required = (D3D11_BIND_RENDER_TARGET | D3D11_BIND_SHADER_RESOURCE).0 as u32;
    if (src.Format != DXGI_FORMAT_P010 && src.Format != DXGI_FORMAT_NV12)
        || (dst.Format != DXGI_FORMAT_NV12 && dst.Format != DXGI_FORMAT_P010)
        || src.MipLevels != 1
        || subresource >= src.ArraySize
        || src.Width < config.source_size().0
        || src.Height < config.source_size().1
        || !src.Width.is_multiple_of(2)
        || !src.Height.is_multiple_of(2)
        || dst.Width != config.width
        || dst.Height != config.height
        || dst.MipLevels != 1
        || dst.ArraySize != 1
        || dst.Usage != D3D11_USAGE_DEFAULT
        || dst.BindFlags & required != required
        || [src, dst]
            .iter()
            .any(|d| d.SampleDesc.Count != 1 || d.SampleDesc.Quality != 0)
    {
        return Err(E_INVALIDARG.into());
    }
    Ok(())
}

/// P010 readback bytes (little-endian u16, code << 6) against unshifted 10-bit codes; the
/// 8-bit tolerance of 3 codes scales to 12, and the six padding bits must be zero.
pub(crate) fn compare_self_test_p010(
    actual: &[u8],
    expected: &[u16],
) -> std::result::Result<(), i32> {
    if actual.len() != expected.len() * 2
        || actual
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&b| u16::from_le_bytes(b))
            .zip(expected)
            .any(|(a, &b)| a & 0x3F != 0 || (a >> 6).abs_diff(b) > 12)
    {
        Err(BALE_TONEMAP_E_SELFTEST)
    } else {
        Ok(())
    }
}

pub(crate) fn compare_self_test(actual: &[u8], expected: &[u8]) -> std::result::Result<(), i32> {
    if actual.len() != expected.len()
        || actual
            .iter()
            .zip(expected)
            .any(|(&a, &b)| a.abs_diff(b) > 3)
    {
        Err(BALE_TONEMAP_E_SELFTEST)
    } else {
        Ok(())
    }
}

/// Whether apply reads the source in place: it needs a shader-resource bind and must be neither a
/// decoder nor an encoder surface. Everything else is copied into the private scratch texture first.
fn read_in_place(bind_flags: u32) -> bool {
    bind_flags & D3D11_BIND_SHADER_RESOURCE.0 as u32 != 0
        && bind_flags & (D3D11_BIND_DECODER | D3D11_BIND_VIDEO_ENCODER).0 as u32 == 0
}

fn source_views(
    device: &ID3D11Device,
    texture: &ID3D11Texture2D,
    slice: u32,
    eight_bit: bool,
) -> Result<[ID3D11ShaderResourceView; 2]> {
    let view = |format| -> Result<ID3D11ShaderResourceView> {
        let desc = D3D11_SHADER_RESOURCE_VIEW_DESC {
            Format: format,
            ViewDimension: D3D_SRV_DIMENSION_TEXTURE2DARRAY,
            Anonymous: D3D11_SHADER_RESOURCE_VIEW_DESC_0 {
                Texture2DArray: D3D11_TEX2D_ARRAY_SRV {
                    MostDetailedMip: 0,
                    MipLevels: 1,
                    FirstArraySlice: slice,
                    ArraySize: 1,
                },
            },
        };
        let mut result = None;
        // SAFETY: validated P010/NV12 SRV texture and array slice; format selects D3D11.1's plane.
        unsafe { device.CreateShaderResourceView(texture, Some(&desc), Some(&mut result))? };
        result.ok_or_else(|| E_FAIL.into())
    };
    if eight_bit {
        Ok([view(DXGI_FORMAT_R8_UINT)?, view(DXGI_FORMAT_R8G8_UINT)?])
    } else {
        Ok([view(DXGI_FORMAT_R16_UINT)?, view(DXGI_FORMAT_R16G16_UINT)?])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn decoder_arrays_accept_each_slice_and_reject_out_of_bounds_before_commands() {
        let config = BaleToneMapConfig {
            width: 12,
            height: 6,
            curve: 1,
            source_peak_nits: 1000.0,
            target_white_nits: 100.0,
            ..Default::default()
        };
        let mut src = texture_desc(16, 8, DXGI_FORMAT_P010, D3D11_BIND_DECODER.0 as u32);
        src.ArraySize = 16;
        let dst = texture_desc(
            12,
            6,
            DXGI_FORMAT_NV12,
            (D3D11_BIND_RENDER_TARGET | D3D11_BIND_SHADER_RESOURCE).0 as u32,
        );
        for slice in 0..16 {
            assert!(validate_descs(&config, &src, &dst, slice).is_ok());
        }
        assert_eq!(
            validate_descs(&config, &src, &dst, 16).unwrap_err().code(),
            E_INVALIDARG
        );
        assert_eq!(
            validate_descs(&config, &src, &dst, u32::MAX)
                .unwrap_err()
                .code(),
            E_INVALIDARG
        );
        for bind in [
            0,
            D3D11_BIND_DECODER.0 as u32,
            D3D11_BIND_SHADER_RESOURCE.0 as u32,
        ] {
            src.BindFlags = bind;
            assert!(validate_descs(&config, &src, &dst, 15).is_ok());
        }
    }

    #[test]
    fn only_shader_readable_non_decoder_sources_are_read_in_place() {
        let srv = D3D11_BIND_SHADER_RESOURCE.0 as u32;
        let decoder = D3D11_BIND_DECODER.0 as u32;
        let encoder = D3D11_BIND_VIDEO_ENCODER.0 as u32;
        let writable = (D3D11_BIND_RENDER_TARGET | D3D11_BIND_UNORDERED_ACCESS).0 as u32;
        assert!(read_in_place(srv));
        assert!(read_in_place(srv | writable));
        // Decoder arrays are always copied first, with or without a shader-resource bind.
        assert!(!read_in_place(decoder | srv));
        assert!(!read_in_place(decoder));
        assert!(!read_in_place(0));
        assert!(!read_in_place(writable));
        assert!(!read_in_place(encoder | srv));
    }

    #[test]
    fn self_test_mismatch_has_its_own_hresult() {
        assert!(compare_self_test(&[16, 128, 235], &[19, 128, 232]).is_ok());
        assert_eq!(
            compare_self_test(&[16, 128, 235], &[20, 128, 235]),
            Err(BALE_TONEMAP_E_SELFTEST)
        );
        assert_eq!(compare_self_test(&[], &[16]), Err(BALE_TONEMAP_E_SELFTEST));
    }
}

/// Debug-only switches for the opens-to-failure investigation (2026-11-17), read once per create
/// from the process environment variable BALE_TONEMAP_DEBUG: `noselftest` skips the create-time
/// self-test; `nostate` replaces the ID3DDeviceContextState swap with an explicit save/restore;
/// `gammachroma` (2026-11-22, quality/cost A/B) restores the
/// pre-2026-11-22 math: per-source-pixel clip, left input siting, output chroma filtered from
/// encoded Cb/Cr ([`cpu::Method::Legacy`]); `fixedpeak` (2026-11-24, A/B) tone-maps PQ from the
/// config's source peak as before, not from the stream's MaxCLL / mastering metadata;
/// `bilinearchroma` (2026-11-24, quality/cost A/B) upsamples the input chroma bilinearly as before
/// instead of with Catmull-Rom; `bayerdither` (2026-11-26, when rav1g's R2 threshold became the
/// default, [`cpu::Dither::R2`]) dithers NV12 output with the static 8x8 Bayer threshold as before
/// ([`cpu::Dither::Bayer`]). Retired words are ignored like any unknown word: `r2dither` (it chose R2
/// until then) and `nostaged` (until 2026-12-23: each plane evaluated the source for itself).
#[derive(Clone, Copy, Default)]
struct DebugSwitches {
    no_self_test: bool,
    no_state: bool,
    gamma_chroma: bool,
    fixed_peak: bool,
    bilinear_chroma: bool,
    bayer_dither: bool,
    /// Not a word: the bench's stages (`create_unrecorded`) never touch the peak report that
    /// playback's once-per-stream log line reads.
    unrecorded: bool,
}

impl DebugSwitches {
    fn read() -> Self {
        let value = std::env::var("BALE_TONEMAP_DEBUG").unwrap_or_default();
        Self::parse(&value)
    }

    fn parse(value: &str) -> Self {
        let mut switches = Self::default();
        for word in value.split([',', ' ']).filter(|w| !w.is_empty()) {
            match word {
                "noselftest" => switches.no_self_test = true,
                "nostate" => switches.no_state = true,
                "gammachroma" => switches.gamma_chroma = true,
                "fixedpeak" => switches.fixed_peak = true,
                "bilinearchroma" => switches.bilinear_chroma = true,
                "bayerdither" => switches.bayer_dither = true,
                _ => {}
            }
        }
        switches
    }

    /// The stage math these words choose (the self-test checks the same).
    fn options(&self) -> cpu::Options {
        cpu::Options {
            method: if self.gamma_chroma {
                cpu::Method::Legacy
            } else {
                cpu::Method::Linear
            },
            fixed_peak: self.fixed_peak,
            bilinear_chroma: self.bilinear_chroma,
            dither: if self.bayer_dither {
                cpu::Dither::Bayer
            } else {
                cpu::Dither::R2
            },
        }
    }
}

enum Guard {
    Swapped(#[allow(dead_code)] ContextGuard),
    Saved(#[allow(dead_code)] Box<SavedBindings>),
}

/// Holds the multithread lock and every binding the tone-map draw changes, and puts them back on
/// drop, so the caller's (MF's) state survives without a context-state swap or ClearState.
struct SavedBindings {
    context: ID3D11DeviceContext1,
    multithread: ID3D10Multithread,
    topology: windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY,
    layout: Option<ID3D11InputLayout>,
    vs: Option<ID3D11VertexShader>,
    ps: Option<ID3D11PixelShader>,
    gs: Option<ID3D11GeometryShader>,
    hs: Option<ID3D11HullShader>,
    ds: Option<ID3D11DomainShader>,
    ps_constants: [Option<ID3D11Buffer>; 1],
    ps_views: [Option<ID3D11ShaderResourceView>; 3],
    rasterizer: Option<ID3D11RasterizerState>,
    viewport_count: u32,
    viewports: [D3D11_VIEWPORT; D3D11_VIEWPORT_AND_SCISSORRECT_OBJECT_COUNT_PER_PIPELINE as usize],
    targets: [Option<ID3D11RenderTargetView>; D3D11_SIMULTANEOUS_RENDER_TARGET_COUNT as usize],
    depth: Option<ID3D11DepthStencilView>,
    blend: Option<ID3D11BlendState>,
    blend_factor: [f32; 4],
    sample_mask: u32,
    depth_state: Option<ID3D11DepthStencilState>,
    stencil_ref: u32,
}

impl SavedBindings {
    fn enter(context: &ID3D11DeviceContext1, multithread: &ID3D10Multithread) -> Self {
        // SAFETY: live interfaces; the lock is taken before any read and released in Drop.
        unsafe {
            multithread.Enter();
            let mut saved = Self {
                context: context.clone(),
                multithread: multithread.clone(),
                topology: context.IAGetPrimitiveTopology(),
                layout: context.IAGetInputLayout().ok(),
                vs: None,
                ps: None,
                gs: None,
                hs: None,
                ds: None,
                ps_constants: Default::default(),
                ps_views: Default::default(),
                rasterizer: context.RSGetState().ok(),
                viewport_count: D3D11_VIEWPORT_AND_SCISSORRECT_OBJECT_COUNT_PER_PIPELINE,
                viewports: Default::default(),
                targets: Default::default(),
                depth: None,
                blend: None,
                blend_factor: [0.0; 4],
                sample_mask: 0,
                depth_state: None,
                stencil_ref: 0,
            };
            context.VSGetShader(&mut saved.vs, None, None);
            context.PSGetShader(&mut saved.ps, None, None);
            context.GSGetShader(&mut saved.gs, None, None);
            context.HSGetShader(&mut saved.hs, None, None);
            context.DSGetShader(&mut saved.ds, None, None);
            context.PSGetConstantBuffers(0, Some(&mut saved.ps_constants));
            context.PSGetShaderResources(0, Some(&mut saved.ps_views));
            context.RSGetViewports(
                &mut saved.viewport_count,
                Some(saved.viewports.as_mut_ptr()),
            );
            context.OMGetRenderTargets(Some(&mut saved.targets), Some(&mut saved.depth));
            context.OMGetBlendState(
                Some(&mut saved.blend),
                Some(&mut saved.blend_factor),
                Some(&mut saved.sample_mask),
            );
            context
                .OMGetDepthStencilState(Some(&mut saved.depth_state), Some(&mut saved.stencil_ref));
            // Neutral fixed-function state for a full-screen triangle; the draw sets the rest.
            context.IASetInputLayout(None);
            context.GSSetShader(None, None);
            context.HSSetShader(None, None);
            context.DSSetShader(None, None);
            context.RSSetState(None);
            context.OMSetBlendState(None, None, u32::MAX);
            context.OMSetDepthStencilState(None, 0);
            saved
        }
    }
}

impl Drop for SavedBindings {
    fn drop(&mut self) {
        let c = &self.context;
        // SAFETY: restores the bindings captured in enter, still under the lock. No allocation,
        // no fallible calls and no Flush, including during unwinding.
        unsafe {
            c.PSSetShaderResources(0, Some(&[None, None, None]));
            c.OMSetRenderTargets(Some(&self.targets), self.depth.as_ref());
            c.IASetPrimitiveTopology(self.topology);
            c.IASetInputLayout(self.layout.as_ref());
            c.VSSetShader(self.vs.as_ref(), None);
            c.PSSetShader(self.ps.as_ref(), None);
            c.GSSetShader(self.gs.as_ref(), None);
            c.HSSetShader(self.hs.as_ref(), None);
            c.DSSetShader(self.ds.as_ref(), None);
            c.PSSetConstantBuffers(0, Some(&self.ps_constants));
            c.PSSetShaderResources(0, Some(&self.ps_views));
            c.RSSetState(self.rasterizer.as_ref());
            let count = (self.viewport_count as usize).min(self.viewports.len());
            c.RSSetViewports(Some(&self.viewports[..count]));
            c.OMSetBlendState(
                self.blend.as_ref(),
                Some(&self.blend_factor),
                self.sample_mask,
            );
            c.OMSetDepthStencilState(self.depth_state.as_ref(), self.stencil_ref);
            self.multithread.Leave();
        }
    }
}

#[cfg(test)]
mod debug_switch_tests {
    use super::DebugSwitches;

    #[test]
    fn parses_known_words_only() {
        let both = DebugSwitches::parse("noselftest,nostate");
        assert!(both.no_self_test && both.no_state);
        let none = DebugSwitches::parse("");
        assert!(!none.no_self_test && !none.no_state);
        let one = DebugSwitches::parse("nostate other");
        assert!(!one.no_self_test && one.no_state);
        assert!(!one.gamma_chroma);
        let ab = DebugSwitches::parse("gammachroma,noselftest");
        assert!(ab.gamma_chroma && ab.no_self_test && !ab.no_state && !ab.fixed_peak);
        let peak = DebugSwitches::parse("fixedpeak");
        assert!(peak.fixed_peak && !peak.gamma_chroma && !peak.no_self_test);
        assert!(DebugSwitches::parse("gammachroma fixedpeak").fixed_peak);
        let chroma = DebugSwitches::parse("bilinearchroma,gammachroma");
        assert!(chroma.bilinear_chroma && chroma.gamma_chroma && !chroma.fixed_peak);
        assert!(!peak.bilinear_chroma);
        // R2 (the default since 2026-11-26) unless `bayerdither` is given; the word combines with the
        // others.
        assert_eq!(chroma.options().dither, super::cpu::Dither::R2);
        assert_eq!(none.options(), super::cpu::Options::default());
        assert_eq!(none.options().dither, super::cpu::Dither::R2);
        let bayer = DebugSwitches::parse("nostate bayerdither");
        assert!(bayer.bayer_dither && bayer.no_state && !bayer.bilinear_chroma);
        assert_eq!(
            bayer.options(),
            super::cpu::Options {
                dither: super::cpu::Dither::Bayer,
                ..Default::default()
            }
        );
        assert!(!DebugSwitches::parse("bayer,dither,BayerDither").bayer_dither);
        // The retired A/B words change nothing.
        let retired = DebugSwitches::parse("r2dither,nostaged");
        assert!(!retired.bayer_dither);
        assert_eq!(retired.options(), super::cpu::Options::default());
    }
}
