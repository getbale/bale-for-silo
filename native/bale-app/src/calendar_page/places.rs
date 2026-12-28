//! Where the Calendar's parts are, from the layout's tokens (ui-pages.md B.2 item 6), and how large its pictures are.

use std::sync::LazyLock;

use bale_core::calendar_view::STRIP_COUNT;
use bale_core::layout_tokens::{LayoutPlatform, LayoutTokensTable, compute};
use bale_core::page_calls::Widths;
use ui::calendar::PickerMetrics;
use ui::calendar_content::{DayPlaces, Places};
use ui::layout::Shade;

/// How much of its card a title's logo may take.
const LOGO_WIDTH: f64 = 0.70;
/// ui-tokens.xbox.json: what a panel over the page looks like.
const SCRIM_OPACITY: f32 = 0.40;
const SHADOW_OPACITY: f32 = 0.50;
/// The pill of the month or year the picker came from.
const PICKER_ORIGIN_OPACITY: f32 = 0.07;

static TOKENS: LazyLock<LayoutTokensTable> =
    LazyLock::new(|| compute(LayoutPlatform::XBOX).unwrap_or_default());

pub fn header() -> Places {
    let t = &*TOKENS;
    let days = STRIP_COUNT as f64;
    let strip_width = days * t.calendar_day_width + (days - 1.0) * t.gap_small;
    Places {
        line: (
            t.content_left as f32,
            t.calendar_header_top as f32,
            t.content_right as f32,
        ),
        max_button: (t.content_width / 2.0 - t.gap_medium) as f32,
        pill: t.tab_height as f32,
        strip: (
            ((t.platform.width - strip_width) / 2.0) as f32,
            t.calendar_strip_top as f32,
        ),
        day: (t.calendar_day_width as f32, t.calendar_day_height as f32),
        gap: t.gap_small as f32,
        today: (
            t.calendar_today_width as f32,
            t.calendar_today_height as f32,
            t.calendar_today_bottom as f32,
        ),
        caret: (
            t.calendar_triangle_width as f32,
            t.calendar_triangle_height as f32,
            t.calendar_triangle_offset as f32,
        ),
    }
}

pub fn day() -> DayPlaces {
    let t = &*TOKENS;
    let slots = 0..t.wide.count;
    let lefts = slots.map(|slot| (t.wide.first_left + f64::from(slot) * t.wide.pitch) as f32);
    DayPlaces {
        top: t.calendar_grid_top as f32,
        lefts: lefts.collect(),
        card: (
            t.wide.width as f32,
            t.wide.height as f32,
            t.card_radius as f32,
        ),
        pitch: t.calendar_grid_pitch as f32,
        area: (t.calendar_grid_top as f32, t.safe_bottom as f32),
        icon: t.calendar_empty_icon_size as f32,
    }
}

/// How the month picker looks, over whatever it shows.
pub struct PickerLook {
    pub metrics: PickerMetrics,
    pub left: f32,
    pub top: f32,
    pub radius: f32,
    pub divider: f32,
    pub shadow: Shade,
    pub scrim: f32,
    pub origin_opacity: f32,
}

pub fn picker() -> PickerLook {
    let t = &*TOKENS;
    PickerLook {
        metrics: PickerMetrics {
            pad: t.gap_small as f32,
            tab: t.tab_height as f32,
            weekday_line: t.caption.line_height as f32,
            day_width: t.calendar_picker_cell_width as f32,
            day_gap: t.calendar_picker_cell_gap as f32,
        },
        left: t.content_left as f32,
        top: (t.calendar_header_top + t.tab_height + t.gap_small) as f32,
        radius: t.panel_radius as f32,
        divider: (t.unit / 2.0) as f32,
        shadow: Shade {
            color: 0xFF00_0000,
            opacity: SHADOW_OPACITY,
            blur: t.floating_surface_shadow_blur as f32,
            y: t.floating_surface_shadow_offset_y as f32,
        },
        scrim: SCRIM_OPACITY,
        origin_opacity: PICKER_ORIGIN_OPACITY,
    }
}

/// The widths the cards' pictures are asked for in. `scale`: physical pixels to an epx.
pub fn widths(scale: f32) -> Widths {
    let t = &*TOKENS;
    Widths {
        backdrop: (t.backdrop_width * 2.0).ceil() as i32,
        logo: (t.wide.width * LOGO_WIDTH * f64::from(scale)).ceil() as i32,
        ..Widths::TV
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_spec::{Tokens, number_between, spec_file};

    #[test]
    fn the_header_and_the_day_match_the_approved_mock() {
        let header = header();
        assert_eq!((header.line.1, header.strip.1), (71.0, 107.0));
        assert_eq!((header.day, header.pill), ((52.0, 36.0), 28.0));
        // The strip is in the middle of the screen.
        let width = 7.0 * header.day.0 + 6.0 * header.gap;
        assert_eq!(2.0 * header.strip.0 + width, 960.0);
        let day = day();
        assert_eq!((day.top, day.area.0), (167.0, 167.0));
        assert_eq!((day.card.0, day.card.1, day.lefts.len()), (201.0, 113.0, 4));
        assert_eq!(day.lefts[0], header.line.0);
    }

    #[test]
    fn the_picker_is_as_wide_as_the_approved_mock_and_hangs_under_the_button_line() {
        let look = picker();
        let frame = look.metrics.layout(ui::calendar::PickerLevel::Days);
        assert_eq!(frame.width, 292.0);
        assert_eq!((look.left, look.top), (header().line.0, 71.0 + 28.0 + 8.0));
    }

    #[test]
    fn the_picker_looks_as_the_specs_tokens_say() {
        let tokens = Tokens::xbox();
        let look = picker();
        let frame = look.metrics.layout(ui::calendar::PickerLevel::Days);
        assert_eq!(frame.width, tokens.number("/pages/calendar/picker_width"));
        assert_eq!(look.radius, tokens.number("/tokens/radius/panel"));
        assert_eq!(look.scrim, tokens.number("/colors/scrim/menu/alpha"));
        let origin = tokens.number("/colors/calendar/picker_origin_alpha");
        assert_eq!(look.origin_opacity, origin);
        let shadow = Shade {
            color: tokens.argb("/colors/shadow/color"),
            opacity: tokens.number("/colors/shadow/alpha"),
            blur: tokens.number("/tokens/shadow/blur"),
            y: tokens.number("/tokens/shadow/offset_y"),
        };
        assert_eq!(look.shadow, shadow);
    }

    /// ui-pages.md B.2 item 6, "Card art".
    #[test]
    fn a_logos_picture_is_asked_for_in_the_width_the_spec_gives_it() {
        let pages = spec_file("ui-pages.md");
        let share = number_between(&pages, "The logo box (3, 4) is ", " % of the card's width");
        assert_eq!(LOGO_WIDTH as f32, share / 100.0);
    }

    #[test]
    fn a_logo_is_as_wide_as_its_part_of_the_card_in_pixels() {
        assert_eq!(widths(2.0).logo, 282);
        assert_eq!(widths(4.0).logo, 563);
        assert_eq!((widths(2.0).poster, widths(2.0).still), (208, 372));
    }
}
