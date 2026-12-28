//! Every value of the layout table against the UI spec's resolved tokens, on every platform of the spec.

use serde_json::Value;

use super::test_spec::{PLATFORMS, number, numbers, spec};
use super::*;

/// Where a value of the table stands in the resolved tokens (a JSON pointer), and the value.
type Expected = Vec<(String, f64)>;

fn text(expected: &mut Expected, path: &str, text: LayoutText) {
    expected.push((format!("{path}/size"), text.size));
    expected.push((format!("{path}/line"), text.line_height));
}

fn band(expected: &mut Expected, path: &str, band: LayoutBand) {
    expected.push((format!("{path}/top"), band.top));
    expected.push((format!("{path}/bottom"), band.bottom));
}

fn slots(expected: &mut Expected, kind: &str, slots: CardSlots) {
    let CardSlots {
        minimum_width,
        width,
        height,
        pitch,
        artwork_width,
        artwork_left_offset,
        first_left,
        count,
        _pad: _,
    } = slots;
    let path = format!("/derived/slots/{kind}");
    let art_height = format!("/derived/art/{kind}_height");
    // A cast photo is a circle in a poster's slot; every other picture is as wide as its slot.
    if kind == "cast" {
        expected.push((art_height.clone(), artwork_width));
        expected.push(("/derived/art/cast_left_offset".into(), artwork_left_offset));
    } else {
        expected.push((format!("{path}/width"), artwork_width));
        assert_eq!(artwork_left_offset, 0.0, "{kind}");
    }
    expected.push((art_height, height));
    for (member, value) in [
        ("minimum_width", minimum_width),
        ("width", width),
        ("pitch", pitch),
        ("count", count.into()),
        ("left_positions/0", first_left),
    ] {
        expected.push((format!("{path}/{member}"), value));
    }
}

fn backdrop(expected: &mut Expected, backdrop: BackdropLayout) {
    let BackdropLayout {
        height,
        opaque_through_x,
        middle_scrim_x,
        clear_from_x,
        clear_through_y,
        row_scrim_y,
    } = backdrop;
    for (member, value) in [
        ("height", height),
        ("left", opaque_through_x),
        ("middle_scrim_x", middle_scrim_x),
        ("clear_from_x", clear_from_x),
        ("clear_through_y", clear_through_y),
        ("row_scrim_y", row_scrim_y),
    ] {
        expected.push((format!("/pages/backdrop/{member}"), value));
    }
}

fn info_box(expected: &mut Expected, info: InfoBoxLayout) {
    let InfoBoxLayout {
        logo,
        metadata,
        synopsis,
        details,
        buttons,
        synopsis_width,
    } = info;
    band(expected, "/pages/info/logo", logo);
    band(expected, "/pages/info/metadata", metadata);
    band(expected, "/pages/info/synopsis", synopsis);
    band(expected, "/pages/info/details", details);
    band(expected, "/pages/info/buttons", buttons);
    expected.push(("/pages/info/synopsis_width".into(), synopsis_width));
}

/// Each member of the table with its place in the spec. The pattern names every member, so a new one does not compile
/// until it has a place here, or a reason why the resolved tokens don't have it.
fn table_in_the_spec(table: LayoutTokensTable) -> Expected {
    let LayoutTokensTable {
        platform,
        unit,
        // Drawn from formulas of the spec's render scripts: `formula_tests`.
        loading_mark_zone: _,
        loading_mark_inline: _,
        loading_mark_zone_outline: _,
        loading_mark_inline_outline: _,
        player_start_bar_height: _,
        player_start_blur: _,
        player_start_logo_height: _,
        app_start_bar_width: _,
        app_start_bar_height: _,
        app_start_wordmark_offset: _,
        app_start_bar_offset: _,
        safe_left,
        safe_right,
        safe_top,
        safe_bottom,
        content_left,
        content_right,
        content_width,
        gap_small,
        gap_medium,
        gap_large,
        caption,
        body,
        heading,
        page_title,
        dialog_title,
        button_height,
        menu_row_height,
        menu_detail_row_height,
        tab_height,
        pill_height,
        top_bar_height,
        top_bar_icon_size,
        top_bar_label_gap,
        top_bar_label_end_padding,
        top_bar_mark_height,
        top_bar_cursor,
        top_bar_wordmark_shadow_blur,
        top_bar_bottom,
        logo_slot_max_height,
        focus_line,
        focus_offset,
        focus_reach,
        card_radius,
        poster_radius,
        dialog_width,
        dialog_padding,
        dialog_inner_width,
        // The rendered dialog does not scroll: `rule_tests`.
        dialog_inner_max_height: _,
        dialog_radius,
        panel_radius,
        floating_surface_shadow_offset_y,
        floating_surface_shadow_blur,
        pill_radius,
        tab_radius,
        button_radius,
        ring_radius,
        poster_ring_radius,
        menu_panel_width,
        menu_panel_padding,
        menu_panel_inner_width,
        menu_header_height,
        // Half the S gap above a panel's title: `rule_tests`.
        menu_header_top_inset: _,
        menu_panel_left,
        menu_panel_bottom,
        poster,
        wide,
        cast,
        calendar_wide,
        calendar_row_height,
        rows,
        first_row_line,
        info_box: info,
        info_box_top_fade,
        backdrop: picture,
        logo_max_width,
        backdrop_left,
        backdrop_width,
        progress_height,
        progress_inset,
        label_optical_centre_above_baseline,
        label_box_lift,
        button_label_margin_bottom,
        button_icon_size,
        watch_badge_size,
        watch_check_size,
        button_gap,
        // A rail's viewport begins above its pictures, with room for the focus ring; the spec places the pictures:
        // `rule_tests`.
        season_rail_gap: _,
        heading_rail_top: _,
        detail_lead_gap,
        episode_rail_height: _,
        row_header_to_viewport: _,
        calendar_header_top,
        calendar_strip_top,
        calendar_grid_top,
        calendar_grid_pitch,
        calendar_day_width,
        calendar_day_height,
        calendar_today_width,
        calendar_today_height,
        calendar_today_bottom,
        calendar_empty_icon_size,
        calendar_picker_cell_width,
        calendar_picker_cell_gap,
        calendar_picker_width,
        // The spec's drawing makes the triangle from its own shape; Bale draws it from an icon.
        calendar_triangle_width: _,
        calendar_triangle_height: _,
        calendar_triangle_offset: _,
        // Said in ui-pages.md: `formula_tests`.
        calendar_logo_shadow_blur: _,
        grid_title_line,
        grid_first_art_top,
        grid_top_fade,
        grid_second_art_top,
        grid_row_pitch,
        grid_row_gap,
        // Formulas of ui-layout-pages.py: `formula_tests`.
        person_filter_top: _,
        person_first_art_top: _,
        empty_message_height,
        empty_centre_x,
        empty_centre_y,
        search_header_top,
        search_field_width,
        // Formulas of ui-layout-pages.py: `formula_tests`.
        settings_choice_panel_width: _,
        settings_category_width: _,
        settings_description_height: _,
        settings_subtitle_preview_height: _,
        // The first row's share of the screen: `rule_tests`.
        landing_viewport_height: _,
        pinned_row_minimum_height: _,
        az_column_width,
        az_column_left,
        az_column_band,
        az_scrim_start,
        az_chip_radius,
        az_highlight_text,
        az_adjacent_text,
        az_near_text,
        az_rest_text,
    } = table;

    let mut expected: Expected = [
        ("/platform/canvas/0", platform.width),
        ("/platform/canvas/1", platform.height),
        ("/platform/safe/0", platform.safe_side),
        ("/platform/safe/1", platform.safe_top),
        ("/platform/step", platform.step),
        ("/unit", unit),
        ("/derived/safe_left", safe_left),
        ("/derived/safe_right", safe_right),
        ("/derived/safe_top", safe_top),
        ("/derived/safe_bottom", safe_bottom),
        ("/derived/content_left", content_left),
        ("/derived/content_right", content_right),
        ("/derived/content_width", content_width),
        ("/tokens/gap/S", gap_small),
        ("/tokens/gap/M", gap_medium),
        ("/tokens/gap/L", gap_large),
        ("/tokens/button_height", button_height),
        ("/tokens/menu_row_height", menu_row_height),
        ("/tokens/menu_detail_row_height", menu_detail_row_height),
        ("/tokens/tab_height", tab_height),
        ("/tokens/pill_height", pill_height),
        ("/tokens/top_bar_height", top_bar_height),
        ("/tokens/top_bar_icon_size", top_bar_icon_size),
        ("/tokens/top_bar_label_gap", top_bar_label_gap),
        (
            "/tokens/top_bar_label_end_padding",
            top_bar_label_end_padding,
        ),
        ("/tokens/top_bar_mark_height", top_bar_mark_height),
        ("/tokens/top_bar_cursor", top_bar_cursor),
        (
            "/tokens/top_bar_wordmark_shadow_blur",
            top_bar_wordmark_shadow_blur,
        ),
        ("/derived/top_bar_bottom", top_bar_bottom),
        ("/tokens/logo_slot_max_height", logo_slot_max_height),
        ("/tokens/focus/line", focus_line),
        ("/tokens/focus/offset", focus_offset),
        ("/derived/focus_reach", focus_reach),
        ("/tokens/radius/card", card_radius),
        ("/tokens/radius/poster", poster_radius),
        ("/pages/dialog/width", dialog_width),
        ("/pages/dialog/padding", dialog_padding),
        ("/pages/dialog/inner_width", dialog_inner_width),
        ("/tokens/radius/dialog", dialog_radius),
        ("/tokens/radius/panel", panel_radius),
        ("/tokens/shadow/offset_y", floating_surface_shadow_offset_y),
        ("/tokens/shadow/blur", floating_surface_shadow_blur),
        ("/derived/pill_radius", pill_radius),
        ("/derived/tab_radius", tab_radius),
        ("/derived/button_radius", button_radius),
        ("/derived/ring_radius", ring_radius),
        ("/derived/poster_ring_radius", poster_ring_radius),
        ("/pages/menu/width", menu_panel_width),
        ("/pages/menu/padding", menu_panel_padding),
        ("/pages/menu/inner_width", menu_panel_inner_width),
        ("/pages/menu/header_height", menu_header_height),
        ("/pages/menu/left", menu_panel_left),
        ("/pages/menu/bottom", menu_panel_bottom),
        ("/derived/rows/calendar", calendar_row_height),
        ("/derived/rows/poster", rows.poster),
        ("/derived/rows/wide", rows.wide),
        ("/derived/rows/episodes", rows.episodes),
        ("/derived/rows/cast", rows.cast),
        ("/derived/rows/tallest", rows.tallest()),
        ("/derived/first_row_line", first_row_line),
        ("/derived/top_bar_bottom", info_box_top_fade.top),
        ("/pages/info/logo/top", info_box_top_fade.bottom),
        ("/pages/info/logo_max_width", logo_max_width),
        ("/pages/backdrop/left", backdrop_left),
        ("/pages/backdrop/width", backdrop_width),
        ("/tokens/card_progress_height", progress_height),
        ("/pages/card_progress/inset", progress_inset),
        (
            "/derived/label/optical_centre_above_baseline",
            label_optical_centre_above_baseline,
        ),
        ("/derived/label/box_lift", label_box_lift),
        ("/derived/label/margin_bottom", button_label_margin_bottom),
        ("/tokens/button_icon_size", button_icon_size),
        ("/tokens/watch_badge_size", watch_badge_size),
        ("/pages/card_progress/check_size", watch_check_size),
        ("/tokens/gap/S", button_gap),
        ("/tokens/gap/L", detail_lead_gap),
        ("/pages/calendar/header_top", calendar_header_top),
        ("/pages/calendar/strip_top", calendar_strip_top),
        ("/pages/calendar/grid_top", calendar_grid_top),
        ("/pages/calendar/grid_pitch", calendar_grid_pitch),
        ("/tokens/calendar_day_width", calendar_day_width),
        ("/tokens/calendar_day_height", calendar_day_height),
        ("/tokens/calendar_today_width", calendar_today_width),
        ("/tokens/calendar_today_height", calendar_today_height),
        ("/tokens/calendar_today_bottom", calendar_today_bottom),
        ("/tokens/calendar_empty_icon_size", calendar_empty_icon_size),
        (
            "/tokens/calendar_picker_cell_width",
            calendar_picker_cell_width,
        ),
        ("/tokens/calendar_picker_cell_gap", calendar_picker_cell_gap),
        ("/pages/calendar/picker_width", calendar_picker_width),
        ("/pages/grid/first_art_top", grid_first_art_top),
        ("/pages/grid/second_art_top", grid_second_art_top),
        ("/pages/grid/pitch", grid_row_pitch),
        ("/pages/grid/row_gap", grid_row_gap),
        ("/pages/empty/height", empty_message_height),
        ("/pages/empty/centre_x", empty_centre_x),
        ("/pages/empty/centre_y", empty_centre_y),
        ("/pages/search/header_top", search_header_top),
        ("/pages/search/field_width", search_field_width),
        ("/tokens/az_width", az_column_width),
        ("/pages/az_column/left", az_column_left),
        ("/pages/az_column/scrim_start", az_scrim_start),
        ("/tokens/az_chip_radius", az_chip_radius),
    ]
    .map(|(path, value)| (path.to_owned(), value))
    .into();
    text(&mut expected, "/tokens/text/caption", caption);
    text(&mut expected, "/tokens/text/body", body);
    text(&mut expected, "/tokens/text/heading", heading);
    text(&mut expected, "/tokens/text/page_title", page_title);
    text(&mut expected, "/tokens/text/dialog_title", dialog_title);
    text(
        &mut expected,
        "/tokens/az_highlight_text",
        az_highlight_text,
    );
    text(&mut expected, "/tokens/az_adjacent_text", az_adjacent_text);
    text(&mut expected, "/tokens/az_near_text", az_near_text);
    text(&mut expected, "/tokens/az_rest_text", az_rest_text);
    slots(&mut expected, "poster", poster);
    slots(&mut expected, "wide", wide);
    slots(&mut expected, "cast", cast);
    slots(&mut expected, "calendar_wide", calendar_wide);
    band(&mut expected, "/pages/grid/title", grid_title_line);
    band(&mut expected, "/pages/grid/top_fade", grid_top_fade);
    band(&mut expected, "/pages/az_column/band", az_column_band);
    info_box(&mut expected, info);
    backdrop(&mut expected, picture);
    expected
}

#[test]
fn an_empty_pages_message_starts_where_the_spec_has_it() {
    for (name, platform) in PLATFORMS {
        let tokens = compute(platform).unwrap();
        let top = tokens.empty_centre_y - tokens.empty_message_height / 2.0;
        assert_eq!(top, at(&spec(name), "/pages/empty/top"), "{name}");
    }
}

fn at(spec: &Value, path: &str) -> f64 {
    let value = spec.pointer(path);
    number(value.unwrap_or_else(|| panic!("the spec has no {path}")))
}

#[test]
fn every_value_of_the_table_is_the_specs() {
    for (name, platform) in PLATFORMS {
        let spec = spec(name);
        for (path, value) in table_in_the_spec(compute(platform).unwrap()) {
            assert_eq!(value, at(&spec, &path), "{name} {path}");
        }
    }
}

/// Constants of the table that no platform changes.
#[test]
fn the_same_number_of_lines_and_the_same_shapes_as_the_spec() {
    for (name, _) in PLATFORMS {
        let spec = spec(name);
        for (path, value) in [
            ("/tokens/count/synopsis_lines", SYNOPSIS_LINES.into()),
            ("/tokens/aspect/poster", POSTER_ASPECT),
            ("/tokens/aspect/wide", WIDE_ASPECT),
            ("/tokens/aspect/cast", CAST_ASPECT),
            ("/tokens/inter/units_per_em", INTER_UNITS_PER_EM.into()),
            ("/tokens/inter/cap_height", INTER_CAP_HEIGHT_UNITS.into()),
            ("/tokens/inter/x_height", INTER_X_HEIGHT_UNITS.into()),
            ("/tokens/inter/ascent", INTER_ASCENT_UNITS.into()),
            ("/tokens/inter/descent", INTER_DESCENT_UNITS.into()),
        ] {
            assert_eq!(value, at(&spec, path), "{name} {path}");
        }
    }
}

#[test]
fn cards_stand_where_the_spec_has_them() {
    for (name, platform) in PLATFORMS {
        let tokens = compute(platform).unwrap();
        for (kind, slots) in [
            ("poster", tokens.poster),
            ("wide", tokens.wide),
            ("cast", tokens.cast),
            ("calendar_wide", tokens.calendar_wide),
        ] {
            let mut lefts = vec![0.0; slots.count as usize];
            fill_card_positions(slots.first_left, slots.pitch, &mut lefts);
            let expected = numbers(&spec(name)["derived"]["slots"][kind]["left_positions"]);
            assert_eq!(lefts, expected, "{name} {kind}");
        }
    }
}

/// The spec's rows fade from their safe lines to the edges of the screen, and a grid from the safe top and bottom.
#[test]
fn the_edges_fade_between_the_safe_lines_and_the_screens_edges() {
    for (name, platform) in PLATFORMS {
        let tokens = compute(platform).unwrap();
        let fade = &spec(name)["derived"]["fade"];
        for (edge, expected) in [
            (&fade["row"]["start"], [tokens.safe_left, 0.0]),
            (&fade["row"]["end"], [tokens.safe_right, platform.width]),
            (&fade["grid"]["start"], [tokens.safe_top, 0.0]),
            (&fade["grid"]["end"], [tokens.safe_bottom, platform.height]),
        ] {
            assert_eq!(numbers(edge), expected, "{name}");
        }
    }
}

/// The letters are stacked and centred in their band around the one in focus, whose neighbours are larger too.
#[test]
fn the_letters_start_where_the_spec_has_them_for_each_letter_in_focus() {
    for (name, platform) in PLATFORMS {
        let tokens = compute(platform).unwrap();
        let column = &spec(name)["pages"]["az_column"];
        let entries = number(&column["entry_count"]) as usize;
        let line_height = |away: usize| match away {
            0 => tokens.az_highlight_text.line_height,
            1 => tokens.az_adjacent_text.line_height,
            2 => tokens.az_near_text.line_height,
            _ => tokens.az_rest_text.line_height,
        };
        let band = tokens.az_column_band;
        let tops: Vec<f64> = (0..entries)
            .map(|focus| {
                let height: f64 = (0..entries)
                    .map(|entry| line_height(entry.abs_diff(focus)))
                    .sum();
                snap(band.top + (band.height() - height) / 2.0, platform.step)
            })
            .collect();
        assert_eq!(tops, numbers(&column["tops"]), "{name}");
    }
}
