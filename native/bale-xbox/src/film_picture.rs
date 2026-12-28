//! Where a film shows: a visual as large as the window, which the film fills with a picture as large as the screen in pixels.

use bale_app::program::player_place::picture;
use bale_native::program::player as place;
use windows::Foundation::TypedEventHandler;
use windows::Graphics::Display::Core::HdmiDisplayInformation;
use windows::Graphics::Display::DisplayInformation;
use windows::UI::Composition::ContainerVisual;
use windows_core::Result;

use crate::window::{Size, Window, window};
use crate::{log, players, thread};

/// Dropping it takes the picture off the screen.
pub struct FilmPicture {
    /// The number of the film that it shows.
    pub film: u64,
    parent: ContainerVisual,
    pub visual: ContainerVisual,
    display: DisplayInformation,
    /// The number by which the display's event is given up.
    display_changed: Option<i64>,
    hdmi: Option<(HdmiDisplayInformation, i64)>,
}

impl FilmPicture {
    pub fn new(film: u64, window: &Window, parent: &ContainerVisual) -> Result<Self> {
        let visual = window.compositor.CreateContainerVisual()?;
        parent.Children()?.InsertAtTop(&visual)?;
        // The mode may change under the film, by Bale's own hand or the console's; then the screen has another size.
        let changed = move || {
            thread::post("the film's size", move || lay_out(film));
            Ok(())
        };
        let display = window.display.clone();
        let display_changed = display.DpiChanged(&TypedEventHandler::new(move |_, _| changed()));
        let follow_hdmi = || {
            let hdmi = HdmiDisplayInformation::GetForCurrentView()?;
            let modes = TypedEventHandler::new(move |_, _| changed());
            let changed = hdmi.DisplayModesChanged(&modes)?;
            Result::Ok((hdmi, changed))
        };
        Ok(Self {
            film,
            parent: parent.clone(),
            visual,
            display_changed: log::or_say("the film's size", display_changed),
            display,
            // Not every view has one.
            hdmi: follow_hdmi().ok(),
        })
    }

    /// Gives the size of the picture in pixels, which the film hears of as well.
    pub fn lay_out(&self, size: Size) -> (u32, u32) {
        log::or_say("the film's place", self.visual.SetSize(size.vector()));
        let (width, height) = size.units;
        let window = (width * size.scale, height * size.scale);
        let raw = |length: Result<u32>| length.unwrap_or(0);
        let screen = (
            raw(self.display.ScreenWidthInRawPixels()),
            raw(self.display.ScreenHeightInRawPixels()),
        );
        let pixels = picture(screen, window);
        place::resize_film(self.film, pixels);
        pixels
    }
}

fn lay_out(film: u64) {
    let Some(size) = window().and_then(|window| window.size()) else {
        return;
    };
    for player in players::on_screen() {
        if let Some(picture) = &*player.picture.borrow()
            && picture.film == film
        {
            picture.lay_out(size);
        }
    }
}

impl Drop for FilmPicture {
    fn drop(&mut self) {
        if let Some(changed) = self.display_changed {
            _ = self.display.RemoveDpiChanged(changed);
        }
        if let Some((hdmi, changed)) = &self.hdmi {
            _ = hdmi.RemoveDisplayModesChanged(*changed);
        }
        let gone = || {
            self.parent.Children()?.Remove(&self.visual)?;
            // The film's surfaces go now, whoever still holds the visual.
            self.visual.Children()?.RemoveAll()
        };
        log::or_say("the film's place", gone());
    }
}
