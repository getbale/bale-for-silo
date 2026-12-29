//! The Windows drawing is not compiled for the tests on Linux, so these read the constants out of its source and compare
//! them with the UI spec.

use crate::layout::color::with_alpha;
use crate::test_spec::{Source, Tokens, number_after, script_function, spec_file, windows_sources};

/// Names that mean the same in every file that has them.
#[test]
fn a_constant_of_the_same_name_has_the_specs_value_in_every_file() {
    let tokens = Tokens::xbox();
    let sources = windows_sources();
    let everywhere = |name: &str| {
        let of_file = |source: &Source| {
            let values = source.constants(name).into_iter();
            let named = values.map(|value| (source.name.clone(), value));
            named.collect::<Vec<_>>()
        };
        let found: Vec<(String, f64)> = sources.iter().flat_map(of_file).collect();
        assert!(!found.is_empty(), "no {name}: is it called something else?");
        found
    };
    for (name, path) in [
        ("TERTIARY", "colors/text/tertiary"),
        ("DESTRUCTIVE_ON_DARK", "colors/destructive/dark"),
        ("DESTRUCTIVE_ON_LIGHT", "colors/destructive/light"),
        ("FOCUSED_TEXT", "colors/fill/focused_text"),
        ("PILL_INK", "colors/fill/focused_text"),
        ("DIALOG_SURFACE", "colors/surface/dialog"),
    ] {
        for (file, value) in everywhere(name) {
            assert_eq!(value as u32, tokens.argb(path), "{file} {name}");
        }
    }
    for (name, path) in [
        ("DIALOG_SCRIM", "colors/scrim/dialog/alpha"),
        ("PILL_REST", "colors/fill/pill/alpha"),
        ("BUTTON_FILL", "colors/fill/pill/alpha"),
        ("PILL_SELECTED", "colors/pill/selected_alpha"),
        ("PILL_LABEL_REST", "colors/pill/label_alpha"),
    ] {
        for (file, value) in everywhere(name) {
            assert_eq!(value as f32, tokens.number(path), "{file} {name}");
        }
    }
}

#[test]
fn a_dialogs_and_a_panels_colours_are_the_specs() {
    let tokens = Tokens::xbox();
    let dialog = Source::new("win/dialog.rs");
    let panel = Source::new("win/panel.rs");
    let sections = Source::new("win/home_sections.rs");
    for (source, name, path) in [
        (&dialog, "SURFACE", "colors/surface/dialog"),
        (&dialog, "DANGER_LIGHT", "colors/destructive/light"),
        (&dialog, "DANGER_DARK", "colors/destructive/dark"),
        (&panel, "SURFACE", "colors/surface/panel"),
        (&panel, "COUNT_TEXT", "colors/text/quaternary"),
        (&panel, "REST_DETAILS", "colors/text/tertiary"),
        (&sections, "DESTRUCTIVE", "colors/destructive/dark"),
    ] {
        let value = source.constant(name) as u32;
        assert_eq!(value, tokens.argb(path), "{} {name}", source.name);
    }
    // A dialog's button at rest is filled as a pill is (ui-layout-overlays.py `button_style`).
    let rest = tokens.see_through("colors/fill/pill");
    assert_eq!(dialog.constant("REST_FILL") as u32, rest);
    let hairline = tokens.see_through("colors/hairline");
    assert_eq!(panel.constant("DIVIDER") as u32, hairline);
    let facts = Source::new("win/detail.rs").constant("FACT_HAIRLINE") as u32;
    assert_eq!(facts, hairline);
}

#[test]
fn fills_and_scrims_have_the_specs_opacity() {
    let tokens = Tokens::xbox();
    for (file, name, path) in [
        ("dialog", "SCRIM", "colors/scrim/dialog/alpha"),
        ("home_sections", "REST_FILL", "colors/fill/rest/alpha"),
        ("home_sections", "PILL_FILL", "colors/fill/pill/alpha"),
        ("home_sections", "PILL_LABEL", "colors/pill/label_alpha"),
        ("settings", "REST_FILL", "colors/fill/rest/alpha"),
        (
            "settings",
            "SELECTED_FILL",
            "colors/fill/selected_tab/alpha",
        ),
        ("signin", "ROW_FILL", "colors/fill/rest/alpha"),
        ("profiles", "ADD_FILL", "colors/fill/rest/alpha"),
        ("avatars", "EMPTY_FILL", "colors/fill/rest/alpha"),
        ("detail/tabs", "TAB_SELECTED", "colors/pill/selected_alpha"),
        ("detail/tabs", "TAB_LABEL_REST", "colors/pill/label_alpha"),
        (
            "calendar",
            "WEEKDAY_OPACITY",
            "colors/calendar/weekday_alpha",
        ),
        (
            "calendar_day",
            "EMPTY_ICON_ALPHA",
            "colors/calendar/empty_icon_alpha",
        ),
    ] {
        let source = Source::new(&format!("win/{file}.rs"));
        let value = source.constant(name) as f32;
        assert_eq!(value, tokens.number(path), "{file} {name}");
    }
}

/// The one shadow of dialogs and menus, and the avatar's menu's.
#[test]
fn floating_surfaces_have_the_specs_shadow() {
    let tokens = Tokens::xbox();
    let opacity = tokens.number("colors/shadow/alpha");
    let (blur, y) = (
        tokens.number("tokens/shadow/blur"),
        tokens.number("tokens/shadow/offset_y"),
    );
    assert_eq!(tokens.argb("colors/shadow/color"), 0xFF00_0000);
    let shade = crate::layout::FLOATING_SHADE;
    assert_eq!((shade.opacity, shade.blur, shade.y), (opacity, blur, y));
    for file in ["dialog", "panel", "pieces"] {
        Source::new(&format!("win/{file}.rs")).says("&[FLOATING_SHADE]");
    }
    let unit = tokens.number("unit");
    let (blur, y) = (blur / unit, y / unit);
    Source::new("shell_content.rs").says(&format!(
        "shadow: (color::ARTWORK_SHADOW, {opacity:?}, l.units({blur:?}), l.units({y:?})),"
    ));
}

#[test]
fn a_menus_focused_row_is_a_pill_and_the_avatars_menu_as_wide_as_the_others() {
    let tokens = Tokens::xbox();
    for (row, radius) in [
        ("menu_row_height", "one_line_radius"),
        ("menu_detail_row_height", "two_line_radius"),
    ] {
        let height = tokens.number(&format!("tokens/{row}"));
        assert_eq!(tokens.number(&format!("pages/menu/{radius}")), height / 2.0);
    }
    Source::new("win/panel.rs").says("rounded_clip(inner_w, row_h, row_h * 0.5)");
    let units = tokens.number("pages/menu/width") / tokens.number("unit");
    Source::new("shell_content.rs").says(&format!("width: l.units({units:?}),"));
}

/// The spec leaves the line between a menu's rows and its actions to the drawing: one epx, in the middle of an S gap.
#[test]
fn a_menus_two_parts_are_divided_by_a_thin_line() {
    let panel = Source::new("win/panel.rs");
    panel.says("DIVIDER, (inner_w - 2.0 * gap_s).max(1.0), self.px(1.0).max(1.0),");
    panel.says("line.SetOffset(point(gap_s, row_y + (gap_s * 0.5).round()))?;");
}

/// The A–Z column of a grid.
#[test]
fn the_letters_have_the_specs_sizes_times_and_ground() {
    let tokens = Tokens::xbox();
    let grid = Source::new("win/grid.rs");
    let units = |path: &str| tokens.number(&format!("tokens/{path}")) / tokens.number("unit");
    for (away, name, ink) in [
        ("0", "highlight", "PILL_INK"),
        ("1", "adjacent", "color::PRIMARY"),
        ("2", "near", "color::SECONDARY"),
        ("_", "rest", "color::QUATERNARY"),
    ] {
        let size = units(&format!("az_{name}_text/size"));
        let line = units(&format!("az_{name}_text/line"));
        grid.says(&format!("{away} => ({size:?}, {line:?}, {ink}),"));
    }
    grid.says(&format!("let left = right - u({:?});", units("az_width")));
    let radius = units("az_chip_radius");
    grid.says(&format!("px(top_line), px(u({radius:?})))"));
    let glyph = tokens.number("tokens/az_glyph_box");
    grid.says(&format!("let boxed = top_size * {glyph:?};"));
    let scrim = tokens.see_through("colors/scrim/az");
    assert_eq!(grid.constant("LETTERS_SCRIM") as u32, scrim);
    let time = |name: &str| tokens.number(&format!("pages/az_column/{name}"));
    assert_eq!(grid.constant("LETTERS_FADE") as f32, time("fade_ms"));
    let magnification = time("magnification_ms");
    assert_eq!(grid.constant("LETTERS_EASE") as f32, magnification);
}

/// ui-layout-pages.py and ui-layout-loading.py have these as constants and formulas.
#[test]
fn a_grids_sections_and_its_skeleton_are_the_render_scripts() {
    let grid = Source::new("win/grid.rs");
    let pages = spec_file("ui-layout-pages.py");
    let dim = number_after(&pages, "SECTION_DIM = ");
    assert_eq!(grid.constant("SECTION_DIM") as f32, dim);
    let share = number_after(&pages, "max_w=C.fl((C.R - C.L) * ");
    assert_eq!(grid.constant("SHELF_SHARE") as f32, share);
    grid.says("(content * SHELF_SHARE / layout.platform.step).floor() * layout.platform.step");
    let loading = spec_file("ui-layout-loading.py");
    let time = number_after(&loading, "SWEEP_MS, MARK_MS, MARK_STEP_MS = ");
    assert_eq!(grid.constant("SWEEP_MS") as f32, time);
    let light = number_after(&loading, "SWEEP = \"rgba(255,255,255,");
    assert_eq!(grid.constant("SWEEP_ALPHA") as f32, light);
}

/// ui-pages.md B.2.8, as ui-layout-pages.py draws it.
#[test]
fn the_settings_page_has_the_render_scripts_shares_and_opacities() {
    let settings = Source::new("win/settings.rs");
    let pages = spec_file("ui-layout-pages.py");
    let categories = number_after(&pages, "cw = (C.R - C.L)/");
    settings.says(&format!("let category_width = width / {categories:?};"));
    let lines = number_after(&pages, "help_top = C.B - ");
    assert_eq!(settings.constant("DESCRIPTION_LINES") as f32, lines);
    settings.says("l.safe_bottom - DESCRIPTION_LINES as f32 * l.caption.line");
    // A locked row, at rest and with focus.
    let either = "if f else 'opacity:";
    let at_rest = number_after(&pages, either);
    let (before, _) = pages.split_once(either).unwrap();
    let focused = number_after(&before[before.len() - 20..], "'opacity:");
    assert_eq!(settings.constant("LOCKED") as f32, at_rest);
    assert_eq!(settings.constant("LOCKED_FOCUSED") as f32, focused);
}

/// ui-layout-loading.py `player()` and `use_player()`: the bar of a film that starts or waits.
#[test]
fn a_waiting_films_bar_and_shade_are_the_render_scripts() {
    let overlay = Source::new("win/overlay.rs");
    let script = spec_file("ui-layout-loading.py");
    let literal = |argb: u32| format!("0x{:04x}_{:04x}", argb >> 16, argb & 0xFFFF);
    for page in ["player", "use_player"] {
        let body = script_function(&script, page);
        let track = number_after(body, "border-radius:{u}px;background:rgba(255,255,255,");
        let track = literal(with_alpha(0xFFFF_FFFF, track));
        overlay.says(&format!("let track = gfx.fill({track}, w, h)?;"));
        let share = number_after(body, "top:0;bottom:0;width:") / 100.0;
        assert!(body.contains("background:#EDEDED"));
        overlay.says(&format!("gfx.fill(0xffed_eded, w * {share:?}, h)?;"));
        let time = number_after(body, "animation:bar ");
        overlay.says(&format!(
            "SetDuration(Duration::from_millis({time}).into())"
        ));
    }
    let shade = script_function(&script, "use_player");
    let shade = number_after(shade, "linear-gradient(0deg,rgba(0,0,0,");
    let shade = literal(with_alpha(0xFF00_0000, shade));
    overlay.says(&format!("&[(0., 0), (1., {shade})],"));
}

#[test]
fn a_scores_box_has_the_specs_sizes() {
    let tokens = Tokens::xbox();
    let units =
        |name: &str| tokens.number(&format!("tokens/rating_box/{name}")) / tokens.number("unit");
    let (height, pad) = (units("height"), units("padding_x"));
    let (radius, outline) = (units("radius"), units("outline"));
    Source::new("win/landing.rs").says(&format!(
        "let (box_height, pad, radius, edge) = ( px({height:?} * unit), px({pad:?} * unit), px({radius:?} * unit), ({outline:?} * unit * scale)"
    ));
}

/// A card's title is one line, whatever kind of card it is.
#[test]
fn a_cards_title_has_the_specs_number_of_lines() {
    let lines = Tokens::xbox().number("tokens/count/card_caption_lines");
    Source::new("win/card.rs").says(&format!(
        "line: px(layout.body.line), color: color::PRIMARY, max_width: width, max_lines: {lines},"
    ));
}

/// `Graphics::edge_fade` draws from clear to solid in a straight line, and has no number for either end.
#[test]
fn an_edge_fades_from_solid_to_clear_as_the_spec_has_it() {
    let tokens = Tokens::xbox();
    assert_eq!(tokens.number("colors/edge_fade/opaque_alpha"), 1.0);
    assert_eq!(tokens.number("colors/edge_fade/clear_alpha"), 0.0);
    assert_eq!(tokens.word("colors/edge_fade/interpolation"), "linear");
    let gfx = Source::new("win/gfx.rs");
    gfx.says("let share = (step as f32 + 0.5) / steps as f32;");
    gfx.says("{ share } else { 1.0 - share }; (alpha * 255.0).round() as u8");
}
