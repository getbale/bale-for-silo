//! How the values of the layout table belong together, on every platform of the spec and on screens of other sizes.

use super::test_spec::{PLATFORMS, tokens_of};
use super::*;

fn each_platform(check: impl Fn(&str, &LayoutTokensTable)) {
    for (name, platform) in PLATFORMS {
        check(name, &compute(platform).unwrap());
    }
}

/// The first row's space ends one M gap above the edge of the screen, whichever row stands there.
#[test]
fn the_next_row_starts_at_the_edge_of_the_screen() {
    each_platform(|name, t| {
        let height = t.platform.height;
        let next = t.first_row_line + t.pinned_row_minimum_height + t.gap_medium;
        assert_eq!(next, height, "{name}");
        assert_eq!(t.landing_viewport_height, height - t.first_row_line);
        let first_section = t.info_box.buttons.bottom + t.detail_lead_gap;
        assert_eq!(first_section, t.first_row_line, "{name}");
        assert_eq!(t.detail_lead_gap, t.gap_large, "{name}");
        // A row taller than that space would push the next one off the edge.
        assert!(t.rows.tallest() <= t.pinned_row_minimum_height, "{name}");
    });
}

/// A rail begins above its pictures, by the reach of the focus ring.
#[test]
fn a_rails_pictures_stand_one_gap_under_the_line_above_them() {
    each_platform(|name, t| {
        let to_art = t.heading.line_height + t.gap_medium;
        assert_eq!(t.heading_rail_top + t.focus_reach, to_art, "{name}");
        assert_eq!(t.row_header_to_viewport + t.focus_reach, t.gap_medium);
        assert_eq!(t.season_rail_gap + t.focus_reach, t.gap_medium, "{name}");
        let episodes = t.tab_height + t.season_rail_gap + t.episode_rail_height;
        assert_eq!(episodes, t.rows.episodes, "{name}");
    });
}

#[test]
fn a_grids_third_row_starts_between_the_safe_bottom_and_the_edge() {
    each_platform(|name, t| {
        let third = t.grid_second_art_top + t.grid_row_pitch;
        assert!(
            (t.safe_bottom..=t.platform.height).contains(&third),
            "{name}"
        );
    });
}

#[test]
fn the_backdrop_reaches_from_the_scrims_first_stop_to_the_edge() {
    each_platform(|name, t| {
        assert_eq!(t.backdrop_left, t.backdrop.opaque_through_x, "{name}");
        assert_eq!(t.backdrop_left + t.backdrop_width, t.platform.width);
    });
}

#[test]
fn the_card_after_a_full_row_stands_in_the_margin() {
    each_platform(|name, t| {
        for cards in [t.poster, t.wide, t.cast] {
            let next = cards.first_left + f64::from(cards.count) * cards.pitch;
            assert!((t.safe_right..=t.platform.width).contains(&next), "{name}");
        }
    });
}

#[test]
fn xbox_rows_are_exactly_as_wide_as_the_content() {
    let t = tokens_of("xbox");
    for cards in [t.poster, t.wide, t.cast] {
        let last = cards.first_left + f64::from(cards.count - 1) * cards.pitch;
        assert_eq!(cards.first_left, t.content_left);
        assert_eq!(last + cards.width, t.content_right);
    }
}

/// A Roku at 720p draws two pixels for three units of the layout.
#[test]
fn everything_on_a_roku_is_whole_pixels_at_720p() {
    let t = tokens_of("roku");
    let mut lengths = vec![
        t.safe_left,
        t.safe_right,
        t.safe_top,
        t.safe_bottom,
        t.content_left,
        t.content_right,
        t.top_bar_bottom,
        t.first_row_line,
        t.menu_panel_left,
        t.menu_panel_bottom,
        t.gap_small,
        t.gap_medium,
        t.gap_large,
        t.button_height,
        t.tab_height,
        t.top_bar_height,
        t.logo_slot_max_height,
        t.menu_panel_width,
        t.focus_line,
        t.focus_offset,
        t.focus_reach,
        t.card_radius,
        t.poster_radius,
        t.dialog_radius,
        t.panel_radius,
        t.pill_radius,
        t.button_radius,
        t.ring_radius,
        t.poster_ring_radius,
        t.info_box.synopsis_width,
        t.backdrop_left,
        t.backdrop_width,
        t.backdrop.height,
        t.backdrop.opaque_through_x,
        t.backdrop.middle_scrim_x,
        t.backdrop.clear_from_x,
        t.backdrop.clear_through_y,
        t.backdrop.row_scrim_y,
    ];
    for text in [t.caption, t.body, t.heading, t.page_title, t.dialog_title] {
        lengths.extend([text.size, text.line_height]);
    }
    let info = t.info_box;
    for band in [
        info.logo,
        info.metadata,
        info.synopsis,
        info.details,
        info.buttons,
    ] {
        lengths.extend([band.top, band.bottom]);
    }
    for cards in [t.poster, t.wide, t.cast, t.calendar_wide] {
        // Every card is a whole number of pitches from the first.
        lengths.extend([
            cards.minimum_width,
            cards.width,
            cards.height,
            cards.pitch,
            cards.artwork_width,
            cards.artwork_left_offset,
            cards.first_left,
        ]);
    }
    for (index, length) in lengths.into_iter().enumerate() {
        assert_eq!(length % 3.0, 0.0, "{index}: {length}");
    }
}

#[test]
fn a_tab_is_a_capsule_in_a_bar_of_its_height() {
    each_platform(|name, t| {
        assert_eq!(2.0 * t.tab_radius, t.tab_height, "{name}");
        assert_eq!(t.top_bar_height, t.tab_height, "{name}");
        let margin = t.button_label_margin_bottom;
        assert_eq!(margin, snap(2.0 * t.label_box_lift, t.platform.step));
        assert!((0.0..=t.tab_height / 2.0).contains(&margin), "{name}");
    });
}

/// Letters with a tail don't count: the middle of a label is between its capitals and its small letters.
#[test]
fn a_buttons_label_has_its_optical_centre_on_the_buttons_middle() {
    each_platform(|name, t| {
        let (ascent, descent) = (
            INTER_ASCENT_EM * t.body.size,
            INTER_DESCENT_EM * t.body.size,
        );
        let middle = t.button_height / 2.0;
        // The line's box stands centred with the margin under it, and the baseline one ascent below the box's top.
        let optical_centre = |margin: f64| {
            let top = middle - (ascent + descent + margin) / 2.0;
            top + ascent - t.label_optical_centre_above_baseline
        };
        assert!((optical_centre(2.0 * t.label_box_lift) - middle).abs() < 1e-9);
        // The margin that is drawn is rounded down, so the label is at most half a step low.
        let low_by = optical_centre(t.button_label_margin_bottom) - middle;
        assert!((0.0..=t.platform.step / 2.0).contains(&low_by), "{name}");
    });
}

#[test]
fn a_dialog_and_a_menu_keep_their_text_off_their_edges() {
    each_platform(|name, t| {
        let safe_height = t.safe_bottom - t.safe_top;
        let inner = safe_height - 2.0 * t.dialog_padding;
        assert_eq!(t.dialog_inner_max_height, inner, "{name}");
        assert_eq!(t.menu_header_top_inset, t.gap_small / 2.0, "{name}");
        // A menu's row with details: two lines of text, and a small gap at least above and below them.
        let spare = t.menu_detail_row_height - t.body.line_height - t.caption.line_height;
        let gaps = 2.0 * t.gap_small..=2.0 * t.gap_medium;
        assert!(gaps.contains(&spare), "{name}: {spare}");
    });
}

#[test]
fn a_size_is_rounded_down_to_the_step() {
    for (value, expected) in [
        (-100.75, -101.0),
        (-0.5, -0.5),
        (-0.0, -0.0),
        (0.0, 0.0),
        (0.25, 0.0),
        (0.499_999_9, 0.0),
        (0.5, 0.5),
        (1.25, 1.0),
        (123.456, 123.0),
        (960.0, 960.0),
    ] {
        // As bits: -0.0 stays what it is.
        assert_eq!(
            snap(value, 0.5).to_bits(),
            f64::to_bits(expected),
            "{value}"
        );
    }
}

#[test]
fn a_screen_without_a_size_has_no_layout() {
    let with_width = |width| {
        compute(LayoutPlatform {
            width,
            ..LayoutPlatform::XBOX
        })
    };
    let with_height = |height| {
        compute(LayoutPlatform {
            height,
            ..LayoutPlatform::XBOX
        })
    };
    assert_eq!(with_width(-10.0), Err(LayoutError::InvalidWidth));
    assert_eq!(
        with_width(f64::NEG_INFINITY),
        Err(LayoutError::InvalidWidth)
    );
    assert_eq!(with_width(f64::INFINITY), Err(LayoutError::NonFinite));
    assert_eq!(with_height(0.0), Err(LayoutError::InvalidHeight));
}

/// Screens no platform of the spec has: width, height, safe side, safe top, step.
const OTHER_SCREENS: [[f64; 5]; 12] = [
    [1280.0, 720.0, 64.0, 36.0, 1.0],
    [1280.0, 720.0, 48.0, 27.0, 0.5],
    [1366.0, 768.0, 68.0, 38.0, 1.0],
    [2560.0, 1440.0, 128.0, 72.0, 1.0],
    [3840.0, 2160.0, 192.0, 108.0, 2.0],
    [3840.0, 2160.0, 160.0, 120.0, 1.0],
    [1920.0, 1200.0, 80.0, 60.0, 1.0],
    [2560.0, 1080.0, 120.0, 54.0, 0.5],
    [3440.0, 1440.0, 160.0, 72.0, 1.0],
    [640.0, 360.0, 24.0, 18.0, 0.25],
    [1000.0, 600.0, 0.0, 0.0, 0.5],
    [1600.0, 900.0, 80.0, 45.0, 1.5],
];

#[test]
fn cards_fill_the_content_of_a_screen_of_any_size() {
    for [width, height, safe_side, safe_top, step] in OTHER_SCREENS {
        let t = compute(LayoutPlatform {
            width,
            height,
            safe_side,
            safe_top,
            step,
        })
        .unwrap();
        let size = format!("{width}x{height}");
        for cards in [t.poster, t.wide, t.cast, t.calendar_wide] {
            assert!(cards.width >= cards.minimum_width, "{size}");
            // One more card of the smallest width would not fit.
            let one_more = f64::from(cards.count + 1) * (cards.minimum_width + t.gap_medium);
            assert!(one_more - t.gap_medium > t.content_width, "{size}");
            // The row is in the middle, and what is left over is less than a step for each card.
            let row = f64::from(cards.count) * cards.pitch - t.gap_medium;
            let left_over = t.content_width - row;
            assert!(
                (0.0..step * f64::from(cards.count)).contains(&left_over),
                "{size}"
            );
            let before = cards.first_left - t.content_left;
            assert!((0.0..=step).contains(&(left_over - 2.0 * before)), "{size}");
        }
        assert_eq!(t.first_row_line + t.rows.tallest(), t.safe_bottom, "{size}");
    }
}
