//! Where a film is on screen: its picture, its subtitles and the player's controls, as visuals of the system compositor under
//! the page. The picture and the subtitles are swap chains, which a XAML app shows in a `SwapChainPanel` each. UI thread.
#![allow(non_snake_case)] // The interface's own names.

use std::cell::RefCell;
use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::Arc;

use bale_ui::log;
use bale_ui::win::UiThread;
use bale_ui::win::player::{Button, Content, PlayerView, Progress};
use windows::UI::Color;
use windows::UI::Composition::{
    CompositionStretch, Compositor, ContainerVisual, ICompositionSurface, SpriteVisual,
};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::WinRT::Composition::ICompositorInterop;
use windows_core::{HRESULT, IUnknown, IUnknown_Vtbl, Interface, Result, implement, interface};
use windows_numerics::Vector2;

struct Stage {
    compositor: Compositor,
    /// Everything of the film, under the page.
    film: ContainerVisual,
    page: ContainerVisual,
    size: (f32, f32),
    fonts: PathBuf,
    ui: UiThread,
    shown: Option<Shown>,
}

/// The film's visuals, from the bottom up.
struct Shown {
    black: SpriteVisual,
    video: SpriteVisual,
    subtitles: SpriteVisual,
    controls: Option<PlayerView>,
}

thread_local! {
    static STAGE: RefCell<Option<Stage>> = const { RefCell::new(None) };
}

/// Makes the film's place and the page's over it; answers with the page's.
pub fn install(
    compositor: &Compositor,
    root: &ContainerVisual,
    size: (f32, f32),
    fonts: PathBuf,
    ui: UiThread,
) -> Result<ContainerVisual> {
    let film = compositor.CreateContainerVisual()?;
    let page = compositor.CreateContainerVisual()?;
    root.Children()?.InsertAtTop(&film)?;
    root.Children()?.InsertAtTop(&page)?;
    STAGE.set(Some(Stage {
        compositor: compositor.clone(),
        film,
        page: page.clone(),
        size,
        fonts,
        ui,
        shown: None,
    }));
    Ok(page)
}

fn with<R>(work: impl FnOnce(&mut Stage) -> Result<R>) -> Result<R> {
    STAGE.with_borrow_mut(|stage| match stage {
        Some(stage) => work(stage),
        None => Err(HRESULT(0x8000_FFFF_u32 as i32).into()), // E_UNEXPECTED
    })
}

/// The window in pixels.
pub fn size() -> Result<(u32, u32)> {
    with(|stage| Ok((stage.size.0 as u32, stage.size.1 as u32)))
}

/// A black screen where the page was. With `controls`, the player's own controls lie over the film.
pub fn open(controls: bool) -> Result<()> {
    close()?;
    with(|stage| {
        let children = stage.film.Children()?;
        let sprite = || {
            let visual = stage.compositor.CreateSpriteVisual()?;
            visual.SetSize(vector(stage.size))?;
            children.InsertAtTop(&visual)?;
            Ok::<_, windows_core::Error>(visual)
        };
        let (black, video, subtitles) = (sprite()?, sprite()?, sprite()?);
        black.SetBrush(&stage.compositor.CreateColorBrushWithColor(Color {
            A: 255,
            R: 0,
            G: 0,
            B: 0,
        })?)?;
        let controls = if controls {
            let over = stage.compositor.CreateContainerVisual()?;
            children.InsertAtTop(&over)?;
            let mut view = PlayerView::new(
                &stage.compositor,
                &over,
                stage.size,
                &stage.fonts,
                stage.ui.clone(),
                Arc::new(|_| {}),
            )?;
            view.set(sample_controls())?;
            view.set_visible(true)?;
            Some(view)
        } else {
            None
        };
        stage.page.SetIsVisible(false)?;
        stage.shown = Some(Shown {
            black,
            video,
            subtitles,
            controls,
        });
        Ok(())
    })
}

pub fn close() -> Result<()> {
    with(|stage| {
        stage.shown = None;
        stage.film.Children()?.RemoveAll()?;
        stage.page.SetIsVisible(true)
    })
}

pub fn progress(position: f64, duration: f64, playing: bool) -> Result<()> {
    let clock = |seconds: f64| format!("{}:{:02}", seconds as u64 / 60, seconds as u64 % 60);
    with(|stage| {
        let Some(controls) = stage.shown.as_mut().and_then(|it| it.controls.as_mut()) else {
            return Ok(());
        };
        controls.progress(Progress {
            fraction: (position / duration.max(1.0)) as f32,
            elapsed: clock(position),
            remaining: format!("\u{2212}{}", clock((duration - position).max(0.0))),
            playing,
            scrubbing: false,
        })
    })
}

/// Shows the engine's swap chain. The compositor opens the surface for itself, so the handle is only borrowed.
pub fn show_video(handle: isize) -> Result<()> {
    with(|stage| {
        let interop: ICompositorInterop = stage.compositor.cast()?;
        // SAFETY: the engine's handle, open for this call.
        let surface =
            unsafe { interop.CreateCompositionSurfaceForHandle(HANDLE(handle as *mut c_void)) }?;
        put(stage, |shown| &shown.video, &surface)
    })
}

/// Fills one of the film's visuals with `surface`.
fn put(
    stage: &Stage,
    which: impl Fn(&Shown) -> &SpriteVisual,
    surface: &ICompositionSurface,
) -> Result<()> {
    let Some(shown) = &stage.shown else {
        return Ok(()); // Closed meanwhile.
    };
    let brush = stage.compositor.CreateSurfaceBrushWithSurface(surface)?;
    brush.SetStretch(CompositionStretch::Fill)?;
    which(shown).SetBrush(&brush)
}

fn vector(size: (f32, f32)) -> Vector2 {
    Vector2 {
        X: size.0,
        Y: size.1,
    }
}

pub fn resize(size: (f32, f32)) -> Result<()> {
    with(|stage| {
        stage.size = size;
        let Some(shown) = &mut stage.shown else {
            return Ok(());
        };
        for visual in [&shown.black, &shown.video, &shown.subtitles] {
            visual.SetSize(vector(size))?;
        }
        match &mut shown.controls {
            Some(controls) => controls.resize(size),
            None => Ok(()),
        }
    })
}

/// windows.ui.xaml.media.dxinterop.h: what the subtitle layer (native/bale-gpu/src/subs/overlay.rs) asks of its panel.
#[interface("F92F19D2-3ADE-45A6-A20C-F6F1EA90554B")]
pub unsafe trait ISwapChainPanelNative: IUnknown {
    unsafe fn SetSwapChain(&self, swap_chain: *mut c_void) -> HRESULT;
}

/// Stands in for the XAML panel: puts the swap chain it is given on the stage.
#[implement(ISwapChainPanelNative)]
pub struct SubtitlePanel;

impl ISwapChainPanelNative_Impl for SubtitlePanel_Impl {
    unsafe fn SetSwapChain(&self, swap_chain: *mut c_void) -> HRESULT {
        // SAFETY: the caller's live swap chain, or null to take it away, which `close` does here.
        let Some(swap_chain) = (unsafe { IUnknown::from_raw_borrowed(&swap_chain) }) else {
            return HRESULT(0);
        };
        let shown = with(|stage| {
            let interop: ICompositorInterop = stage.compositor.cast()?;
            // SAFETY: a live composition swap chain.
            let surface = unsafe { interop.CreateCompositionSurfaceForSwapChain(swap_chain) }?;
            put(stage, |shown| &shown.subtitles, &surface)
        });
        match shown {
            Ok(()) => HRESULT(0),
            Err(error) => {
                log::write(&format!("subtitle layer: {error}"));
                error.code()
            }
        }
    }
}

fn sample_controls() -> Content {
    let button = |glyph: &str, name: &str, right| Button {
        glyph: glyph.to_owned(),
        name: name.to_owned(),
        right,
        ..Button::default()
    };
    Content {
        eyebrow: "TEST APP".to_owned(),
        title: "A film without XAML".to_owned(),
        buttons: vec![
            button("skip-back", "Skip back", false),
            button("play-pause", "Pause", false),
            button("skip-forward", "Skip forward", false),
            button("audio", "Audio", true),
            button("subtitles", "Subtitles", true),
            button("options", "Options", true),
            button("close", "Close", true),
        ],
        chapters: vec![0.2, 0.5, 0.8],
    }
}
