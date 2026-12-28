//! Where the visit's subtitles are drawn: on the page's SwapChainPanel, or in a visual of the program's. bale_gpu.dll hands its
//! swap chain to a panel's own interface; what stands in for the panel here makes a composition surface of it, as the film's
//! picture is one (`film/picture.rs`).
#![allow(non_snake_case)] // The interface's own name.

use std::ffi::c_void;

use ui::log;
use windows::UI::Composition::{CompositionStretch, ContainerVisual};
use windows::Win32::System::WinRT::Composition::ICompositorInterop;
use windows_core::{
    HRESULT, IInspectable, IUnknown, IUnknown_Vtbl, Interface, Result, implement, interface,
};
use windows_numerics::Vector2;

use crate::gpu_layer::Target;

/// Kept longer than what draws on it.
pub enum SubtitlePlace {
    /// None: C# has none to give.
    Panel(Option<IInspectable>),
    Visual(ISwapChainPanelNative),
}

impl SubtitlePlace {
    /// `visual`: as large as the window. The subtitles fill it, pixel for pixel.
    pub fn in_visual(visual: ContainerVisual) -> Self {
        Self::Visual(StandsIn { visual }.into())
    }

    pub fn target(&self) -> Target {
        match self {
            Self::Panel(panel) => Target::Panel(
                panel
                    .as_ref()
                    .map_or(std::ptr::null_mut(), Interface::as_raw),
            ),
            Self::Visual(visual) => Target::Pixels(visual.as_raw()),
        }
    }
}

/// windows.ui.xaml.media.dxinterop.h: what the layer asks of its panel (native/bale-gpu/src/panel.rs). UI thread.
#[interface("F92F19D2-3ADE-45A6-A20C-F6F1EA90554B")]
pub unsafe trait ISwapChainPanelNative: IUnknown {
    unsafe fn SetSwapChain(&self, swap_chain: *mut c_void) -> HRESULT;
}

#[implement(ISwapChainPanelNative)]
struct StandsIn {
    visual: ContainerVisual,
}

impl ISwapChainPanelNative_Impl for StandsIn_Impl {
    unsafe fn SetSwapChain(&self, swap_chain: *mut c_void) -> HRESULT {
        // SAFETY: the caller's live swap chain, or null to take it away.
        let done = match unsafe { IUnknown::from_raw_borrowed(&swap_chain) } {
            Some(swap_chain) => put(&self.visual, swap_chain),
            None => self
                .visual
                .Children()
                .and_then(|children| children.RemoveAll()),
        };
        done.map_or_else(
            |error| {
                log::write(&format!("the subtitles' surface: {error}"));
                error.code()
            },
            |()| HRESULT(0),
        )
    }
}

fn put(place: &ContainerVisual, swap_chain: &IUnknown) -> Result<()> {
    let compositor = place.Compositor()?;
    let interop: ICompositorInterop = compositor.cast()?;
    // SAFETY: a live composition swap chain. The surface keeps its own reference to it.
    let surface = unsafe { interop.CreateCompositionSurfaceForSwapChain(swap_chain) }?;
    let brush = compositor.CreateSurfaceBrushWithSurface(&surface)?;
    brush.SetStretch(CompositionStretch::Fill)?;
    let shown = compositor.CreateSpriteVisual()?;
    shown.SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 1.0 })?;
    shown.SetBrush(&brush)?;
    let children = place.Children()?;
    children.RemoveAll()?;
    children.InsertAtTop(&shown)
}
