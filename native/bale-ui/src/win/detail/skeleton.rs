//! The title page's placeholders ([`crate::detail_loading`]) and the one light that passes under all of them.

use windows::UI::Composition::VisualCollection;

use super::*;
use crate::detail_loading::Placeholder;

/// The page's light, made for its first placeholder: it goes on where it is when others take their place, so that a
/// page that comes before its episodes doesn't start it again.
pub(super) fn light<'a>(
    sweep: &'a mut Option<Sweep>,
    gfx: &Graphics,
    window: f32,
) -> Result<&'a Sweep> {
    Ok(match sweep {
        Some(sweep) => sweep,
        None => sweep.insert(Sweep::new(gfx, window)?),
    })
}

/// Draws `places` in `children`, which start at the window's left edge.
pub(super) fn show_placeholders(
    gfx: &Graphics,
    children: &VisualCollection,
    sweep: &Sweep,
    places: &[Placeholder],
) -> Result<()> {
    for place in places {
        let [x, y, width, height] = place.rect;
        children.InsertAtTop(&sweep.tile(gfx, (x, y), (width, height), place.radius)?)?;
    }
    Ok(())
}
