//! Opening the drawn layer in the page's element, its size, and what comes back from it. What it draws is told to it in
//! `drawing.rs`.

use std::ffi::c_void;
use std::sync::Arc;

use bale_app::player_face::PlayerFace;
use ui::player_content::Event;
use ui::win::UiThread;
use ui::win::player::{self, PlayerView};

use super::super::{E_HANDLE, Kind, OK, Place, bale_ui_resize, open_page};
use super::controls::FaceWork;
use super::{visit, with};
#[cfg(feature = "debug-probes")]
use crate::abi::debug_server;

/// Opens the drawn layer in `container`, as `bale_ui_open` a page: only while the page is asked for it. Keys of the layer go
/// to `bale_player_key_in_layer`; suspending, the accent and closing go through `handle`, as for every page.
///
/// # Safety
/// As `bale_ui_open`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_player_open_layer(
    player: u64,
    compositor: *mut c_void,
    container: *mut c_void,
    width: f32,
    height: f32,
    scale: f32,
    assets: *const u8,
    assets_length: usize,
    handle: *mut u64,
) -> i32 {
    let Some(visit) = visit(player) else {
        return E_HANDLE;
    };
    let layer = &visit.controls.layer;
    let mut number = 0;
    // SAFETY: the caller's promises, passed on.
    let opened = unsafe {
        open_page(
            (compositor, container),
            (width, height, scale),
            (assets, assets_length),
            handle,
            Place::Page,
            |host| {
                number = host.handle;
                let events = Arc::new(move |event: Event| drawn(player, number, event));
                let view = PlayerView::new(
                    &host.compositor,
                    &host.root,
                    host.size,
                    &host.assets.join("Fonts"),
                    UiThread::current()?,
                    events,
                )?;
                player::install(view);
                Ok(Kind::Player)
            },
        )
    };
    if opened == OK {
        layer.opened(number, (f64::from(width), f64::from(height)));
    }
    #[cfg(feature = "debug-probes")]
    debug_server::stage::layer_opened("Player", opened);
    opened
}

/// The drawn controls say something. They post it, so that it is never inside another call.
fn drawn(player: u64, handle: u64, event: Event) {
    with(player, |visit| {
        if visit.controls.layer.handle() == Some(handle) {
            let drawn: FaceWork =
                Box::new(|face, now| face.tell(now, |face, now| face.drawn(event, now)));
            visit.tell_controls(drawn);
        }
    });
}

/// The page's element with the drawing has another size, in its own units.
#[unsafe(no_mangle)]
pub extern "C" fn bale_player_resize(player: u64, width: f32, height: f32, scale: f32) -> i32 {
    let resized = with(player, |visit| {
        let layer = &visit.controls.layer;
        if let Some(handle) = layer.handle() {
            bale_ui_resize(handle, width, height, scale);
            layer.resized((f64::from(width), f64::from(height)));
        }
        visit.tell_controls(Box::new(|face, now| face.tell(now, PlayerFace::resized)));
    });
    resized.map_or(E_HANDLE, |()| OK)
}
