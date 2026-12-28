//! What is drawn over the film: the controls, and an error. Rust draws both; this gives them their places.

use std::cell::Cell;

use bale_app::player_host::Layer;
use bale_app::program::player_place::Part;
use bale_native::program::player as visits;
use windows::UI::Composition::ContainerVisual;
use windows_core::Result;

use crate::player::Player;
use crate::window::{Size, Window, window};
use crate::{log, players, thread};

thread_local! {
    /// The drawing of controls that is open: there is one at a time.
    static OPEN: Cell<Option<u64>> = const { Cell::new(None) };
}

/// The newest wins: the next episode's player opens before the one before is gone.
fn close_open() {
    if let Some(handle) = OPEN.take() {
        visits::close_controls(handle);
    }
}

/// A new, empty place in `part`, as large as it.
fn fill(window: &Window, part: &ContainerVisual, size: Option<Size>) -> Result<ContainerVisual> {
    let visual = window.compositor.CreateContainerVisual()?;
    if let Some(size) = size {
        visual.SetSize(size.vector())?;
    }
    part.Children()?.InsertAtTop(&visual)?;
    Ok(visual)
}

fn empty(part: &ContainerVisual) {
    let emptied = part.Children().and_then(|children| children.RemoveAll());
    log::or_say("the player's place", emptied);
}

impl Player {
    pub fn open_controls(&self) -> Layer {
        // Another player's drawing took the place of one that was open.
        self.close_controls();
        let (Some(window), Some(number)) = (window(), self.number()) else {
            return Layer::Failed;
        };
        let Some(size) = window.size() else {
            return Layer::NoRoom;
        };
        self.place.borrow_mut().controls_come();
        close_open();
        let opened = fill(&window, self.part(Part::Controls), Some(size))
            .map_err(|error| error.code().0)
            .and_then(|visual| {
                let compositor = window.compositor.clone();
                let (units, scale) = (size.units, size.scale);
                visits::open_controls(number, compositor, visual, units, scale, &window.assets)
            });
        match opened {
            Ok(handle) => {
                self.layer.set(Some(handle));
                OPEN.set(Some(handle));
                Layer::Open
            }
            Err(hr) => {
                log::write(&format!("Rust UI: Player open failed 0x{hr:08X}"));
                self.close_controls();
                Layer::Failed
            }
        }
    }

    pub fn close_controls(&self) {
        let own = self.layer.take();
        // A newer player's stays.
        if own.is_some() && own == OPEN.get() {
            close_open();
        }
        empty(self.part(Part::Controls));
    }

    /// It is there even when nothing of the controls can be drawn, and the player has the keys for it.
    pub fn open_error(&self) {
        self.close_error();
        let (Some(window), Some(number)) = (window(), self.number()) else {
            return;
        };
        let opened = fill(&window, self.part(Part::Error), window.size())
            .map_err(|error| error.code().0)
            .and_then(|visual| {
                visits::open_error(number, &window.compositor, visual, &window.assets)
            });
        if let Err(hr) = opened {
            log::failed_with("the player's error", hr);
        }
        self.place.borrow_mut().error_comes();
        // Once the player has said what is in it.
        thread::post("the player's error", move || {
            if let (Some(player), Some(window)) = (players::with_number(number), self::window())
                && let Some(size) = window.size()
            {
                player.draw_error(size);
            }
        });
    }

    pub fn close_error(&self) {
        self.place.borrow_mut().error_goes();
        empty(self.part(Part::Error));
    }

    pub fn draw_error(&self, size: Size) {
        let due = (self.place.borrow_mut()).error_size((size.units, size.scale));
        if let (Some((units, scale)), Some(number)) = (due, self.number())
            && let Err(hr) = visits::resize_error(number, units, scale)
        {
            log::failed_with("the player's error: size", hr);
        }
    }
}
