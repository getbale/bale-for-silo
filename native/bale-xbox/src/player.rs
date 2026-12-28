//! One player's place in the window: its visuals, their sizes, and what of the system it holds. Everything that happens to a film
//! is `bale_native`'s; what it asks of its place is in player_host.rs, and which players there are in players.rs.

use std::cell::{Cell, RefCell};

use bale_app::player_host::Answer;
use bale_app::program::hdmi::Hdmi;
use bale_app::program::leaves::Waiting;
use bale_app::program::player_place::{PARTS, Part, Place};
use bale_core::player_subtitles::layout::Panel;
use bale_native::program::player as visits;
use windows::UI::Composition::{ContainerVisual, SpriteVisual};
use windows::UI::ViewManagement::UISettings;
use windows_core::Result;

use crate::film_picture::FilmPicture;
use crate::log;
use crate::window::{Size, Window};

const BLACK: u32 = 0xFF00_0000;

pub struct Player {
    /// The visit's. None: it isn't open yet, or couldn't be opened.
    number: Cell<Option<u64>>,
    pub visual: ContainerVisual,
    ground: SpriteVisual,
    /// In the order of [`PARTS`].
    parts: [ContainerVisual; PARTS.len()],
    pub place: RefCell<Place>,
    pub picture: RefCell<Option<FilmPicture>>,
    /// The drawing of the controls, while it is open.
    pub layer: Cell<Option<u64>>,
    pub hdmi: RefCell<Hdmi>,
    /// The system waits for the film to be closed.
    pub waits: RefCell<Vec<Waiting>>,
    pub settings: UISettings,
    /// Something else has the screen.
    pub is_left: Cell<bool>,
}

impl Player {
    pub fn new(window: &Window) -> Result<Self> {
        let visual = window.compositor.CreateContainerVisual()?;
        // Until it fades in.
        visual.SetOpacity(0.0)?;
        let ground = ui::win::ground::plain(&window.compositor, BLACK)?;
        let places = visual.Children()?;
        places.InsertAtTop(&ground)?;
        let part = |_| window.compositor.CreateContainerVisual();
        let [film, subtitles, controls, error] = PARTS.map(part);
        let parts = [film?, subtitles?, controls?, error?];
        for part in &parts {
            places.InsertAtTop(part)?;
        }
        let player = Self {
            number: Cell::new(None),
            visual,
            ground,
            parts,
            place: RefCell::default(),
            picture: RefCell::default(),
            layer: Cell::new(None),
            // Only a debug build goes by the film.
            hdmi: RefCell::new(Hdmi::new(cfg!(feature = "debug-probes"))),
            waits: RefCell::default(),
            settings: UISettings::new()?,
            is_left: Cell::new(false),
        };
        player.part(Part::Controls).SetIsVisible(false)?;
        Ok(player)
    }

    pub fn number(&self) -> Option<u64> {
        self.number.get()
    }

    /// 0, which no visit has, before it is open.
    pub fn id(&self) -> u64 {
        self.number.get().unwrap_or_default()
    }

    pub fn opened(&self, number: u64) {
        self.number.set(Some(number));
    }

    pub fn part(&self, part: Part) -> &ContainerVisual {
        &self.parts[part as usize]
    }

    pub fn answer(&self, number: u64, answer: bool) {
        self.reply(number, Answer::Is(answer));
    }

    pub fn reply(&self, number: u64, answer: Answer) {
        // The visit may be over: then nobody waits for it.
        _ = visits::answered(self.id(), number, answer);
    }

    /// It is as large as the window.
    pub fn lay_out(&self, size: Size) {
        let sized = || {
            self.visual.SetSize(size.vector())?;
            self.ground.SetSize(size.vector())?;
            let mut parts = self.parts.iter();
            parts.try_for_each(|part| part.SetSize(size.vector()))
        };
        log::or_say("the player's place", sized());
    }

    /// The window has another size, or another scale.
    pub fn resize(&self, size: Size) {
        self.lay_out(size);
        if let Some(picture) = &*self.picture.borrow() {
            picture.lay_out(size);
        }
        let Some(number) = self.number() else {
            return;
        };
        _ = visits::resize_subtitles(number, panel(size));
        if self.place.borrow().has_controls() {
            visits::resize_controls(number, size.units, size.scale);
        }
        visits::resized(number);
        self.draw_error(size);
    }
}

/// The place for the subtitles. How large the film is, it hears elsewhere.
pub fn panel(size: Size) -> Panel {
    Panel {
        width: size.units.0.into(),
        height: size.units.1.into(),
        scale_x: size.scale.into(),
        scale_y: size.scale.into(),
        ..Panel::default()
    }
}
