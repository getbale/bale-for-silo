//! Who hears what the layer over the pages says ([`Tell`]): the app in C#, which gets it as JSON, or the program in Rust.

use std::rc::Rc;

use bale_app::overlays::host::Tell;

/// Gets [`Tell`]'s JSON.
pub type Tells = extern "C" fn(json: *const u8, length: usize);

/// The program's side. It may ask the layer in turn, and move the focus.
pub trait LayerHost {
    fn hears(&self, tell: &Tell);
}

#[derive(Clone)]
pub enum Host {
    App(Tells),
    Program(Rc<dyn LayerHost>),
}

impl Host {
    /// Nothing of the layer is borrowed now. False: it can't be said.
    pub fn hears(&self, tell: &Tell) -> bool {
        match self {
            Self::App(tells) => match serde_json::to_vec(tell) {
                Ok(json) => tells(json.as_ptr(), json.len()),
                Err(_) => return false,
            },
            Self::Program(program) => program.hears(tell),
        }
        true
    }
}
