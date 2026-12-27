//! The back bar of the page on screen (ui-components B.4 Back bar, behavior-spec TB-9): the top bar's view
//! (`topbar::BarView`) with the wordmark, an optional tagline and one anchored Back tab, in a slot of its own, so that the
//! shell's bar can be open too while one page gives way to the other. One per thread.

use std::path::Path;

use windows::UI::Composition::ContainerVisual;
use windows_core::Result;

use super::gfx::point;
use super::topbar::BarView;
use crate::bar_content::{self, Back};
use crate::layout::{Layout, XBOX, scale_for};

super::slot::page_slot!(BarView);

/// Opens it in `place`, which lies over the whole page. `window`: the page's size in pixels. `fonts`: their folder.
pub fn open(place: &ContainerVisual, window: (f32, f32), fonts: &Path) -> Result<()> {
    let (size, scale) = put_in_place(place, window)?;
    install(BarView::new(
        &place.Compositor()?,
        place,
        size,
        scale,
        fonts,
    )?);
    Ok(())
}

pub fn set(back: Back) {
    let layout = Layout::new(XBOX);
    with("back bar", |view| {
        let content = bar_content::back_bar(&layout, back, &|text| view.measured(&layout, text));
        view.set(content)
    });
}

pub fn resize(place: &ContainerVisual, window: (f32, f32)) {
    with("back bar resize", |view| {
        let (size, scale) = put_in_place(place, window)?;
        view.resize(size, scale)
    });
}

/// Where a toast goes beside Back, in the window: Back at its widest, and the leftmost place the toast may reach.
pub fn toast_room() -> Option<([f32; 4], f32)> {
    let room = with("back bar toast room", |view| Ok(view.toast_room()))??;
    Some(bar_content::in_window(&Layout::new(XBOX), room))
}

/// The bar's box in the window, whose size in pixels and scale it gives.
fn put_in_place(place: &ContainerVisual, window: (f32, f32)) -> Result<((f32, f32), f32)> {
    let scale = scale_for(window, &XBOX);
    let [left, top, width, height] = bar_content::place(&Layout::new(XBOX));
    place.SetOffset(point((left * scale).round(), (top * scale).round()))?;
    Ok(((width * scale, height * scale), scale))
}
