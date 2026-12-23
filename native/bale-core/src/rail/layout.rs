//! `RailSlotLayout`: symmetric slot-grid sizing and whole-slot horizontal scrolling for TV card rails. All
//! `visible_slots` resting cards plus their focus lift stay inside the title-safe lines (owner 2026-12-01), and a
//! rail advances by whole pitches so start and end positions sit on the same grid.

use super::{clamp_i64, net_max};

pub const XBOX_CANVAS_WIDTH: f64 = 960.0;
pub const XBOX_SAFE_INSET: f64 = 48.0;
pub const POSTER_ASPECT_RATIO: f64 = 1.5;
pub const DEFAULT_FOCUS_SCALE: f64 = 1.05;
pub const PIXEL_SCALE_AT_1080P: i32 = 2;
/// Layout rounding: scroll offsets and extents this close (epx) are the same position.
pub const OFFSET_TOLERANCE: f64 = 1.0;

/// One rail's slot grid, field for field the C# record (and `#[repr(C)]` for the ABI).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SlotLayout {
    pub canvas_width: f64,
    pub safe_inset: f64,
    pub visible_slots: i32,
    pub gap: f64,
    pub min_breathing: f64,
    pub card_width: f64,
    pub card_height: f64,
    pub breathing: f64,
}

/// Every derived value of a layout at once (one ABI call for C#'s computed properties).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SlotMetrics {
    pub safe_width: f64,
    pub frame_width: f64,
    pub side_inset: f64,
    pub trailing_inset: f64,
    pub frame_start: f64,
    pub frame_end: f64,
    pub pitch: f64,
    pub poster_pixel_width: i32,
    pub poster_pixel_height: i32,
}

/// The argument `measure` rejected, named as in C# (`ArgumentOutOfRangeException.ParamName`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MeasureError {
    VisibleSlots,
    Gap,
    MinBreathing,
    HeightOverWidth,
    CanvasWidth,
    SafeInset,
    /// Slots, gap and breathing do not fit inside the safe width (C# names `visibleSlots`).
    DoesNotFit,
}

/// Floor to the nearest 0.5 epx so every edge lands on a whole physical pixel at 1080p (2x).
pub fn floor_to_half(value: f64) -> f64 {
    (value * 2.0).floor() / 2.0
}

/// Round (half away from zero) to the nearest 0.5 epx.
pub fn round_to_half(value: f64) -> f64 {
    (value * 2.0).round() / 2.0
}

/// .NET's `(int)` of a double: saturating, NaN to 0 (.NET 9 and later), which is Rust's `as`.
fn to_int(value: f64) -> i64 {
    i64::from(value as i32)
}

impl SlotLayout {
    pub fn measure(
        visible_slots: i32,
        gap: f64,
        min_breathing: f64,
        height_over_width: f64,
        canvas_width: f64,
        safe_inset: f64,
    ) -> Result<Self, MeasureError> {
        if visible_slots <= 0 {
            return Err(MeasureError::VisibleSlots);
        }
        if gap < 0.0 {
            return Err(MeasureError::Gap);
        }
        if min_breathing < 0.0 {
            return Err(MeasureError::MinBreathing);
        }
        if height_over_width <= 0.0 {
            return Err(MeasureError::HeightOverWidth);
        }
        if canvas_width <= 0.0 {
            return Err(MeasureError::CanvasWidth);
        }
        if safe_inset < 0.0 || 2.0 * safe_inset >= canvas_width {
            return Err(MeasureError::SafeInset);
        }
        let slots = f64::from(visible_slots);
        let safe_width = canvas_width - 2.0 * safe_inset;
        let raw_width = (safe_width - 2.0 * min_breathing - (slots - 1.0) * gap) / slots;
        let card_width = floor_to_half(raw_width);
        // As in C#, a NaN width passes this check.
        if card_width <= 0.0 {
            return Err(MeasureError::DoesNotFit);
        }
        let card_height = round_to_half(card_width * height_over_width);
        let frame_width = slots * card_width + (slots - 1.0) * gap;
        let breathing = (safe_width - frame_width) / 2.0;
        Ok(Self {
            canvas_width,
            safe_inset,
            visible_slots,
            gap,
            min_breathing,
            card_width,
            card_height,
            breathing,
        })
    }

    /// Calendar day shelf on Xbox: 6 slots, 20 epx gap, 10 epx breathing.
    pub fn calendar() -> Self {
        Self::xbox(6, POSTER_ASPECT_RATIO)
    }

    /// Home and library landing poster shelves.
    pub fn home_poster() -> Self {
        Self::xbox(8, POSTER_ASPECT_RATIO)
    }

    /// Home and library landing thumbnail shelves (360x200 aspect).
    pub fn home_landscape() -> Self {
        Self::xbox(4, 200.0 / 360.0)
    }

    fn xbox(slots: i32, height_over_width: f64) -> Self {
        Self::measure(
            slots,
            20.0,
            10.0,
            height_over_width,
            XBOX_CANVAS_WIDTH,
            XBOX_SAFE_INSET,
        )
        .expect("Xbox presets fit")
    }

    pub fn safe_width(&self) -> f64 {
        self.canvas_width - 2.0 * self.safe_inset
    }

    pub fn frame_width(&self) -> f64 {
        f64::from(self.visible_slots) * self.card_width
            + f64::from(self.visible_slots - 1) * self.gap
    }

    pub fn side_inset(&self) -> f64 {
        self.safe_inset + self.breathing
    }

    /// Right padding after the last card's trailing gap, so the scrollable width is (count − slots) × pitch exactly.
    pub fn trailing_inset(&self) -> f64 {
        net_max(0.0, self.canvas_width - self.frame_end() - self.gap)
    }

    pub fn frame_start(&self) -> f64 {
        self.side_inset()
    }

    pub fn frame_end(&self) -> f64 {
        self.side_inset() + self.frame_width()
    }

    pub fn pitch(&self) -> f64 {
        self.card_width + self.gap
    }

    pub fn poster_pixel_width(&self) -> i32 {
        (self.card_width * f64::from(PIXEL_SCALE_AT_1080P)).ceil() as i32
    }

    pub fn poster_pixel_height(&self) -> i32 {
        (self.card_height * f64::from(PIXEL_SCALE_AT_1080P)).ceil() as i32
    }

    pub fn metrics(&self) -> SlotMetrics {
        SlotMetrics {
            safe_width: self.safe_width(),
            frame_width: self.frame_width(),
            side_inset: self.side_inset(),
            trailing_inset: self.trailing_inset(),
            frame_start: self.frame_start(),
            frame_end: self.frame_end(),
            pitch: self.pitch(),
            poster_pixel_width: self.poster_pixel_width(),
            poster_pixel_height: self.poster_pixel_height(),
        }
    }

    pub fn focused_start(&self, focus_scale: f64, ring_outset: f64) -> f64 {
        self.frame_start() - self.card_width * (focus_scale - 1.0) / 2.0 - ring_outset * focus_scale
    }

    pub fn focused_end(&self, focus_scale: f64, ring_outset: f64) -> f64 {
        self.frame_end() + self.card_width * (focus_scale - 1.0) / 2.0 + ring_outset * focus_scale
    }

    pub fn fits_within_safe_lines(&self, focus_scale: f64, ring_outset: f64) -> bool {
        self.focused_start(focus_scale, ring_outset) >= self.safe_inset
            && self.focused_end(focus_scale, ring_outset) <= self.canvas_width - self.safe_inset
    }

    /// The last first-slot index: whole pitches past the visible slots, 0 for a row that fits them.
    pub fn max_first_slot(&self, item_count: i32) -> i64 {
        (i64::from(item_count) - i64::from(self.visible_slots)).max(0)
    }

    /// Snap a saved offset to the nearest pitch within the row's extent.
    pub fn snap_offset(&self, item_count: i32, offset: f64) -> f64 {
        self.first_slot(item_count, offset) as f64 * self.pitch()
    }

    /// The row's end offset.
    pub fn max_offset(&self, item_count: i32) -> f64 {
        self.max_first_slot(item_count) as f64 * self.pitch()
    }

    /// Side inset + a pitch per item (each carries its trailing gap) + the trailing inset. Minus the canvas width it
    /// is `max_offset`, where the last card ends on the frame's end.
    pub fn extent_width(&self, item_count: i32) -> f64 {
        self.side_inset() + f64::from(item_count) * self.pitch() + self.trailing_inset()
    }

    /// Home's return: the saved whole-slot offset, kept while the remembered item (`item_index`, −1 for none) shows
    /// there, else the nearest offset that shows it. `None` while the row cannot hold the offset yet (too few items,
    /// or a `scrollable_width` short of the target), unless `force`.
    pub fn restore_offset(
        &self,
        saved_offset: f64,
        item_index: i32,
        item_count: i32,
        scrollable_width: f64,
        force: bool,
    ) -> Option<f64> {
        let saved = net_max(0.0, (saved_offset / self.pitch()).round()) * self.pitch();
        if !force && saved > self.max_offset(item_count) {
            return None;
        }
        let target = if item_index >= 0 && item_index < item_count {
            self.scroll_offset(item_index, item_count, saved)
        } else {
            self.snap_offset(item_count, saved)
        };
        (force || target <= scrollable_width + OFFSET_TOLERANCE).then_some(target)
    }

    /// The first visible slot for an offset, on the row's whole-slot range.
    pub fn first_slot(&self, item_count: i32, offset: f64) -> i64 {
        clamp_i64(
            to_int((offset / self.pitch()).round()),
            0,
            self.max_first_slot(item_count),
        )
    }

    /// Whole-slot offset for focusing `item_index`: walking across the visible slots does not scroll; leaving the
    /// first or last slot advances one pitch. Rows of at most `visible_slots` items, and index 0, stay at 0.
    pub fn scroll_offset(&self, item_index: i32, item_count: i32, current_offset: f64) -> f64 {
        if item_count <= self.visible_slots || item_index <= 0 {
            return 0.0;
        }
        let index = clamp_i64(i64::from(item_index), 0, i64::from(item_count) - 1);
        let slots = i64::from(self.visible_slots);
        let first = self.first_slot(item_count, current_offset);
        let target = if index < first {
            index
        } else if index >= first + slots {
            index - slots + 1
        } else {
            first
        };
        clamp_i64(target, 0, self.max_first_slot(item_count)) as f64 * self.pitch()
    }

    /// The offset that shows `index` in `slot` (0 … slots − 1, clamped), on the row's whole-slot range: §6.7 rule 4,
    /// `FocusMemory.ResolveRail`'s offset. Returns the slot it ends up in and the offset.
    pub fn offset_for_slot(&self, index: i32, slot: i32, item_count: i32) -> (i32, f64) {
        let slot = slot.min(self.visible_slots - 1);
        let first = clamp_i64(
            i64::from(index) - i64::from(slot),
            0,
            self.max_first_slot(item_count),
        );
        (
            (i64::from(index) - first) as i32,
            first as f64 * self.pitch(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xbox_presets_match_the_slot_rule() {
        let poster = SlotLayout::home_poster();
        assert_eq!((poster.card_width, poster.card_height), (88.0, 132.0));
        assert_eq!(poster.pitch(), 108.0);
        assert_eq!(poster.side_inset(), 58.0);
        assert_eq!(poster.trailing_inset(), 38.0);
        let calendar = SlotLayout::calendar();
        assert_eq!((calendar.card_width, calendar.card_height), (124.0, 186.0));
        assert!(SlotLayout::home_landscape().fits_within_safe_lines(DEFAULT_FOCUS_SCALE, 0.0));
    }

    #[test]
    fn a_21_item_poster_row_ends_on_the_grid() {
        let poster = SlotLayout::home_poster();
        assert_eq!(poster.extent_width(21), 2364.0);
        assert_eq!(poster.max_offset(21), 1404.0);
        assert_eq!(
            poster.extent_width(21) - poster.canvas_width,
            poster.max_offset(21)
        );
    }

    #[test]
    fn scrolling_moves_one_slot_at_the_edges() {
        let poster = SlotLayout::home_poster();
        assert_eq!(poster.scroll_offset(7, 21, 0.0), 0.0);
        assert_eq!(poster.scroll_offset(8, 21, 0.0), 108.0);
        assert_eq!(poster.scroll_offset(3, 21, 216.0), 216.0);
        assert_eq!(poster.scroll_offset(1, 21, 216.0), 108.0);
        assert_eq!(poster.scroll_offset(0, 21, 216.0), 0.0);
        assert_eq!(poster.scroll_offset(5, 8, 500.0), 0.0);
    }

    #[test]
    fn restore_waits_for_the_extent_unless_forced() {
        let poster = SlotLayout::home_poster();
        assert_eq!(
            poster.restore_offset(1404.0, 20, 21, 1404.0, false),
            Some(1404.0)
        );
        assert_eq!(poster.restore_offset(1404.0, 20, 21, 1300.0, false), None);
        assert_eq!(poster.restore_offset(1404.0, 20, 15, 0.0, false), None);
        assert_eq!(poster.restore_offset(1404.0, 2, 15, 0.0, true), Some(216.0));
        assert_eq!(
            poster.restore_offset(f64::NAN, -1, 21, 0.0, true),
            Some(0.0)
        );
    }

    #[test]
    fn measure_rejects_what_csharp_rejects() {
        assert_eq!(
            SlotLayout::measure(0, 20.0, 10.0, 1.5, 960.0, 48.0),
            Err(MeasureError::VisibleSlots)
        );
        assert_eq!(
            SlotLayout::measure(50, 20.0, 10.0, 1.5, 960.0, 48.0),
            Err(MeasureError::DoesNotFit)
        );
        assert_eq!(
            SlotLayout::measure(4, 20.0, 10.0, 1.5, 960.0, 480.0),
            Err(MeasureError::SafeInset)
        );
    }

    #[test]
    fn dotnet_max_keeps_nan_and_positive_zero() {
        assert!(net_max(0.0, f64::NAN).is_nan());
        assert!(net_max(-0.0, 0.0).is_sign_positive());
        assert!(net_max(0.0, -0.0).is_sign_positive());
    }
}
