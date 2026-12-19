//! Which cards load their art (ui-spec §B.5 "Decoded artwork in menus"): `ArtworkWindow`.

use super::clamp_i64;
use super::layout::SlotLayout;

/// Cards `[start, end)` of a rail.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct ArtworkWindow {
    pub start: i32,
    pub end: i32,
}

impl ArtworkWindow {
    pub fn len(&self) -> i32 {
        (self.end - self.start).max(0)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn contains(&self, index: i32) -> bool {
        index >= self.start && index < self.end
    }

    /// Cards intersecting a horizontal viewport, plus one slot ahead of its trailing edge.
    pub fn for_rail(layout: &SlotLayout, count: i32, offset: f64, viewport_width: f64) -> Self {
        if count <= 0 || viewport_width <= 0.0 {
            return Self::default();
        }
        let left = super::net_max(0.0, offset) - layout.side_inset();
        let pitch = layout.pitch();
        let start = clamp_i64(
            i64::from((((left - layout.card_width) / pitch).floor() as i32).wrapping_add(1)),
            0,
            i64::from(count),
        );
        let end = clamp_i64(
            i64::from((((left + viewport_width) / pitch).ceil() as i32).wrapping_add(1)),
            start,
            i64::from(count),
        );
        Self {
            start: start as i32,
            end: end as i32,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_cover_edges_and_one_ahead() {
        let layout = SlotLayout::home_landscape();
        let w = |count, offset, viewport| ArtworkWindow::for_rail(&layout, count, offset, viewport);
        assert_eq!(w(20, 0.0, 960.0), ArtworkWindow { start: 0, end: 6 });
        let pitch = layout.pitch();
        assert_eq!(
            w(20, 3.0 * pitch, 960.0),
            ArtworkWindow { start: 2, end: 9 }
        );
        assert_eq!(
            w(20, layout.max_offset(20), 960.0),
            ArtworkWindow { start: 15, end: 20 }
        );
        assert_eq!(w(20, 0.0, 0.0), ArtworkWindow::default());
    }
}
