//! Who hears what the layer over the pages says: the program.

use bale_app::overlays::host::Tell;

/// It may ask the layer in turn, and move the focus. Nothing of the layer is borrowed while it hears something.
pub trait LayerHost {
    fn hears(&self, tell: &Tell);
}
