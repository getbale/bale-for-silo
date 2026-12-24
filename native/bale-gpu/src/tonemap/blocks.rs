//! The stage's compute pass (shaders/tonemap_blocks_cs.hlsl): one dispatch for what the two pixel passes do,
//! into an output that takes unordered writes and is as large as the visible source or half as large.
//! gpu.rs chooses the pass, gives it the source's views and keeps the context's state; the math and its
//! reference (cpu.rs) are the pixel passes'.
use super::{
    cpu,
    tables::{self, Place},
    types::*,
};
use crate::grain::gpu::plane_formats;
use windows::Win32::Foundation::{E_FAIL, E_INVALIDARG};
use windows::Win32::Graphics::Direct3D::D3D_SRV_DIMENSION_BUFFER;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::Result;

/// The shader's builds, by source pixels per output pixel and axis (1, 2), then by cpu::MODE_*.
const SHADERS: [[&[u8]; 3]; 2] = [
    [
        include_bytes!(concat!(env!("OUT_DIR"), "/tonemap_blocks_one_pq_cs.cso")),
        include_bytes!(concat!(env!("OUT_DIR"), "/tonemap_blocks_one_sdr_cs.cso")),
        include_bytes!(concat!(env!("OUT_DIR"), "/tonemap_blocks_one_hlg_cs.cso")),
    ],
    [
        include_bytes!(concat!(env!("OUT_DIR"), "/tonemap_blocks_half_pq_cs.cso")),
        include_bytes!(concat!(env!("OUT_DIR"), "/tonemap_blocks_half_sdr_cs.cso")),
        include_bytes!(concat!(env!("OUT_DIR"), "/tonemap_blocks_half_hlg_cs.cso")),
    ],
];
/// Output pixels a group of the shader covers on each side.
const TILE: u32 = 64;

/// How many source pixels an output pixel covers on each axis, for the sizes the pass has a build for: the same
/// size, or half of it rounded down to even numbers, as the fork asks for on a 1080p display. Half of 3840x1606 is
/// 1920x802 then, and the last two source rows stay out of the picture; the others keep their exact halves.
fn ratio(config: &BaleToneMapConfig) -> Option<u32> {
    let (width, height) = config.source_size();
    let output = (config.width, config.height);
    if output == (width, height) {
        Some(1)
    } else if output == (width / 4 * 2, height / 4 * 2) {
        Some(2)
    } else {
        None
    }
}

/// Whether the pass can draw such a picture. It has the default math only: BT.2390 without desaturation, or no
/// curve at all (SDR), and tables for every curve but one whose knee lies in black ([`tables::cover`]). `curve`:
/// [`cpu::curve_constants`].
pub(super) fn takes(
    config: &BaleToneMapConfig,
    frame: &BaleToneMapFrameInfo,
    options: cpu::Options,
    curve: [f32; 4],
) -> bool {
    let default_math = cpu::Options {
        fixed_peak: options.fixed_peak,
        ..cpu::Options::default()
    };
    let sdr = cpu::mode(frame.transfer) == cpu::MODE_SDR;
    ratio(config).is_some()
        && options == default_math
        && config.desat == 0.0
        && (sdr || config.curve == 1 && tables::cover(curve))
}

/// What the pass draws; gpu.rs has checked it.
pub(super) struct Picture<'a> {
    pub config: &'a BaleToneMapConfig,
    pub frame: &'a BaleToneMapFrameInfo,
    /// The source's planes, and the size of the texture they view (the visible picture or larger).
    pub planes: &'a [ID3D11ShaderResourceView; 2],
    pub texture: [u32; 2],
    /// NV12 input, else P010.
    pub eight_bit: bool,
    pub output: &'a ID3D11Texture2D,
    /// The output's format: P010 or NV12.
    pub format: DXGI_FORMAT,
    /// [`cpu::curve_constants`].
    pub curve: [f32; 4],
}

/// The shader's cbuffer.
#[repr(C)]
#[derive(Clone, Copy, PartialEq)]
struct Constants {
    out_size: [u32; 2],
    last_chroma: [u32; 2],
    texel: [f32; 2],
    in_shift: u32,
    out_shift: u32,
    to_ycc: [f32; 4],
    to_rgb: [f32; 4],
    even_x: [f32; 4],
    odd_x: [f32; 4],
    even_y: [f32; 4],
    odd_y: [f32; 4],
    chroma_range: [f32; 2],
    light_range: [f32; 2],
    to_red: [f32; 3],
    dither_mask: u32,
    to_green: [f32; 3],
    dither_or: u32,
    to_blue: [f32; 3],
    unused: f32,
    gain_low: [f32; 4],
    gain_high: [f32; 4],
    out_luma: [f32; 4],
    out_chroma: [f32; 4],
}
const _: () = assert!(size_of::<Constants>() == 256);

/// The weights of the taps t - 2 .. t + 1 at a luma column (row) 2t, and of t - 1 .. t + 2 at 2t + 1, for chroma
/// samples `offset` luma pixels past the even one ([`cpu::chroma_offset`]): those columns lie at the chroma
/// positions t - offset / 2 and t + 1/2 - offset / 2.
fn siting_weights(offset: f32) -> [[f32; 4]; 2] {
    [
        cpu::catmull_rom(1.0 - offset / 2.0),
        cpu::catmull_rom(0.5 - offset / 2.0),
    ]
}

impl Constants {
    fn new(picture: &Picture, ratio: u32, gain: Option<Place>) -> Self {
        let Picture {
            config,
            frame,
            texture,
            eight_bit,
            ..
        } = picture;
        let (bt2020, full) = (frame.matrix == 9, frame.full_range == 1);
        let ten_bit = picture.format == DXGI_FORMAT_P010;
        // An 8-bit code is a quarter of the 10-bit code the reference works in.
        let unit = if *eight_bit { 4.0 } else { 1.0 };
        let (black, luma, chroma) = if full {
            (0.0, 1023.0, 1023.0)
        } else {
            (64.0, 876.0, 896.0)
        };
        let [wr, wg, wb] = cpu::luma_weights(bt2020).map(f64::from);
        let (red, blue) = (2.0 * (1.0 - wr), 2.0 * (1.0 - wb));
        let [[even_x, odd_x], [even_y, odd_y]] =
            cpu::chroma_offset(frame.chroma_location).map(siting_weights);
        let (low, high) = cpu::chroma_code_range(full);
        let scaled_only = cpu::mode(frame.transfer) == cpu::MODE_SDR && !bt2020;
        // The matrix's columns are what it makes of the unit colours; the average is part of it.
        let unit_colours: [[f32; 3]; 3] =
            std::array::from_fn(|c| std::array::from_fn(|i| if i == c { 1.0 } else { 0.0 }));
        let columns = if bt2020 {
            unit_colours.map(cpu::rgb2020_to_709)
        } else {
            unit_colours
        };
        let share = 1.0 / (ratio * ratio) as f32;
        let [to_red, to_green, to_blue] =
            std::array::from_fn(|row| columns.map(|column| column[row] * share));
        let gain = gain.map_or([[0.0; 3]; 2], |place| [place.low, place.high]);
        let [gain_low, gain_high] = gain.map(|[start, per, count]| [start, per, count, 0.0]);
        Self {
            out_size: [config.width, config.height],
            last_chroma: [config.width, config.height].map(|n| ratio * n / 2 - 1),
            texel: texture.map(|n| 1.0 / n as f32),
            in_shift: if *eight_bit { 0 } else { 6 },
            out_shift: if ten_bit { 6 } else { 0 },
            to_ycc: [unit / luma, -black / luma, unit / chroma, -512.0 / chroma].map(|v| v as f32),
            to_rgb: [red, blue, -wb * blue / wg, -wr * red / wg].map(|v| v as f32),
            even_x,
            odd_x,
            even_y,
            odd_y,
            chroma_range: [low, high].map(|code| code / unit as f32),
            light_range: if scaled_only { [-3.0, 3.0] } else { [0.0, 1.0] },
            to_red,
            dither_mask: if ten_bit { 0 } else { u32::MAX },
            to_green,
            dither_or: if ten_bit { 256 } else { 1 },
            to_blue,
            unused: 0.0,
            gain_low,
            gain_high,
            out_luma: if ten_bit {
                [64.0, 876.0, 64.0, 940.0]
            } else {
                [16.0, 219.0, 16.0, 235.0]
            },
            out_chroma: if ten_bit {
                [512.0, 896.0, 64.0, 960.0]
            } else {
                [128.0, 224.0, 16.0, 240.0]
            },
        }
    }
}

/// The tables of one mode and curve on the GPU.
struct CurveTables {
    mode: u32,
    curve: [f32; 4],
    view: ID3D11ShaderResourceView,
    gain: Place,
}

impl CurveTables {
    fn create(device: &ID3D11Device, mode: u32, curve: [f32; 4]) -> Result<Self> {
        let tables = tables::tables(mode, curve).ok_or(E_INVALIDARG)?;
        let data = D3D11_SUBRESOURCE_DATA {
            pSysMem: tables.entries.as_ptr().cast(),
            ..Default::default()
        };
        let count = tables.entries.len() as u32;
        let (mut buffer, mut view) = (None, None);
        // SAFETY: the data is the vector's whole extent, and it and the descriptors outlive the calls; the view
        // covers exactly the buffer's elements.
        unsafe {
            device.CreateBuffer(
                &D3D11_BUFFER_DESC {
                    ByteWidth: size_of_val(tables.entries.as_slice()) as u32,
                    Usage: D3D11_USAGE_IMMUTABLE,
                    BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
                    ..Default::default()
                },
                Some(&data),
                Some(&mut buffer),
            )?;
            let buffer: ID3D11Buffer = buffer.ok_or(E_FAIL)?;
            crate::memledger::track_buffer(&buffer, crate::memledger::TONE_MAP)?;
            device.CreateShaderResourceView(
                &buffer,
                Some(&D3D11_SHADER_RESOURCE_VIEW_DESC {
                    Format: DXGI_FORMAT_R32G32B32A32_FLOAT,
                    ViewDimension: D3D_SRV_DIMENSION_BUFFER,
                    Anonymous: D3D11_SHADER_RESOURCE_VIEW_DESC_0 {
                        Buffer: D3D11_BUFFER_SRV {
                            Anonymous1: D3D11_BUFFER_SRV_0 { FirstElement: 0 },
                            Anonymous2: D3D11_BUFFER_SRV_1 { NumElements: count },
                        },
                    },
                }),
                Some(&mut view),
            )?;
        }
        Ok(Self {
            mode,
            curve,
            view: view.ok_or(E_FAIL)?,
            gain: tables.gain,
        })
    }
}

/// The pass's constant buffer and its sampler.
fn create_bindings(device: &ID3D11Device) -> Result<(ID3D11Buffer, ID3D11SamplerState)> {
    let (mut constants, mut sampler) = (None, None);
    // SAFETY: initialized local descriptors and output slots on a live device.
    unsafe {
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
        device.CreateSamplerState(
            &D3D11_SAMPLER_DESC {
                Filter: D3D11_FILTER_MIN_MAG_MIP_POINT,
                AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
                AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
                AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
                ComparisonFunc: D3D11_COMPARISON_NEVER,
                MaxLOD: f32::MAX,
                ..Default::default()
            },
            Some(&mut sampler),
        )?;
    }
    let constants = constants.ok_or(E_FAIL)?;
    crate::memledger::track_buffer(&constants, crate::memledger::TONE_MAP)?;
    Ok((constants, sampler.ok_or(E_FAIL)?))
}

/// An unordered view of one plane, which D3D11.1 picks by the format's channels.
fn unordered_view(
    device: &ID3D11Device,
    texture: &ID3D11Texture2D,
    format: DXGI_FORMAT,
) -> Result<ID3D11UnorderedAccessView> {
    let desc = D3D11_UNORDERED_ACCESS_VIEW_DESC {
        Format: format,
        ViewDimension: D3D11_UAV_DIMENSION_TEXTURE2D,
        Anonymous: D3D11_UNORDERED_ACCESS_VIEW_DESC_0 {
            Texture2D: D3D11_TEX2D_UAV { MipSlice: 0 },
        },
    };
    let mut view = None;
    // SAFETY: a live one-mip texture of this device with the unordered-access bind, checked by the caller.
    unsafe { device.CreateUnorderedAccessView(texture, Some(&desc), Some(&mut view))? };
    view.ok_or_else(|| E_FAIL.into())
}

/// What the pass keeps between pictures, each part from the first picture that needs it: the driver compiles a
/// shader when it first runs, so none is made that the film doesn't use.
#[derive(Default)]
pub(super) struct Blocks {
    /// By cpu::MODE_*.
    shaders: [Option<ID3D11ComputeShader>; 3],
    bindings: Option<(ID3D11Buffer, ID3D11SamplerState)>,
    /// What the constant buffer holds.
    uploaded: Option<Constants>,
    tables: Option<CurveTables>,
    /// Only a test sets it.
    pub(super) fault: Option<Fault>,
}

/// What a test makes go wrong: preparing the pass, or its picture.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Fault {
    Refused,
    WrongShader,
}

/// One picture's pass, prepared: running it can't fail.
pub(super) struct Prepared {
    shader: ID3D11ComputeShader,
    constants: Constants,
    buffer: ID3D11Buffer,
    sampler: ID3D11SamplerState,
    /// The source's planes and the tables (none for SDR).
    views: [Option<ID3D11ShaderResourceView>; 3],
    outputs: [Option<ID3D11UnorderedAccessView>; 2],
}

impl Blocks {
    /// Everything a picture needs, before any command.
    pub(super) fn prepare(&mut self, device: &ID3D11Device, picture: &Picture) -> Result<Prepared> {
        let mode = cpu::mode(picture.frame.transfer);
        let ratio = ratio(picture.config).ok_or(E_INVALIDARG)?;
        let build = match self.fault {
            Some(Fault::Refused) => return Err(E_FAIL.into()),
            Some(Fault::WrongShader) => cpu::MODE_SDR,
            None => mode,
        } as usize;
        let shader = match &mut self.shaders[build] {
            Some(shader) => shader.clone(),
            missing => {
                let blob = SHADERS[ratio as usize - 1][build];
                // SAFETY: embedded fxc bytecode; local output slot on the retained device.
                unsafe { device.CreateComputeShader(blob, None, Some(missing))? };
                missing.clone().ok_or(E_FAIL)?
            }
        };
        let (buffer, sampler) = match &self.bindings {
            Some(bindings) => bindings.clone(),
            None => self.bindings.insert(create_bindings(device)?).clone(),
        };
        let tables = if mode == cpu::MODE_SDR {
            None
        } else {
            let current = |t: &&CurveTables| (t.mode, t.curve) == (mode, picture.curve);
            if self.tables.as_ref().filter(current).is_none() {
                self.tables = Some(CurveTables::create(device, mode, picture.curve)?);
            }
            self.tables.as_ref()
        };
        let [luma, chroma] = plane_formats(picture.format);
        let [y, uv] = picture.planes.clone();
        Ok(Prepared {
            shader,
            constants: Constants::new(picture, ratio, tables.map(|t| t.gain)),
            buffer,
            sampler,
            views: [Some(y), Some(uv), tables.map(|t| t.view.clone())],
            outputs: [
                Some(unordered_view(device, picture.output, luma)?),
                Some(unordered_view(device, picture.output, chroma)?),
            ],
        })
    }

    /// Queues a prepared picture and leaves none of its views bound; true if its constants were uploaded. The
    /// caller holds the context's lock and has isolated or saved the compute stage's bindings.
    pub(super) fn run(&mut self, context: &ID3D11DeviceContext1, pass: Prepared) -> bool {
        let [width, height] = pass.constants.out_size;
        let changed = self.uploaded != Some(pass.constants);
        let _unbind = UnbindViews(context);
        // SAFETY: live objects of the context's device; the arrays outlive the calls and match their counts.
        unsafe {
            // The buffer keeps its contents across context-state swaps: upload only what changed.
            if changed {
                context.UpdateSubresource(
                    &pass.buffer,
                    0,
                    None,
                    (&pass.constants as *const Constants).cast(),
                    0,
                    0,
                );
                self.uploaded = Some(pass.constants);
            }
            context.CSSetShader(&pass.shader, None);
            context.CSSetConstantBuffers(0, Some(&[Some(pass.buffer)]));
            context.CSSetSamplers(0, Some(&[Some(pass.sampler)]));
            context.CSSetShaderResources(0, Some(&pass.views));
            context.CSSetUnorderedAccessViews(0, 2, Some(pass.outputs.as_ptr()), None);
            context.Dispatch(width.div_ceil(TILE), height.div_ceil(TILE), 1);
        }
        changed
    }
}

/// Takes the pass's views off the compute stage when dropped, even while unwinding: an output still bound for
/// unordered writes couldn't be read by anyone.
struct UnbindViews<'a>(&'a ID3D11DeviceContext1);
impl Drop for UnbindViews<'_> {
    fn drop(&mut self) {
        let none: [Option<ID3D11UnorderedAccessView>; 2] = [None, None];
        // SAFETY: the live context under the caller's lock; clears only the slots `run` binds.
        unsafe {
            self.0
                .CSSetUnorderedAccessViews(0, 2, Some(none.as_ptr()), None);
            self.0.CSSetShaderResources(0, Some(&[None, None, None]));
        }
    }
}
