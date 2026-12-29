//! Opening the drawn layer in its place, its size, and what comes back from it. What it draws is told to it in `drawing.rs`.

use std::sync::Arc;

use bale_app::player_face::PlayerFace;
use ui::player_content::Event;
use ui::win::UiThread;
use ui::win::player::{self, PlayerView};

use super::super::{self as drawn_page, E_HANDLE, Ground, Kind, Place, open_drawn};
use super::controls::FaceWork;
use super::{visit, with};
#[cfg(feature = "debug-probes")]
use crate::abi::debug_server;

/// Opens the drawn layer on this ground, of this size in the program's units: only while the player asks for it. Gives the
/// handle, through which suspending, the accent and closing go, as for every page.
pub fn open(player: u64, ground: &Ground, (width, height): (f32, f32)) -> Result<u64, i32> {
    let visit = visit(player).ok_or(E_HANDLE)?;
    let handle = open_drawn(ground, Place::Page, |host| {
        let number = host.handle;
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
    });
    #[cfg(feature = "debug-probes")]
    debug_server::stage::layer_opened(handle.as_ref().err().copied());
    let handle = handle?;
    let layer = &visit.controls.layer;
    layer.opened(handle, (f64::from(width), f64::from(height)));
    Ok(handle)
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

/// The place of the drawing has another size, in units.
pub fn resize(player: u64, (width, height): (f32, f32), scale: f32) {
    with(player, |visit| {
        let layer = &visit.controls.layer;
        if let Some(handle) = layer.handle() {
            _ = drawn_page::resize(handle, (width, height), scale);
            layer.resized((f64::from(width), f64::from(height)));
        }
        visit.tell_controls(Box::new(|face, now| face.tell(now, PlayerFace::resized)));
    });
}
