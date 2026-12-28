//! What the host says to the window, whichever it is: the app in C# through `abi.rs`, the program in Rust through
//! [`crate::program`]. Everything is on the UI thread, but for [`is_away`]. A panic ends here.

use std::path::PathBuf;

use bale_app::coming_back::Event as SystemEvent;
use bale_app::navigation::Event;
use bale_app::overlays::host::Ask as LayerAsk;
use bale_app::window::keys::Key;
use ui::win::UiThread;
use windows::UI::Composition::{Compositor, ContainerVisual, Visual};

use super::host::Host;
use super::keys::Done;
use super::stage::{Size, Stage};
use super::{
    WINDOW, Window, colours, coming_back, connection, fades, focus, ground, guarded, happen, keys,
    screens, way,
};
use crate::abi::app_abi::overlays;
use crate::abi::{E_INVALIDARG, E_UNEXPECTED, pixels};
use crate::console::rest;

pub use super::coming_back::is_away;

/// Where everything is drawn.
pub struct Place {
    pub compositor: Compositor,
    /// Over the whole window; nothing else draws in it.
    pub container: ContainerVisual,
    /// In the host's units, of which each is so many pixels.
    pub size: (f32, f32),
    pub scale: f32,
    /// The app's own files.
    pub assets: PathBuf,
}

/// Runs `work`. Its error is an HRESULT.
fn done(what: &str, work: impl FnOnce() -> Result<(), i32>) -> Result<(), i32> {
    guarded(what, work).unwrap_or(Err(E_UNEXPECTED))
}

fn size((width, height): (f32, f32), scale: f32) -> Result<Size, i32> {
    pixels(width, height, scale).ok_or(E_INVALIDARG)?;
    Ok(Size {
        width,
        height,
        scale,
    })
}

/// Gives everything that is drawn its place: once, before anything else.
pub fn open(place: Place, host: Host) -> Result<(), i32> {
    done("open", || {
        let size = size(place.size, place.scale)?;
        let made = || {
            windows_core::Result::Ok(Window {
                host,
                answer: None,
                compositor: place.compositor,
                assets: place.assets,
                ui: UiThread::current()?,
                device: None,
                size,
                highlight: None,
                stage: Stage::new(place.container),
                gradient: ground::Gradient::default(),
                fades: fades::Fades::default(),
                focus: bale_app::window::focus::Focus::default(),
                keys: bale_app::window::keys::Keys::default(),
                reads: None,
            })
        };
        let window = made().map_err(|error| error.code().0)?;
        connection::begin(window.ui.clone());
        WINDOW.set(Some(window));
        colours::follow();
        Ok(())
    })
}

/// Something happened that the way between the pages follows. The first is [`Event::Start`].
pub fn tell(event: Event) -> Result<(), i32> {
    done("an event", || {
        happen(event);
        Ok(())
    })
}

/// A key while the window has the focus.
pub fn key(key: Key) -> Option<Done> {
    let done = guarded("a key", || keys::key(key));
    #[cfg(feature = "debug-probes")]
    if let Some(done) = done {
        let reply = done.reply as i32;
        crate::abi::debug_server::notes::key(key, done.whose, reply, done.is_dropped);
    }
    done
}

/// A key goes down, whoever gets it: a page, the player or a text field.
pub fn pressed() {
    rest::pressed(super::now());
}

/// Back. True: something had a use for it, or asks whether to leave Bale.
pub fn back() -> bool {
    super::back()
}

/// While a key goes nowhere, because one page fades into another. Back still reaches a player that fades in.
pub fn drops_key(is_back: bool) -> bool {
    way(|way| way.drops_key(is_back)).unwrap_or_default()
}

/// The place of everything that is drawn has the focus, or hasn't any more.
pub fn focus(has_focus: bool) {
    guarded("the focus", || focus::element_changed(has_focus));
}

pub fn resized(units: (f32, f32), scale: f32) -> Result<(), i32> {
    done("a size", || {
        let size = size(units, scale)?;
        screens::resize(size);
        overlays::guarded(|| {
            overlays::ask(LayerAsk::Window {
                width: size.width,
                height: size.height,
                scale,
            })
        });
        Ok(())
    })
}

/// What the system says of the app, and what became of what the host does about it. False when there is no window: then nothing
/// is done, and the system needn't wait.
pub fn system(event: SystemEvent) -> bool {
    guarded("the system", || coming_back::hear(event)).unwrap_or_default()
}

/// The player that was opened last is laid out in this visual of the host's, and fades in now. It is clear until then.
pub fn player_is_there(visual: Visual) -> Result<(), i32> {
    done("the player", || {
        fades::player_is_there(visual);
        Ok(())
    })
}

/// Opens again what couldn't be drawn at all.
pub fn open_again() {
    guarded("opening again", screens::open_all_again);
}
