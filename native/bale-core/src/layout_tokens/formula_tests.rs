//! Values of the layout table that the UI spec has as a formula or a sentence instead of a resolved token. Each formula is
//! looked up in the spec's text, so that a change there fails here.

use super::test_spec::{PLATFORMS, number, number_after, spec, spec_file};
use super::*;

/// ui-layout-loading.py draws the loading pages: sizes in units of the canvas.
#[test]
fn the_loading_marks_and_bars_have_the_render_scripts_sizes() {
    let script = spec_file("ui-layout-loading.py");
    let units = |marker| number_after(&script, marker);
    for (name, platform) in PLATFORMS {
        let t = compute(platform).unwrap();
        for (marker, value) in [
            ("MARK_ZONE = ", t.loading_mark_zone),
            ("MARK_INLINE = ", t.loading_mark_inline),
            ("filter:blur({", t.player_start_blur),
            ("logo_h = ", t.player_start_logo_height),
            ("top:{cy - ", t.app_start_wordmark_offset),
            ("top:{cy + ", t.app_start_bar_offset),
        ] {
            assert_eq!(value, units(marker) * t.unit, "{name} {marker}");
        }
    }
}

#[test]
fn the_players_and_the_apps_start_bars_are_as_thick_as_in_the_render_script() {
    let script = spec_file("ui-layout-loading.py");
    // The bar of the player's start screen and of a film that waits.
    let player_bar = "width:{C.R - C.L}px;height:{2*u}px;border-radius:{u}px";
    assert_eq!(script.matches(player_bar).count(), 2);
    assert!(script.contains("width:{48*u}px;height:{u}px;border-radius:{u}px"));
    for (name, platform) in PLATFORMS {
        let t = compute(platform).unwrap();
        assert_eq!(t.player_start_bar_height, 2.0 * t.unit, "{name}");
        assert_eq!(t.app_start_bar_width, 48.0 * t.unit, "{name}");
        assert_eq!(t.app_start_bar_height, t.unit, "{name}");
    }
}

#[test]
fn a_small_mark_has_half_the_outline_of_a_large_one() {
    let script = spec_file("ui-layout-loading.py");
    assert!(script.contains("line = max(u/2, fl(size/20)) if size < 12*u else u"));
    for (name, platform) in PLATFORMS {
        let t = compute(platform).unwrap();
        assert!(t.loading_mark_inline < 12.0 * t.unit && t.loading_mark_zone >= 12.0 * t.unit);
        assert_eq!(t.loading_mark_zone_outline, t.unit, "{name}");
        assert_eq!(t.loading_mark_inline_outline, t.unit / 2.0, "{name}");
    }
}

/// ui-pages.md B.2 item 6, "Card art".
#[test]
fn a_logo_on_a_calendar_card_has_the_shadow_the_spec_describes() {
    let pages = spec_file("ui-pages.md");
    let blur = number_after(&pages, "soft shadow (black 50 %, ");
    for (name, platform) in PLATFORMS {
        let t = compute(platform).unwrap();
        assert_eq!(t.calendar_logo_shadow_blur, blur * t.unit, "{name}");
    }
}

/// ui-layout-pages.py `works_row()`: a person's titles stand on the landing's first row, their filters beside its heading.
#[test]
fn a_persons_titles_stand_on_the_first_row_line() {
    let script = spec_file("ui-layout-pages.py");
    assert!(script.contains("top:{C.LINE-(C.TAB_H-C.TXT['head'][1])/2}px"));
    assert!(script.contains("y=C.LINE+C.D[\"heading_to_art\"]"));
    for (name, platform) in PLATFORMS {
        let t = compute(platform).unwrap();
        let spec = spec(name);
        let line = number(&spec["derived"]["first_row_line"]);
        let heading = number(&spec["tokens"]["text"]["heading"]["line"]);
        let pill = number(&spec["tokens"]["pill_height"]);
        assert_eq!(t.person_filter_top, line - (pill - heading) / 2.0, "{name}");
        let to_art = number(&spec["derived"]["heading_to_art"]);
        assert_eq!(t.person_first_art_top, line + to_art, "{name}");
    }
}

/// ui-pages.md B.2.8, as ui-layout-pages.py draws it.
#[test]
fn the_settings_page_shares_its_width_and_foot_as_the_spec_does() {
    let script = spec_file("ui-layout-pages.py");
    for formula in [
        "cw = (C.R - C.L)/4",
        "w = C.fl((C.R - C.L)/3)",
        "help_top = C.B - 2*cap",
        "sh = 2*C.BTN_H",
    ] {
        assert!(script.contains(formula), "{formula}");
    }
    for (name, platform) in PLATFORMS {
        let t = compute(platform).unwrap();
        let spec = spec(name);
        let width = number(&spec["derived"]["content_width"]);
        let caption = number(&spec["tokens"]["text"]["caption"]["line"]);
        let button = number(&spec["tokens"]["button_height"]);
        assert_eq!(t.settings_category_width, width / 4.0, "{name}");
        let panel = snap(width / 3.0, platform.step);
        assert_eq!(t.settings_choice_panel_width, panel, "{name}");
        assert_eq!(t.settings_description_height, 2.0 * caption, "{name}");
        assert_eq!(t.settings_subtitle_preview_height, 2.0 * button, "{name}");
    }
}
