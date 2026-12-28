//! The error with its Retry, which is there even when nothing of the controls can be drawn. The page lends the place for it,
//! and has the keys.

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::path::Path;

use bale_app::player_host::Ask;
use ui::log;
use ui::win::overlay::Surface;
use windows::UI::Composition::{Compositor, ContainerVisual};
use windows_core::{IInspectable, Interface, Result};

use super::super::{E_HANDLE, E_POINTER, OK, pixels, text, to_host_units};
use super::visit::Visit;
use super::{from_host, with};

const RETRY: &str = "Retry";

#[derive(Default)]
pub struct ErrorScreen {
    message: RefCell<String>,
    place: RefCell<Option<Place>>,
    is_drawn: Cell<bool>,
}

struct Place {
    root: ContainerVisual,
    surface: Surface,
}

impl Drop for Place {
    fn drop(&mut self) {
        let gone = self
            .root
            .Children()
            .and_then(|children| children.RemoveAll());
        if let Err(error) = gone {
            log::write(&format!("the player's error doesn't go: {error}"));
        }
    }
}

impl ErrorScreen {
    pub fn open(
        &self,
        compositor: &Compositor,
        root: ContainerVisual,
        assets: &Path,
    ) -> Result<()> {
        let surface = Surface::new(compositor, &root, &assets.join("Fonts"))?;
        *self.place.borrow_mut() = Some(Place { root, surface });
        Ok(())
    }

    /// `size`: of the page's element in its own units, each `scale` pixels. Before it is known nothing is drawn.
    fn draw(&self, (width, height): (f32, f32), scale: f32) -> Result<()> {
        let mut place = self.place.borrow_mut();
        let (Some(place), Some(window)) = (place.as_mut(), pixels(width, height, scale)) else {
            return Ok(());
        };
        to_host_units(&place.root, scale)?;
        (place.surface).set_error(window, &self.message.borrow(), RETRY, true)?;
        self.is_drawn.set(true);
        Ok(())
    }

    fn close(&self) {
        self.is_drawn.set(false);
        self.place.take();
    }

    /// The error that shows, or showed last, and whether it is drawn.
    #[cfg(feature = "debug-probes")]
    pub fn read(&self) -> (String, bool) {
        (self.message.borrow().clone(), self.is_drawn.get())
    }
}

impl Visit {
    pub fn show_error(&self, message: String) {
        *self.error.message.borrow_mut() = message.clone();
        self.host.ask(&Ask::OpenError);
        let name = format!("{message} {RETRY}");
        self.host.ask(&Ask::NamePage { name: &name });
        self.host.ask(&Ask::FocusPage);
    }

    pub fn hide_error(&self) {
        self.error.close();
        self.host.ask(&Ask::CloseError);
    }

    /// Narrator has nothing more to say of the page.
    pub fn clear_page_name(&self) {
        self.error.message.take();
        self.host.ask(&Ask::NamePage { name: "" });
    }

    fn draw_error(&self, size: (f32, f32), scale: f32) {
        if let Err(error) = self.error.draw(size, scale) {
            self.host
                .write(&format!("ERROR Rust overlay surface: {error}"));
            self.error.close();
        }
    }
}

/// The page's place for the error (`Ask::OpenError`), of which `bale_player_resize_error` says the size.
///
/// # Safety
/// `compositor` and `container` are live objects of the window; `assets` points to the bytes of the folder of the app's files.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_player_open_error(
    player: u64,
    compositor: *mut c_void,
    container: *mut c_void,
    assets: *const u8,
    assets_length: usize,
) -> i32 {
    // SAFETY: the caller's promise.
    let (compositor, root, assets) = unsafe {
        (
            IInspectable::from_raw_borrowed(&compositor),
            IInspectable::from_raw_borrowed(&container),
            text(assets, assets_length),
        )
    };
    let (Some(compositor), Some(root), Some(assets)) = (compositor, root, assets) else {
        return E_POINTER;
    };
    let place = || Result::Ok((compositor.cast::<Compositor>()?, root.cast()?));
    let place = place().map_err(|error| error.code().0);
    let opened = place.and_then(|(compositor, root)| {
        from_host::open_error(player, &compositor, root, Path::new(assets))
    });
    opened.err().unwrap_or(OK)
}

/// The page's element for the error has a size, or another one.
#[unsafe(no_mangle)]
pub extern "C" fn bale_player_resize_error(
    player: u64,
    width: f32,
    height: f32,
    scale: f32,
) -> i32 {
    let drawn = with(player, |visit| visit.draw_error((width, height), scale));
    drawn.map_or(E_HANDLE, |()| OK)
}
