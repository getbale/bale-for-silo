//! Every size and colour that pages are drawn with, against the UI spec's resolved tokens for the Xbox.

use super::*;
use crate::test_spec::Tokens;

/// A value and its path in the tokens.
type Expected = Vec<(String, f32)>;

fn text(expected: &mut Expected, name: &str, text: TextSize) {
    expected.push((format!("tokens/text/{name}/size"), text.size));
    expected.push((format!("tokens/text/{name}/line"), text.line));
}

fn band(expected: &mut Expected, name: &str, band: Band) {
    expected.push((format!("pages/info/{name}/top"), band.top));
    expected.push((format!("pages/info/{name}/bottom"), band.bottom));
}

fn slots(expected: &mut Expected, kind: &str, corner: &str, slots: Slots) {
    let Slots {
        count,
        width,
        height,
        pitch,
        left,
        radius,
    } = slots;
    let path = format!("derived/slots/{kind}");
    expected.extend([
        (format!("{path}/count"), count as f32),
        (format!("{path}/width"), width),
        (format!("derived/art/{kind}_height"), height),
        (format!("{path}/pitch"), pitch),
        (format!("{path}/left_positions/0"), left),
        (format!("tokens/radius/{corner}"), radius),
    ]);
}

fn backdrop(expected: &mut Expected, backdrop: Backdrop) {
    let Backdrop {
        left,
        width,
        height,
        middle_x,
        clear_x,
        clear_y,
        row_y,
    } = backdrop;
    for (name, value) in [
        ("left", left),
        ("width", width),
        ("height", height),
        ("middle_scrim_x", middle_x),
        ("clear_from_x", clear_x),
        ("clear_through_y", clear_y),
        ("row_scrim_y", row_y),
    ] {
        expected.push((format!("pages/backdrop/{name}"), value));
    }
}

/// The pattern names every size, so a new one does not compile until it has a place here, or a reason why it has none.
fn sizes_in_the_spec(layout: Layout) -> Expected {
    let Layout {
        platform,
        gap_s,
        gap_m,
        gap_l,
        caption,
        body,
        heading,
        page_title,
        bar_height,
        focus_line,
        focus_offset,
        focus_reach,
        safe_left,
        safe_right,
        safe_bottom,
        artwork_shadow_y,
        artwork_shadow_blur,
        content_left,
        content_right,
        poster,
        wide,
        // A circle in a poster's slot: the next test.
        cast: _,
        heading_to_art,
        first_row_line,
        bar_top,
        logo,
        buttons,
        metadata,
        synopsis,
        details,
        synopsis_width,
        logo_width,
        backdrop: picture,
        progress_height,
        watch_badge,
        // Sizes of single parts, which no token has.
        play_sign: _,
        play_sign_icon: _,
        top_bar_cursor,
        top_bar_mark_height,
        top_bar_icon,
        button_height,
        button_icon,
        button_pad: _,
        // Half of the margin under a label: the next test but one.
        label_lift: _,
        field_icon: _,
        dialog_title,
        dialog_padding,
        dialog_radius,
        account_row_height: _,
        account_row_pad_left: _,
        account_row_pad_right: _,
        account_row_gap: _,
        // Formulas of the spec, in `drawn_tests`.
        dialog_inner_max_height: _,
        settings_choice_panel_width: _,
    } = layout;
    let mut expected: Expected = [
        ("platform/canvas/0", platform.width),
        ("platform/canvas/1", platform.height),
        ("platform/safe/0", platform.safe_side),
        ("platform/safe/1", platform.safe_top),
        ("platform/step", platform.step),
        ("tokens/gap/S", gap_s),
        ("tokens/gap/M", gap_m),
        ("tokens/gap/L", gap_l),
        ("tokens/top_bar_height", bar_height),
        ("tokens/tab_height", bar_height),
        ("tokens/focus/line", focus_line),
        ("tokens/focus/offset", focus_offset),
        ("derived/focus_reach", focus_reach),
        ("derived/safe_left", safe_left),
        ("derived/safe_right", safe_right),
        ("derived/safe_top", bar_top),
        ("derived/safe_bottom", safe_bottom),
        ("derived/top_bar_bottom", bar_top + bar_height),
        ("tokens/artwork_text_shadow/offset_y", artwork_shadow_y),
        ("tokens/artwork_text_shadow/blur", artwork_shadow_blur),
        ("derived/content_left", content_left),
        ("derived/content_right", content_right),
        ("derived/heading_to_art", heading_to_art),
        ("derived/first_row_line", first_row_line),
        ("pages/info/synopsis_width", synopsis_width),
        ("pages/info/logo_max_width", logo_width),
        ("tokens/card_progress_height", progress_height),
        ("tokens/watch_badge_size", watch_badge),
        ("tokens/top_bar_cursor", top_bar_cursor),
        ("tokens/top_bar_mark_height", top_bar_mark_height),
        ("tokens/top_bar_icon_size", top_bar_icon),
        ("tokens/button_height", button_height),
        ("tokens/button_icon_size", button_icon),
        ("pages/dialog/padding", dialog_padding),
        ("tokens/radius/dialog", dialog_radius),
    ]
    .map(|(path, value)| (path.to_owned(), value))
    .into();
    text(&mut expected, "caption", caption);
    text(&mut expected, "body", body);
    text(&mut expected, "heading", heading);
    text(&mut expected, "page_title", page_title);
    text(&mut expected, "dialog_title", dialog_title);
    band(&mut expected, "logo", logo);
    band(&mut expected, "metadata", metadata);
    band(&mut expected, "synopsis", synopsis);
    band(&mut expected, "details", details);
    band(&mut expected, "buttons", buttons);
    slots(&mut expected, "poster", "poster", poster);
    slots(&mut expected, "wide", "card", wide);
    backdrop(&mut expected, picture);
    expected
}

#[test]
fn every_size_is_the_specs() {
    let tokens = Tokens::xbox();
    for (path, value) in sizes_in_the_spec(Layout::new(XBOX)) {
        assert_eq!(value, tokens.number(&path), "{path}");
    }
}

#[test]
fn a_cast_photo_is_a_circle_in_the_specs_slot() {
    let tokens = Tokens::xbox();
    let l = Layout::new(XBOX);
    let side = tokens.number("derived/art/cast_height");
    assert_eq!((l.cast.width, l.cast.height), (side, side));
    assert_eq!(l.cast.radius, side / 2.0);
    let slot = |name: &str| tokens.number(&format!("derived/slots/cast/{name}"));
    assert_eq!(l.cast.count as f32, slot("count"));
    assert_eq!(l.cast.pitch, slot("pitch"));
    let offset = tokens.number("derived/art/cast_left_offset");
    assert_eq!(l.cast.left, slot("left_positions/0") + offset);
}

/// A label lies in the middle with the spec's margin under it, so it is raised by half of that.
#[test]
fn a_buttons_label_is_raised_by_half_the_specs_margin() {
    let tokens = Tokens::xbox();
    assert_eq!(LABEL_BOX_LIFT, tokens.number("derived/label/box_lift"));
    let margin = tokens.number("derived/label/margin_bottom");
    assert_eq!(Layout::new(XBOX).label_lift, margin / 2.0);
}

#[test]
fn rows_are_as_high_as_the_spec_has_them() {
    let tokens = Tokens::xbox();
    let l = Layout::new(XBOX);
    let poster = tokens.number("derived/rows/poster");
    assert_eq!(l.row_height(&l.poster), poster);
    assert_eq!(l.row_height(&l.wide), tokens.number("derived/rows/wide"));
    // The next row starts at the edge of the screen: the first one's space is higher than any row.
    let tallest = tokens.number("derived/rows/tallest");
    assert!(l.first_row_line + tallest + l.gap_m <= l.platform.height);
}

#[test]
fn every_colour_is_the_specs() {
    let tokens = Tokens::xbox();
    for (value, path) in [
        (color::PAGE, "colors/page_background"),
        (color::PRIMARY, "colors/text/primary"),
        (color::SECONDARY, "colors/text/secondary"),
        (color::QUATERNARY, "colors/text/quaternary"),
        (color::DESTRUCTIVE, "colors/destructive/dark"),
        (color::PANEL, "colors/surface/panel"),
        (color::BAR_PILL, "colors/top_bar/pill/color"),
        (color::ACCENT_FALLBACK, "accent/default"),
        (color::FILL_FOCUSED, "colors/fill/focused"),
        (color::FILL_FOCUSED_TEXT, "colors/fill/focused_text"),
        // A field with focus is as light as a button with focus.
        (color::FIELD_INK, "colors/fill/focused_text"),
        (color::PROGRESS_TINT, "colors/progress_tint"),
        (color::FOCUS_RING, "colors/focus_ring"),
        (color::INK_DARK, "accent/ink/dark"),
        (color::ARTWORK_SHADOW, "colors/artwork_text_shadow/color"),
    ] {
        assert_eq!(value, tokens.argb(path), "{path}: {value:08X}");
    }
    let at_rest = tokens.see_through("colors/fill/rest");
    assert_eq!((color::FILL_REST, color::FIELD), (at_rest, at_rest));
}

#[test]
fn every_opacity_is_the_specs() {
    let tokens = Tokens::xbox();
    for (value, path) in [
        (
            color::ARTWORK_SHADOW_ALPHA,
            "colors/artwork_text_shadow/alpha",
        ),
        (color::SCRIM_MIDDLE, "colors/backdrop/middle_alpha"),
        (color::SCRIM_ROW, "colors/backdrop/row_alpha"),
    ] {
        assert_eq!(value, tokens.number(path), "{path}");
    }
}

/// A card's title is drawn once, in white; at rest it lets enough of the page through to look like the tertiary colour.
/// That is not exact: each part of the colour is within 8 of 255.
#[test]
fn a_cards_title_at_rest_looks_like_the_specs_tertiary_text() {
    let tokens = Tokens::xbox();
    let part = |argb: u32, shift: u32| ((argb >> shift) & 0xFF) as f32;
    let expected = tokens.argb("colors/text/tertiary");
    for shift in [16, 8, 0] {
        let (white, page) = (part(color::PRIMARY, shift), part(color::PAGE, shift));
        let shown = page + (white - page) * color::TERTIARY_OPACITY;
        assert!((shown - part(expected, shift)).abs() <= 8.0, "{shown}");
    }
}
