//! The accent's gradient behind the pages. All pages show one picture of it, so moving between them shows it at once; it is
//! there as long as a page that has it can be seen. Until it is drawn, and without it, there is the plain page colour.

use bale_app::window::gradient::{CENTRE, CLEAR_AT, RADII, centre_color, picture_size};
use bale_gradient::{Stop, render_radial};
use ui::layout::color;
use ui::log;
use ui::win::ground::GroundPicture;

use super::{is_failure, later, with};

/// What a picture is of.
#[derive(Clone, Copy, PartialEq)]
struct Recipe {
    /// The viewer's accent backdrop, as ARGB.
    backdrop: u32,
    size: (u32, u32),
}

#[derive(Default)]
pub struct Gradient {
    /// None before the host has said it.
    pub backdrop: Option<u32>,
    /// The app is in the background, and nothing is drawn.
    pub is_away: bool,
    /// What the picture is of, or the one that is being made.
    recipe: Option<Recipe>,
    picture: Option<GroundPicture>,
}

#[cfg(feature = "debug-probes")]
impl Gradient {
    pub fn is_drawn(&self) -> bool {
        self.picture.is_some()
    }
}

/// Every page that has the gradient behind it gets the picture that counts now, which is made if need be. When there is no such
/// page, it is given back.
pub fn show() {
    let recipe = with(|window| {
        let gradient = &mut window.gradient;
        let pages = window.stage.all_pages();
        let has_page = pages.iter().any(|page| page.gradient().is_some());
        let wanted = gradient.backdrop.filter(|_| has_page && !gradient.is_away);
        let recipe = wanted.map(|backdrop| Recipe {
            backdrop,
            size: picture_size((window.size.width, window.size.height), window.size.scale),
        });
        if recipe.is_none() {
            gradient.recipe = None;
            gradient.picture = None;
            for visual in pages.iter().filter_map(|page| page.gradient()) {
                is_failure("no gradient", visual.SetBrush(None));
            }
            return None;
        }
        if gradient.recipe != recipe {
            gradient.recipe = recipe;
            return recipe;
        }
        if let Some(picture) = &gradient.picture {
            for visual in pages.iter().filter_map(|page| page.gradient()) {
                is_failure("gradient", picture.show_in(visual));
            }
        }
        None
    });
    if let Some(recipe) = recipe.flatten() {
        make(recipe);
    }
}

fn make(recipe: Recipe) {
    let Some(ui) = with(|window| window.ui.clone()) else {
        return;
    };
    let run = move || {
        let pixels = pixels(recipe);
        ui.post(move || _ = super::guarded("gradient", || came(recipe, pixels)));
    };
    let thread = std::thread::Builder::new().name("bale-gradient".into());
    if let Err(error) = thread.spawn(run) {
        log::write(&format!("no gradient: {error}"));
        later(false, "gradient", || {
            with(|window| window.gradient.recipe = None);
        });
    }
}

fn pixels(Recipe { backdrop, size }: Recipe) -> Vec<u8> {
    let stop = |offset, argb: u32| {
        let [b, g, r, a] = argb.to_le_bytes().map(f32::from);
        Stop {
            offset,
            bgra: [b, g, r, a],
        }
    };
    let stops = [
        stop(0.0, centre_color(backdrop)),
        stop(CLEAR_AT, color::PAGE),
    ];
    let mut pixels = vec![0; (size.0 * size.1 * 4) as usize];
    render_radial(size, CENTRE, RADII, &stops, &mut pixels);
    pixels
}

fn came(recipe: Recipe, pixels: Vec<u8>) {
    let made = with(|window| {
        // Another accent or another size counts by now, or none.
        if window.gradient.recipe != Some(recipe) {
            return;
        }
        let fonts = window.assets.join("Fonts");
        match GroundPicture::new(&window.compositor, &fonts, recipe.size, pixels) {
            Ok(picture) => window.gradient.picture = Some(picture),
            Err(error) => {
                log::write(&format!("no gradient: {error}"));
                window.gradient.recipe = None;
            }
        }
    });
    if made.is_some() && with(|window| window.gradient.picture.is_some()) == Some(true) {
        show();
    }
}
