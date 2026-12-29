//! The graphics device and everything that draws pixels: text and picture surfaces, and the vector visuals.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ops::Range;
use std::path::Path;
use std::rc::Rc;

use windows::Foundation::Size;
use windows::Graphics::DirectX::{DirectXAlphaMode, DirectXPixelFormat};
use windows::UI::Color;
use windows::UI::Composition::{
    CompositionClip, CompositionDrawingSurface, CompositionGraphicsDevice,
    CompositionRoundedRectangleGeometry, CompositionStretch, Compositor, ContainerVisual,
    ShapeVisual, SpriteVisual, Visual,
};
use windows::Win32::Foundation::{HMODULE, POINT};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_BEZIER_SEGMENT,
    D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED,
    D2D1_FIGURE_END_OPEN, D2D1_GRADIENT_STOP, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_ALIASED, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_ARC_SEGMENT,
    D2D1_ARC_SIZE_LARGE, D2D1_ARC_SIZE_SMALL, D2D1_BITMAP_PROPERTIES, D2D1_CAP_STYLE_ROUND,
    D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_EXTEND_MODE_CLAMP,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_GAMMA_2_2, D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
    D2D1_LINE_JOIN_ROUND, D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, D2D1_ROUNDED_RECT,
    D2D1_STROKE_STYLE_PROPERTIES, D2D1_SWEEP_DIRECTION_CLOCKWISE,
    D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE, D2D1CreateFactory,
    ID2D1Brush, ID2D1DeviceContext, ID2D1Factory1, ID2D1RenderTarget,
};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_FEATURE_LEVEL_11_0};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11CreateDevice, ID3D11Device,
};
use windows::Win32::Graphics::DirectWrite::{DWRITE_HIT_TEST_METRICS, IDWriteTextLayout};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Dxgi::{
    DXGI_MEMORY_SEGMENT_GROUP_LOCAL, DXGI_QUERY_VIDEO_MEMORY_INFO, IDXGIAdapter3, IDXGIDevice,
    IDXGIDevice3,
};
use windows::Win32::System::WinRT::Composition::{
    ICompositionDrawingSurfaceInterop, ICompositorInterop,
};
use windows_core::{Interface, Result};
use windows_numerics::{Matrix3x2, Vector2, Vector3};

use super::pictures::Pixels;
use super::system::{GpuMemory, Memory};
use super::text::{Text, TextEngine};
use crate::icon::{self, Glyph, Icon, Segment};
pub use crate::layout::Shade;
use crate::layout::{Accent, Backdrop, color};
use crate::log;
use crate::qr::QrCode;

/// A drawing surface shown by one sprite, in physical pixels. `inset`: how far the content's top left is from the
/// surface's (text has room for overhanging glyphs).
pub struct Drawn {
    pub visual: SpriteVisual,
    pub height: i32,
    pub inset: i32,
    surface: CountedSurface,
}

impl Drawn {
    /// Puts the content's top left at whole pixels.
    pub fn place(&self, x: f32, y: f32) -> Result<()> {
        let inset = self.inset as f32;
        self.visual
            .SetOffset(point(x.round() - inset, y.round() - inset))
    }

    /// The content's box in its parent, in pixels: left, top, width, height (the drawn margin taken off).
    pub fn rect(&self) -> Result<[f32; 4]> {
        let (at, size, inset) = (
            self.visual.Offset()?,
            self.visual.Size()?,
            self.inset as f32,
        );
        Ok([
            at.X + inset,
            at.Y + inset,
            size.X - 2.0 * inset,
            size.Y - 2.0 * inset,
        ])
    }
}

/// Where an edge fade becomes opaque: towards the right, the left, the bottom or the top.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fade {
    ToRight,
    ToLeft,
    Down,
    Up,
}

/// The picture of a strip of other visuals, drawn through a fade.
pub struct EdgeFade {
    pub visual: SpriteVisual,
    _mask: Drawn,
}

/// A text field's line as drawn, and its layout for finding positions in it.
pub struct FieldText {
    pub drawn: Drawn,
    pub layout: IDWriteTextLayout,
    pub width: f32,
    pub right_to_left: bool,
    /// Where the field put it.
    pub left: f32,
}

struct CountedSurface {
    surface: CompositionDrawingSurface,
    bytes: usize,
    count: Rc<Cell<Memory>>,
    /// The estimate counted for its drop shadows, if it has any, and how many.
    shadow: Cell<usize>,
    shadow_count: Cell<usize>,
}

impl Drop for CountedSurface {
    fn drop(&mut self) {
        COUNTS.with(|c| {
            c.surfaces.set(c.surfaces.get().saturating_sub(1));
            c.surface_bytes
                .set(c.surface_bytes.get().saturating_sub(self.bytes));
        });
        let mut memory = self.count.get();
        memory.surfaces -= 1;
        memory.surface_bytes -= self.bytes;
        if self.shadow.get() > 0 {
            memory.shadows -= self.shadow_count.get();
            memory.shadow_bytes -= self.shadow.get();
        }
        self.count.set(memory);
    }
}

pub struct Graphics {
    pub compositor: Compositor,
    device: ID3D11Device,
    surfaces: CompositionGraphicsDevice,
    /// The thread's one text engine (Inter and its siblings loaded once), shared by every slot.
    text: Rc<TextEngine>,
    /// One clip per size and radius, shared by every card of a kind.
    clips: RefCell<HashMap<[u32; 3], CompositionClip>>,
    memory: Rc<Cell<Memory>>,
    /// The viewer's accent (the host's `set_accent`).
    pub accent: Accent,
}

impl Graphics {
    pub fn new(compositor: &Compositor, fonts: &Path) -> Result<Self> {
        let (device, surfaces) = shared_device(compositor, None)?;
        let text = SHARED_TEXT.with_borrow_mut(|shared| -> Result<Rc<TextEngine>> {
            if let Some((path, engine)) = shared.as_ref()
                && path == fonts
            {
                return Ok(engine.clone());
            }
            let engine = Rc::new(TextEngine::new(fonts)?);
            COUNTS.with(|c| c.text_engines.set(c.text_engines.get() + 1));
            *shared = Some((fonts.to_path_buf(), engine.clone()));
            Ok(engine)
        })?;
        COUNTS.with(|c| c.graphics.set(c.graphics.get() + 1));
        Ok(Self {
            compositor: compositor.clone(),
            device,
            surfaces,
            text,
            clips: RefCell::default(),
            memory: Rc::default(),
            accent: Accent::default(),
        })
    }

    /// Replaces a lost device. Every surface made before is dead: the caller draws them again.
    pub fn recreate_device(&mut self) -> Result<()> {
        (self.device, self.surfaces) = shared_device(&self.compositor, Some(&self.device))?;
        Ok(())
    }

    /// Whether the device is gone (a driver reset, or the console taking it away).
    pub fn is_lost(&self) -> bool {
        // SAFETY: a query on a live device.
        unsafe { self.device.GetDeviceRemovedReason() }.is_err()
    }

    /// Lets the driver free its caches before a suspension.
    pub fn trim(&self) {
        if let Ok(dxgi) = self.device.cast::<IDXGIDevice3>() {
            // SAFETY: a call on a live device, with no drawing in progress on this thread.
            unsafe { dxgi.Trim() };
        }
    }

    pub fn memory(&self) -> Memory {
        self.memory.get()
    }

    pub fn gpu_memory(&self) -> Result<GpuMemory> {
        let mut info = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
        // SAFETY: `info` is a live local of the type the call writes.
        unsafe {
            let adapter: IDXGIAdapter3 = self.device.cast::<IDXGIDevice>()?.GetAdapter()?.cast()?;
            adapter.QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, &mut info)?;
        }
        Ok(GpuMemory {
            usage: info.CurrentUsage,
            budget: info.Budget,
        })
    }

    /// How wide `text` is on one line, uncut, in pixels.
    pub fn text_width(&self, text: &Text) -> Result<f32> {
        let whole = Text {
            max_width: 1.0e6,
            max_lines: 1,
            ..*text
        };
        Ok(self.text.layout(&whole)?.1 as f32)
    }

    /// Inter as DirectWrite loaded it: its family, its variable axes, and the advance widths of "Edit profile" and
    /// "Choose a picture" in Bold at the page title's size (24 epx), in epx: opsz 18 makes them 125.3 and 195.8
    /// (HarfBuzz on the packaged font), opsz 14 126.8 and 198.1.
    pub fn text_probe(&self) -> Result<(String, u32, f32, f32)> {
        let scale = crate::layout::last_scale();
        let width = |text: &str| -> Result<f32> {
            let layout = self.text.layout(&Text {
                text,
                font: super::text::Font::Bold,
                size: 24.0 * scale,
                line: (28.0 * scale).round(),
                color: u32::MAX,
                max_width: 1.0e6,
                max_lines: 1,
                spacing: 0.0,
            })?;
            Ok(layout.1 as f32 / scale)
        };
        let (family, axes) = self.text.inter();
        Ok((
            family,
            axes,
            width("Edit profile")?,
            width("Choose a picture")?,
        ))
    }

    /// How tall `text` is set in its width and lines, in pixels (its lines times their height).
    pub fn text_height(&self, text: &Text) -> Result<f32> {
        Ok(self.text.layout(text)?.2 as f32)
    }

    /// `text`'s typeset advance on one line, trailing spaces included.
    pub fn advance(&self, text: &Text) -> Result<f32> {
        self.text.advance(text)
    }

    /// How many lines `text` takes wrapped at its `max_width`, up to its `max_lines`.
    pub fn line_count(&self, text: &Text) -> Result<u32> {
        let (_, _, height) = self.text.layout(text)?;
        Ok(((height as f32 / text.line.max(1.0)).round() as u32).max(1))
    }

    /// Text on a surface of its own, no bigger than its glyphs need.
    pub fn text(&self, text: &Text) -> Result<Drawn> {
        self.text_ink(text, text.color)
    }

    /// Untruncated wrapped text in adjoining surfaces, so a long reader never needs a tall texture.
    pub fn text_tiles(&self, text: &Text) -> Result<(Vec<Drawn>, f32)> {
        let (layout, width, height) = self.text.layout(text)?;
        let ink = rgba(text.color);
        let mut tiles = Vec::new();
        // Start each surface on a line boundary to keep glyph antialiasing away from the seams.
        let line = (text.line as i32).max(1);
        let tile_height = (1024 / line).max(1) * line;
        let mut top = 0;
        while top < height {
            let span = tile_height.min(height - top);
            let tile = self.draw(width, span, 0, |context| {
                // SAFETY: the context is drawing and all the layout arguments live through the call.
                unsafe {
                    context.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
                    let brush = context.CreateSolidColorBrush(&ink, None)?;
                    context.DrawTextLayout(
                        Vector2 {
                            X: 0.0,
                            Y: -(top as f32),
                        },
                        &layout,
                        &brush,
                        D2D1_DRAW_TEXT_OPTIONS_NONE,
                    );
                }
                Ok(())
            })?;
            tile.place(0.0, top as f32)?;
            tiles.push(tile);
            top += span;
        }
        Ok((tiles, height as f32))
    }

    /// Text whose lines are each centred on its widest one (the link dialog's address, SkylineLinkQrAddress).
    pub fn text_centered(&self, text: &Text) -> Result<Drawn> {
        self.text_aligned(
            text,
            windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_ALIGNMENT_CENTER,
        )
    }

    /// Text whose lines end at the same edge, as in the player stats value column.
    pub fn text_right(&self, text: &Text) -> Result<Drawn> {
        self.text_aligned(
            text,
            windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_ALIGNMENT_TRAILING,
        )
    }

    fn text_aligned(
        &self,
        text: &Text,
        alignment: windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_ALIGNMENT,
    ) -> Result<Drawn> {
        const INSET: i32 = 2;
        let (layout, width, height) = self.text.layout(text)?;
        // SAFETY: the layout is ours; the box shrinks to the widest line, so no line wraps again.
        unsafe {
            layout.SetMaxWidth(width as f32)?;
            layout.SetTextAlignment(alignment)?;
        }
        let color = rgba(text.color);
        self.draw(width + 2 * INSET, height + 2 * INSET, INSET, |context| {
            let origin = Vector2 {
                X: INSET as f32,
                Y: INSET as f32,
            };
            // SAFETY: the context is inside BeginDraw/EndDraw and every argument outlives the call.
            unsafe {
                context.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
                let brush = context.CreateSolidColorBrush(&color, None)?;
                context.DrawTextLayout(origin, &layout, &brush, D2D1_DRAW_TEXT_OPTIONS_NONE);
            }
            Ok(())
        })
    }

    /// The layout box of `text`'s letter at char index `index` (its advance across its line's height), in pixels from
    /// the text's box (the drawn visual's offset plus its inset).
    pub fn letter_box(&self, text: &Text, index: usize) -> Result<[f32; 4]> {
        let (layout, _, _) = self.text.layout(text)?;
        let position: usize = text.text.chars().take(index).map(char::len_utf16).sum();
        let (mut x, mut y) = (0.0, 0.0);
        let mut metrics = windows::Win32::Graphics::DirectWrite::DWRITE_HIT_TEST_METRICS::default();
        // SAFETY: the outputs live through the call.
        unsafe {
            layout.HitTestTextPosition(position as u32, false, &mut x, &mut y, &mut metrics)?;
        }
        Ok([metrics.left, metrics.top, metrics.width, metrics.height])
    }

    /// `text` with its ink running from its colour on the left to `to` on the right of the text (a rating box's
    /// two-tone score, RatingBoxView); `to` equal to its colour is plain text.
    pub fn text_ink(&self, text: &Text, to: u32) -> Result<Drawn> {
        const INSET: i32 = 2;
        let (layout, width, height) = self.text.layout(text)?;
        let (from, to) = (rgba(text.color), (to != text.color).then(|| rgba(to)));
        self.draw(width + 2 * INSET, height + 2 * INSET, INSET, |context| {
            let origin = Vector2 {
                X: INSET as f32,
                Y: INSET as f32,
            };
            // SAFETY: the context is inside BeginDraw/EndDraw and every argument outlives the call.
            unsafe {
                context.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
                let brush: ID2D1Brush = match to {
                    None => context.CreateSolidColorBrush(&from, None)?.cast()?,
                    Some(to) => {
                        let stops = [
                            D2D1_GRADIENT_STOP {
                                position: 0.0,
                                color: from,
                            },
                            D2D1_GRADIENT_STOP {
                                position: 1.0,
                                color: to,
                            },
                        ];
                        let stops = ID2D1RenderTarget::CreateGradientStopCollection(
                            context,
                            &stops,
                            D2D1_GAMMA_2_2,
                            D2D1_EXTEND_MODE_CLAMP,
                        )?;
                        let y = INSET as f32 + height as f32 / 2.0;
                        context
                            .CreateLinearGradientBrush(
                                &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                                    startPoint: Vector2 {
                                        X: INSET as f32,
                                        Y: y,
                                    },
                                    endPoint: Vector2 {
                                        X: (INSET + width) as f32,
                                        Y: y,
                                    },
                                },
                                None,
                                &stops,
                            )?
                            .cast()?
                    }
                };
                context.DrawTextLayout(origin, &layout, &brush, D2D1_DRAW_TEXT_OPTIONS_NONE);
            }
            Ok(())
        })
    }

    /// Gives `drawn` a drop shadow of its own glyphs (the surface's alpha as the shadow's mask), drawn under it:
    /// text on artwork, the hero title. One shadow, no extra layers.
    pub fn shadowed(&self, drawn: &Drawn, shade: &Shade) -> Result<()> {
        let shadow = self.compositor.CreateDropShadow()?;
        shadow.SetBlurRadius(shade.blur)?;
        shadow.SetOffset(Vector3 {
            X: 0.0,
            Y: shade.y,
            Z: 0.0,
        })?;
        let [_, r, g, b] = shade.color.to_be_bytes();
        shadow.SetColor(Color {
            A: 255,
            R: r,
            G: g,
            B: b,
        })?;
        shadow.SetOpacity(shade.opacity)?;
        shadow.SetMask(&drawn.visual.Brush()?)?;
        drawn.visual.SetShadow(&shadow)?;
        if drawn.surface.shadow.get() == 0 {
            let size = drawn.visual.Size()?;
            let grow = 2.0 * shade.blur.ceil();
            let bytes = 2 * ((size.X + grow) * (size.Y + grow)) as usize * 4;
            drawn.surface.shadow.set(bytes);
            drawn.surface.shadow_count.set(1);
            let mut memory = self.memory.get();
            memory.shadows += 1;
            memory.shadow_bytes += bytes;
            self.memory.set(memory);
        }
        Ok(())
    }

    /// A rounded panel's drop shadows, made at half an epx a pixel and scaled up to `scale` (the blur hides the lower
    /// resolution; a quarter of the 1 epx pixels, a sixteenth of 2x): one small black mask, shared by one sprite per
    /// shade (blur and offset in epx). The mask lies 1 epx inside the panel: at its resolution it would show beside the
    /// panel's edge and corners. Returns the container, to be placed at the panel's pixel offset, and the mask,
    /// to be kept while the shadows show.
    pub fn panel_shadow(
        &self,
        (width, height): (f32, f32),
        radius: f32,
        scale: f32,
        shades: &[Shade],
    ) -> Result<(ContainerVisual, Drawn)> {
        const RES: f32 = 0.5;
        const INSET: f32 = 1.0;
        let side = |length: f32| ((length - 2.0 * INSET) * RES).floor().max(1.0);
        let (width, height) = (side(width), side(height));
        let radius = (radius - INSET).max(0.0) * RES;
        let mask = self.draw_box((width, height), radius, 0xFF00_0000, (0, 0.0))?;
        let container = self.compositor.CreateContainerVisual()?;
        container.SetScale(Vector3 {
            X: scale / RES,
            Y: scale / RES,
            Z: 1.0,
        })?;
        let brush = mask.visual.Brush()?;
        let mut bytes = 0;
        for shade in shades {
            let sprite = self.compositor.CreateSpriteVisual()?;
            sprite.SetOffset(point(INSET * RES, INSET * RES))?;
            sprite.SetSize(Vector2 {
                X: width,
                Y: height,
            })?;
            sprite.SetBrush(&brush)?;
            let shadow = self.compositor.CreateDropShadow()?;
            shadow.SetBlurRadius(shade.blur * RES)?;
            shadow.SetOffset(Vector3 {
                X: 0.0,
                Y: shade.y * RES,
                Z: 0.0,
            })?;
            let [_, r, g, b] = shade.color.to_be_bytes();
            shadow.SetColor(Color {
                A: 255,
                R: r,
                G: g,
                B: b,
            })?;
            shadow.SetOpacity(shade.opacity)?;
            shadow.SetMask(&brush)?;
            sprite.SetShadow(&shadow)?;
            container.Children()?.InsertAtTop(&sprite)?;
            let grow = 2.0 * (shade.blur * RES).ceil();
            bytes += 2 * ((width + grow) * (height + grow)) as usize * 4;
        }
        mask.surface.shadow.set(bytes);
        mask.surface.shadow_count.set(shades.len());
        let mut memory = self.memory.get();
        memory.shadows += shades.len();
        memory.shadow_bytes += bytes;
        self.memory.set(memory);
        Ok((container, mask))
    }

    /// A rounded box `width` x `height` pixels in `fill`, with an outline `line` thick in `outline` inside its edge
    /// (a score box on the metadata line).
    pub fn draw_box(
        &self,
        (width, height): (f32, f32),
        radius: f32,
        fill: u32,
        (outline, line): (u32, f32),
    ) -> Result<Drawn> {
        let (fill, outline) = (rgba(fill), rgba(outline));
        self.draw(width.ceil() as i32, height.ceil() as i32, 0, |context| {
            let half = line / 2.0;
            let shape = |inset: f32| D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: inset,
                    top: inset,
                    right: width - inset,
                    bottom: height - inset,
                },
                radiusX: (radius - inset).max(0.0),
                radiusY: (radius - inset).max(0.0),
            };
            // SAFETY: the context is inside BeginDraw/EndDraw and every argument outlives its call.
            unsafe {
                let brush = context.CreateSolidColorBrush(&fill, None)?;
                context.FillRoundedRectangle(&shape(0.0), &brush);
                if line > 0.0 && outline.a > 0.0 {
                    let pen = context.CreateSolidColorBrush(&outline, None)?;
                    context.DrawRoundedRectangle(&shape(half), &pen, line, None);
                }
            }
            Ok(())
        })
    }

    /// A text field's line. Nothing is cut off: the field scrolls it.
    pub fn field_text(
        &self,
        text: &Text,
        selection: &Range<usize>,
        composition: Option<&Range<usize>>,
        target: Option<&Range<usize>>,
    ) -> Result<FieldText> {
        const INSET: i32 = 2;
        let (layout, width, right_to_left) = self.text.field(text)?;
        let line = text.line;
        let ink = rgba(text.color);
        let mut boxes = Vec::new();
        for (left, right) in spans(&layout, selection)? {
            boxes.push((left, right, 0.0, line, rgba(color::SELECTION)));
        }
        // An input method's text is underlined, and the part being converted more heavily.
        let thin = (line / 16.0).round().max(1.0);
        for (range, thick) in [(composition, thin), (target, 2.0 * thin)] {
            if let Some(range) = range {
                for (left, right) in spans(&layout, range)? {
                    boxes.push((left, right, line - thick, line, ink));
                }
            }
        }
        let size = (width as i32 + 2 * INSET, line as i32 + 2 * INSET);
        let drawn = self.draw(size.0, size.1, INSET, |context| {
            let inset = INSET as f32;
            // SAFETY: the context is inside BeginDraw/EndDraw and every argument outlives its call.
            unsafe {
                for (left, right, top, bottom, color) in &boxes {
                    let brush = context.CreateSolidColorBrush(color, None)?;
                    context.FillRectangle(
                        &D2D_RECT_F {
                            left: inset + left,
                            top: inset + top,
                            right: inset + right,
                            bottom: inset + bottom,
                        },
                        &brush,
                    );
                }
                context.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
                let brush = context.CreateSolidColorBrush(&ink, None)?;
                context.DrawTextLayout(
                    Vector2 { X: inset, Y: inset },
                    &layout,
                    &brush,
                    D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                );
            }
            Ok(())
        })?;
        Ok(FieldText {
            drawn,
            layout,
            width,
            right_to_left,
            left: 0.0,
        })
    }

    /// An icon in a `size` x `size` box.
    pub fn icon(&self, icon: Icon, size: f32, color: u32) -> Result<Drawn> {
        self.figures(&icon.figures(), size, color, false, icon::STROKE)
    }

    /// An icon drawn with a pen `stroke` grid units wide.
    pub fn icon_stroked(&self, icon: Icon, size: f32, color: u32, stroke: f32) -> Result<Drawn> {
        self.figures(&icon.figures(), size, color, false, stroke)
    }

    /// A filled glyph `size` pixels square.
    /// SVG path data on the icon grid, filled (a host's own glyph: the shell menus' Material icons).
    pub fn path_fill(&self, data: &str, size: f32, color: u32) -> Result<Drawn> {
        self.figures(&icon::figures_of(data), size, color, true, 0.0)
    }

    pub fn glyph(&self, glyph: Glyph, size: f32, color: u32) -> Result<Drawn> {
        self.figures(&glyph.figures(), size, color, true, 0.0)
    }

    /// Figures on the icon grid, stroked with the icon pen or filled.
    fn figures(
        &self,
        figures: &[icon::Figure],
        size: f32,
        color: u32,
        fill: bool,
        stroke: f32,
    ) -> Result<Drawn> {
        let scale = size / icon::GRID;
        let rgba = rgba(color);
        let side = size.ceil() as i32;
        self.draw(side, side, 0, |context| {
            let at = |p: icon::Point| Vector2 {
                X: p.x * scale,
                Y: p.y * scale,
            };
            // SAFETY: the context is inside BeginDraw/EndDraw, and every argument outlives its call.
            unsafe {
                let factory = context.GetFactory()?;
                let path = factory.CreatePathGeometry()?;
                let sink = path.Open()?;
                for figure in figures {
                    sink.BeginFigure(
                        at(figure.start),
                        if fill {
                            D2D1_FIGURE_BEGIN_FILLED
                        } else {
                            D2D1_FIGURE_BEGIN_HOLLOW
                        },
                    );
                    for &segment in &figure.segments {
                        match segment {
                            Segment::Line(to) => sink.AddLine(at(to)),
                            Segment::Cubic(a, b, to) => sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                                point1: at(a),
                                point2: at(b),
                                point3: at(to),
                            }),
                            Segment::Arc {
                                radius,
                                rotation,
                                large,
                                clockwise,
                                to,
                            } => sink.AddArc(&D2D1_ARC_SEGMENT {
                                point: at(to),
                                size: D2D_SIZE_F {
                                    width: radius.x * scale,
                                    height: radius.y * scale,
                                },
                                rotationAngle: rotation,
                                sweepDirection: if clockwise {
                                    D2D1_SWEEP_DIRECTION_CLOCKWISE
                                } else {
                                    D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE
                                },
                                arcSize: if large {
                                    D2D1_ARC_SIZE_LARGE
                                } else {
                                    D2D1_ARC_SIZE_SMALL
                                },
                            }),
                        }
                    }
                    sink.EndFigure(if figure.closed {
                        D2D1_FIGURE_END_CLOSED
                    } else {
                        D2D1_FIGURE_END_OPEN
                    });
                }
                sink.Close()?;
                let brush = context.CreateSolidColorBrush(&rgba, None)?;
                if fill {
                    context.FillGeometry(&path, &brush, None);
                    return Ok(());
                }
                let pen = factory.CreateStrokeStyle(
                    &D2D1_STROKE_STYLE_PROPERTIES {
                        startCap: D2D1_CAP_STYLE_ROUND,
                        endCap: D2D1_CAP_STYLE_ROUND,
                        dashCap: D2D1_CAP_STYLE_ROUND,
                        lineJoin: D2D1_LINE_JOIN_ROUND,
                        ..Default::default()
                    },
                    None,
                )?;
                context.DrawGeometry(&path, &brush, stroke * scale, &pen);
            }
            Ok(())
        })
    }

    /// A decoded picture on a surface of its size.
    pub fn picture(&self, pixels: &Pixels) -> Result<Drawn> {
        self.draw_picture(pixels, None)
    }

    /// Keep the picture and both scrims in one sprite. During a page fade, applying opacity to
    /// separate scrim visuals lets the picture through even at the opaque ends of the gradients.
    pub fn backdrop(&self, pixels: &Pixels, frame: Backdrop) -> Result<Drawn> {
        let drawn = self.draw_picture(pixels, Some(frame))?;
        log::write("backdrop horizontal and vertical scrims drawn (EndDraw)");
        Ok(drawn)
    }

    fn draw_picture(&self, pixels: &Pixels, backdrop: Option<Backdrop>) -> Result<Drawn> {
        let (width, height) = (pixels.width, pixels.height);
        self.draw(width as i32, height as i32, 0, |context| {
            let properties = D2D1_BITMAP_PROPERTIES {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
            };
            let target = D2D_RECT_F {
                left: 0.0,
                top: 0.0,
                right: width as f32,
                bottom: height as f32,
            };
            debug_assert!(pixels.data.len() >= (width * height * 4) as usize);
            // SAFETY: `pixels.data` holds `height` rows of `width` 4-byte pixels (Pixels' invariant), and D2D
            // copies them before CreateBitmap returns. The context is inside BeginDraw/EndDraw.
            unsafe {
                // The base interface's CreateBitmap: no bitmap options or colour context needed.
                let target_context: &windows::Win32::Graphics::Direct2D::ID2D1RenderTarget =
                    context;
                let bitmap = target_context.CreateBitmap(
                    D2D_SIZE_U { width, height },
                    Some(pixels.data.as_ptr().cast()),
                    width * 4,
                    &properties,
                )?;
                context.DrawBitmap(
                    &bitmap,
                    Some(&target),
                    1.0,
                    D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
                    None,
                    None,
                );
                if let Some(frame) = backdrop {
                    let [horizontal, vertical] = frame.scrims();
                    for (stops, end, created) in [
                        (
                            horizontal,
                            Vector2 {
                                X: target.right,
                                Y: 0.0,
                            },
                            "backdrop horizontal scrim created",
                        ),
                        (
                            vertical,
                            Vector2 {
                                X: 0.0,
                                Y: target.bottom,
                            },
                            "backdrop vertical scrim created",
                        ),
                    ] {
                        let stops = stops.map(|(position, ink)| D2D1_GRADIENT_STOP {
                            position,
                            color: rgba(ink),
                        });
                        let collection = target_context.CreateGradientStopCollection(
                            &stops,
                            D2D1_GAMMA_2_2,
                            D2D1_EXTEND_MODE_CLAMP,
                        )?;
                        let brush = context.CreateLinearGradientBrush(
                            &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                                startPoint: Vector2::default(),
                                endPoint: end,
                            },
                            None,
                            &collection,
                        )?;
                        log::write(created);
                        context.FillRectangle(&target, &brush);
                    }
                }
            }
            Ok(())
        })
    }

    /// An SVG file's picture `side` pixels square (Direct2D's SVG renderer): the document is told to fill the
    /// square, whatever size its root names, keeping its view box.
    pub fn svg(&self, bytes: &[u8], side: u32) -> Result<Drawn> {
        use windows::Win32::Graphics::Direct2D::{
            D2D1_SVG_ATTRIBUTE_STRING_TYPE_SVG, ID2D1DeviceContext5,
        };
        use windows::Win32::Graphics::Imaging::{CLSID_WICImagingFactory, IWICImagingFactory};
        use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IStream};
        use windows_core::w;
        // SAFETY: COM is initialised on the UI thread; `bytes` outlives the stream, which the document reads in
        // CreateSvgDocument, inside this call.
        unsafe {
            let factory: IWICImagingFactory =
                CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
            let stream = factory.CreateStream()?;
            stream.InitializeFromMemory(bytes)?;
            let stream: IStream = stream.cast()?;
            let side_f = side as f32;
            self.draw(side as i32, side as i32, 0, |context| {
                let context: ID2D1DeviceContext5 = context.cast()?;
                let document = context.CreateSvgDocument(
                    &stream,
                    D2D_SIZE_F {
                        width: side_f,
                        height: side_f,
                    },
                )?;
                let root = document.GetRoot()?;
                for name in [w!("width"), w!("height")] {
                    root.SetAttributeValue3(name, D2D1_SVG_ATTRIBUTE_STRING_TYPE_SVG, w!("100%"))?;
                }
                context.DrawSvgDocument(&document);
                Ok(())
            })
        }
    }

    /// A QR code `side` pixels square, black on a clear ground. Its squares have hard edges: a camera reads them better.
    pub fn qr_code(&self, code: &QrCode, side: u32) -> Result<Drawn> {
        self.draw(side as i32, side as i32, 0, |context| {
            let square = side as f32 / code.side().max(1) as f32;
            // SAFETY: as `draw`.
            unsafe {
                let brush = context.CreateSolidColorBrush(&rgba(0xFF00_0000), None)?;
                context.SetAntialiasMode(D2D1_ANTIALIAS_MODE_ALIASED);
                for run in code.runs() {
                    let place = D2D_RECT_F {
                        left: run.from as f32 * square,
                        top: run.row as f32 * square,
                        right: run.to as f32 * square,
                        bottom: (run.row + 1) as f32 * square,
                    };
                    context.FillRectangle(&place, &brush);
                }
                context.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            }
            Ok(())
        })
    }

    fn draw(
        &self,
        width: i32,
        height: i32,
        inset: i32,
        paint: impl FnOnce(&ID2D1DeviceContext) -> Result<()>,
    ) -> Result<Drawn> {
        let (width, height) = (width.max(1), height.max(1));
        let size = Size {
            Width: width as f32,
            Height: height as f32,
        };
        let surface = self.surfaces.CreateDrawingSurface(
            size,
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            DirectXAlphaMode::Premultiplied,
        )?;
        let interop: ICompositionDrawingSurfaceInterop = surface.cast()?;
        let mut at = POINT::default();
        // SAFETY: the whole surface is drawn in one BeginDraw/EndDraw pair on the UI thread (`paint` cannot start
        // another: it only gets the context), and EndDraw runs whatever `paint` returns.
        unsafe {
            let context: ID2D1DeviceContext = interop.BeginDraw(None, &mut at)?;
            // Small surfaces share a texture: the drawing starts at the offset BeginDraw gives.
            context.SetTransform(&Matrix3x2::translation(at.x as f32, at.y as f32));
            context.Clear(Some(&D2D1_COLOR_F::default()));
            let painted = paint(&context);
            interop.EndDraw()?;
            painted?;
        }
        let bytes = (width * height * 4) as usize;
        let mut memory = self.memory.get();
        memory.surfaces += 1;
        memory.surface_bytes += bytes;
        self.memory.set(memory);
        COUNTS.with(|c| {
            c.surfaces.set(c.surfaces.get() + 1);
            c.surface_bytes.set(c.surface_bytes.get() + bytes);
        });
        let counted = CountedSurface {
            surface,
            bytes,
            count: self.memory.clone(),
            shadow: Cell::new(0),
            shadow_count: Cell::new(0),
        };
        let visual = self.compositor.CreateSpriteVisual()?;
        visual.SetSize(Vector2 {
            X: size.Width,
            Y: size.Height,
        })?;
        let brush = self
            .compositor
            .CreateSurfaceBrushWithSurface(&counted.surface)?;
        visual.SetBrush(&brush)?;
        Ok(Drawn {
            visual,
            height,
            inset,
            surface: counted,
        })
    }

    /// Shows the `size` strip of `source` at `at`, in its place, fading from clear to opaque in the direction `fade`
    /// names. The compositor keeps the strip's picture up to date, animations included.
    pub fn edge_fade(
        &self,
        source: &Visual,
        at: Vector3,
        size: Vector2,
        fade: Fade,
    ) -> Result<EdgeFade> {
        let vertical = matches!(fade, Fade::Down | Fade::Up);
        let steps = if vertical { size.Y } else { size.X }.max(1.0) as u32;
        let alphas: Vec<u8> = (0..steps)
            .map(|step| {
                let share = (step as f32 + 0.5) / steps as f32;
                let alpha = if matches!(fade, Fade::ToRight | Fade::Down) {
                    share
                } else {
                    1.0 - share
                };
                (alpha * 255.0).round() as u8
            })
            .collect();
        let (width, height, data) = if vertical {
            let data = alphas.iter().flat_map(|&a| [a; 16]).collect();
            (4, steps, data)
        } else {
            let row: Vec<u8> = alphas.iter().flat_map(|&a| [a; 4]).collect();
            (steps, 4, row.repeat(4))
        };
        let mask = self.picture(&Pixels {
            width,
            height,
            data,
        })?;
        let mask_brush = self
            .compositor
            .CreateSurfaceBrushWithSurface(&mask.surface.surface)?;
        mask_brush.SetStretch(CompositionStretch::Fill)?;
        let strip = self.compositor.CreateVisualSurface()?;
        strip.SetSourceVisual(source)?;
        strip.SetSourceOffset(Vector2 { X: at.X, Y: at.Y })?;
        strip.SetSourceSize(size)?;
        let brush = self.compositor.CreateMaskBrush()?;
        brush.SetSource(&self.compositor.CreateSurfaceBrushWithSurface(&strip)?)?;
        brush.SetMask(&mask_brush)?;
        let visual = self.compositor.CreateSpriteVisual()?;
        visual.SetBrush(&brush)?;
        visual.SetSize(size)?;
        visual.SetOffset(at)?;
        Ok(EdgeFade {
            visual,
            _mask: mask,
        })
    }

    /// A plain rectangle.
    pub fn fill(&self, color: u32, width: f32, height: f32) -> Result<SpriteVisual> {
        let visual = self.compositor.CreateSpriteVisual()?;
        visual.SetBrush(&self.compositor.CreateColorBrushWithColor(argb(color))?)?;
        visual.SetSize(Vector2 {
            X: width,
            Y: height,
        })?;
        Ok(visual)
    }

    /// A rectangle filled with a gradient between (position 0 to 1, colour) stops, left to right or top to bottom.
    pub fn gradient(
        &self,
        stops: &[(f32, u32)],
        vertical: bool,
        width: f32,
        height: f32,
    ) -> Result<SpriteVisual> {
        let brush = self.compositor.CreateLinearGradientBrush()?;
        brush.SetStartPoint(Vector2 { X: 0.0, Y: 0.0 })?;
        brush.SetEndPoint(if vertical {
            Vector2 { X: 0.0, Y: 1.0 }
        } else {
            Vector2 { X: 1.0, Y: 0.0 }
        })?;
        for &(offset, color) in stops {
            let stop = self
                .compositor
                .CreateColorGradientStopWithOffsetAndColor(offset, argb(color))?;
            brush.ColorStops()?.Append(&stop)?;
        }
        let visual = self.compositor.CreateSpriteVisual()?;
        visual.SetBrush(&brush)?;
        visual.SetSize(Vector2 {
            X: width,
            Y: height,
        })?;
        Ok(visual)
    }

    /// A selector pill with an inside cursor. The two halves of a joined pill have one square edge.
    pub fn selector_pill(
        &self,
        size: Vector2,
        radius: f32,
        fill: u32,
        line: f32,
        focused: bool,
        half: Option<bool>,
    ) -> Result<ContainerVisual> {
        let pill = self.compositor.CreateContainerVisual()?;
        let (width, height) = (size.X, size.Y);
        let extended = width + half.map_or(0.0, |_| radius);
        let left = if half == Some(false) { -radius } else { 0.0 };
        if half.is_some() {
            pill.SetSize(size)?;
            pill.SetClip(&self.compositor.CreateInsetClip()?)?;
        }
        let children = pill.Children()?;
        if fill >> 24 != 0 {
            let body = self.fill(fill, extended, height)?;
            body.SetClip(&self.rounded_clip(extended, height, radius)?)?;
            body.SetOffset(point(left, 0.0))?;
            children.InsertAtTop(&body)?;
        }
        if focused {
            let ring = self.outline(extended, height, radius, line)?;
            ring.SetOffset(point(left, 0.0))?;
            children.InsertAtTop(&ring)?;
            if let Some(start) = half {
                let edge = self.fill(u32::MAX, line, height)?;
                edge.SetOffset(point(if start { width - line } else { 0.0 }, 0.0))?;
                children.InsertAtTop(&edge)?;
            }
        }
        Ok(pill)
    }

    /// A white rounded outline `line` thick whose outer edge is a `width` x `height` box with `radius` corners.
    pub fn outline(&self, width: f32, height: f32, radius: f32, line: f32) -> Result<ShapeVisual> {
        self.outline_in(u32::MAX, width, height, radius, line)
    }

    /// [`Self::outline`] in `color`.
    pub fn outline_in(
        &self,
        color: u32,
        width: f32,
        height: f32,
        radius: f32,
        line: f32,
    ) -> Result<ShapeVisual> {
        Ok(self.outline_shape(color, width, height, radius, line)?.0)
    }

    /// [`Self::outline_in`] with the shape it strokes, for an outline whose size moves (its path is `line` smaller).
    pub fn outline_shape(
        &self,
        color: u32,
        width: f32,
        height: f32,
        radius: f32,
        line: f32,
    ) -> Result<(ShapeVisual, CompositionRoundedRectangleGeometry)> {
        let geometry = self.compositor.CreateRoundedRectangleGeometry()?;
        let half = line / 2.0;
        geometry.SetOffset(Vector2 { X: half, Y: half })?;
        geometry.SetSize(Vector2 {
            X: width - line,
            Y: height - line,
        })?;
        geometry.SetCornerRadius(Vector2 {
            X: radius - half,
            Y: radius - half,
        })?;
        let shape = self.compositor.CreateSpriteShapeWithGeometry(&geometry)?;
        shape.SetStrokeBrush(&self.compositor.CreateColorBrushWithColor(argb(color))?)?;
        shape.SetStrokeThickness(line)?;
        let visual = self.compositor.CreateShapeVisual()?;
        visual.SetSize(Vector2 {
            X: width,
            Y: height,
        })?;
        visual.Shapes()?.Append(&shape)?;
        Ok((visual, geometry))
    }

    /// A rounded-rectangle clip. It needs no surface, unlike a mask brush (a mask surface per card size, and a
    /// second sampler per card).
    pub fn rounded_clip(&self, width: f32, height: f32, radius: f32) -> Result<CompositionClip> {
        let key = [width, height, radius].map(f32::to_bits);
        if let Some(clip) = self.clips.borrow().get(&key) {
            return Ok(clip.clone());
        }
        let geometry = self.compositor.CreateRoundedRectangleGeometry()?;
        geometry.SetSize(Vector2 {
            X: width,
            Y: height,
        })?;
        geometry.SetCornerRadius(Vector2 {
            X: radius,
            Y: radius,
        })?;
        let clip: CompositionClip = self
            .compositor
            .CreateGeometricClipWithGeometry(&geometry)?
            .cast()?;
        self.clips.borrow_mut().insert(key, clip.clone());
        Ok(clip)
    }
}

/// Where the caret stands before the text unit `at`.
pub fn text_x(layout: &IDWriteTextLayout, at: usize) -> f32 {
    let (mut x, mut y, mut metrics) = (0.0, 0.0, DWRITE_HIT_TEST_METRICS::default());
    // SAFETY: the out pointers are to live locals.
    let found =
        unsafe { layout.HitTestTextPosition(at as u32, false, &mut x, &mut y, &mut metrics) };
    if found.is_ok() { x } else { 0.0 }
}

/// The stretches a range covers on its line; mixed directions can make several.
fn spans(layout: &IDWriteTextLayout, range: &Range<usize>) -> Result<Vec<(f32, f32)>> {
    if range.is_empty() {
        return Ok(Vec::new());
    }
    let mut found = [DWRITE_HIT_TEST_METRICS::default(); 16];
    let mut count = 0;
    // SAFETY: the out pointers are to live locals, and the call is told how many metrics fit.
    unsafe {
        layout.HitTestTextRange(
            range.start as u32,
            range.len() as u32,
            0.0,
            0.0,
            Some(&mut found),
            &mut count,
        )?;
    }
    let found = found.iter().take(count as usize);
    Ok(found.map(|m| (m.left, m.left + m.width)).collect())
}

pub fn point(x: f32, y: f32) -> Vector3 {
    Vector3 { X: x, Y: y, Z: 0.0 }
}

pub(super) fn argb(color: u32) -> Color {
    let [a, r, g, b] = color.to_be_bytes();
    Color {
        A: a,
        R: r,
        G: g,
        B: b,
    }
}

fn rgba(color: u32) -> D2D1_COLOR_F {
    let [a, r, g, b] = color.to_be_bytes().map(|c| f32::from(c) / 255.0);
    D2D1_COLOR_F { r, g, b, a }
}

impl Drop for Graphics {
    fn drop(&mut self) {
        COUNTS.with(|c| c.graphics.set(c.graphics.get().saturating_sub(1)));
    }
}

/// How many drawing contexts are alive on this thread, and how many devices and text engines it ever created.
#[derive(Default)]
struct Counts {
    /// Drawing surfaces alive on the thread (every context's), and their bytes: what closing a slot gives back.
    surfaces: Cell<usize>,
    surface_bytes: Cell<usize>,
    graphics: Cell<usize>,
    devices: Cell<usize>,
    text_engines: Cell<usize>,
}

thread_local! {
    /// The thread's one D3D11 device and composition graphics device: every slot draws through it, so a page, the bar
    /// and the menus don't each hold a driver device of their own (a few MiB each).
    static SHARED_DEVICE: RefCell<Option<(ID3D11Device, CompositionGraphicsDevice)>> = const { RefCell::new(None) };
    static SHARED_TEXT: RefCell<Option<(std::path::PathBuf, Rc<TextEngine>)>> = const { RefCell::new(None) };
    static COUNTS: Counts = Counts::default();
}

/// `(live drawing contexts, devices created, text engines created)` on this thread, for the stats.
pub fn shared_counts() -> (usize, usize, usize) {
    COUNTS.with(|c| (c.graphics.get(), c.devices.get(), c.text_engines.get()))
}

/// `(surfaces, bytes)` alive on this thread across every drawing context.
pub fn live_surfaces() -> (usize, usize) {
    COUNTS.with(|c| (c.surfaces.get(), c.surface_bytes.get()))
}

/// The thread's device, made now when there is none or it is lost; `lost` is the caller's dead device, which is
/// replaced once and then shared again.
fn shared_device(
    compositor: &Compositor,
    lost: Option<&ID3D11Device>,
) -> Result<(ID3D11Device, CompositionGraphicsDevice)> {
    SHARED_DEVICE.with_borrow_mut(|shared| {
        if let Some((device, surfaces)) = shared.as_ref() {
            // SAFETY: a query on a live device.
            let alive = unsafe { device.GetDeviceRemovedReason() }.is_ok();
            if alive && lost.is_none_or(|lost| lost != device) {
                return Ok((device.clone(), surfaces.clone()));
            }
        }
        let made = create_device(compositor)?;
        COUNTS.with(|c| c.devices.set(c.devices.get() + 1));
        *shared = Some(made.clone());
        Ok(made)
    })
}

fn create_device(compositor: &Compositor) -> Result<(ID3D11Device, CompositionGraphicsDevice)> {
    let mut device = None;
    // SAFETY: the out pointer is a live local; the interfaces passed on are the ones just created.
    unsafe {
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            Some(&[D3D_FEATURE_LEVEL_11_0]),
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            None,
        )?;
        let device: ID3D11Device = device.ok_or_else(windows_core::Error::empty)?;
        let factory: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
        let d2d = factory.CreateDevice(&device.cast::<IDXGIDevice>()?)?;
        let interop: ICompositorInterop = compositor.cast()?;
        Ok((device, interop.CreateGraphicsDevice(&d2d)?))
    }
}
