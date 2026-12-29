//! The error with its Retry, which is there even when nothing of the controls can be drawn. The program lends the place for it,
//! and has the keys.

use std::cell::{Cell, RefCell};
use std::path::Path;

use bale_app::player_host::Ask;
use ui::win::overlay::Surface;
use windows::UI::Composition::{Compositor, ContainerVisual};
use windows_core::Result;

use super::visit::Visit;
use crate::app_log;
use crate::drawn_page::{pixels, to_host_units};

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
            app_log::failed("the player's error doesn't go", &error);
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

    /// `size`: of the place in units, each `scale` pixels. Before it is known nothing is drawn.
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

    /// Narrator has nothing more to say of the player.
    pub fn clear_page_name(&self) {
        self.error.message.take();
        self.host.ask(&Ask::NamePage { name: "" });
    }

    pub fn draw_error(&self, size: (f32, f32), scale: f32) {
        if let Err(error) = self.error.draw(size, scale) {
            self.host
                .write(&format!("ERROR Rust overlay surface: {error}"));
            self.error.close();
        }
    }
}
