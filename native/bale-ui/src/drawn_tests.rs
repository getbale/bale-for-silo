//! What the parts of a page are drawn with where `layout` has no name for it, against the UI spec: its tokens, its render
//! scripts (ui-layout-*.py) and its pages' text.

use crate::bar_content::{Measured, top_bar};
use crate::calendar::{PickerLevel, PickerMetrics};
use crate::card::Mark;
use crate::card_art::CardArtLook;
use crate::icon::Icon;
use crate::layout::{Layout, XBOX, color, timing};
use crate::test_spec::{Tokens, number_after, script_function, spec_file};
use crate::{grid, over_page, shell_content, signin, toast};

/// The spec's sizes are in units of the canvas, two epx on the Xbox.
fn unit() -> f32 {
    Tokens::xbox().number("unit")
}

fn percent_after(text: &str, marker: &str) -> f32 {
    number_after(text, marker) / 100.0
}

#[test]
fn the_top_bars_pills_and_icons_have_the_specs_opacities() {
    let tokens = Tokens::xbox();
    let l = Layout::new(XBOX);
    let tab = |title, is_current| shell_content::Tab {
        icon: Icon::House,
        title,
        is_current,
        is_expanded: false,
        has_focus: false,
    };
    for (is_active, state) in [(false, "rest"), (true, "focused")] {
        let shown = shell_content::Bar {
            tabs: vec![tab("Home", true), tab("Movies", false)],
            is_active,
            initial: String::new(),
            avatar_has_focus: false,
        };
        let bar = top_bar(&l, &shown, "", 0, &|_| 40.0);
        let [current, other] = &bar.tabs[..] else {
            panic!("two tabs");
        };
        let expected = |path: &str| tokens.number(&format!("colors/top_bar/{path}_{state}"));
        assert_eq!(current.state.pill, expected("current_pill/alpha"));
        assert_eq!(other.state.pill, expected("pill/alpha"));
        assert_eq!(current.state.ink, 1.0);
        assert_eq!(other.state.ink, expected("label/other_alpha"));
    }
}

#[test]
fn the_top_bars_parts_have_the_specs_sizes_and_colours() {
    let tokens = Tokens::xbox();
    let shown = shell_content::Bar {
        tabs: vec![shell_content::Tab {
            icon: Icon::House,
            title: "Home",
            is_current: true,
            is_expanded: true,
            has_focus: true,
        }],
        is_active: true,
        initial: String::new(),
        avatar_has_focus: false,
    };
    const LABEL: f32 = 40.0;
    let bar = top_bar(&Layout::new(XBOX), &shown, "", 0, &|text| match text {
        Measured::Wordmark => 44.5,
        Measured::Label(_) => LABEL,
    });
    let style = &bar.style;
    let icon_end = style.icon_inset + style.icon;
    let label_gap = tokens.number("tokens/top_bar_label_gap");
    assert_eq!(style.label_left, icon_end + label_gap);
    let end_padding = tokens.number("tokens/top_bar_label_end_padding");
    let expanded = style.label_left + LABEL + end_padding;
    assert_eq!(bar.tabs[0].widths[1], expanded);
    assert_eq!(style.fade_ms, tokens.number("tokens/top_bar_fade_ms"));
    assert_eq!(timing::BAR as f32, tokens.number("tokens/top_bar_fade_ms"));
    let color = |name: &str| tokens.argb(&format!("colors/top_bar/{name}"));
    assert_eq!(style.pill_color, color("pill/color"));
    assert_eq!(style.label_color, color("label/color"));
    assert_eq!(style.cursor_color, color("cursor"));
    assert_eq!(bar.wordmark.color, color("wordmark"));
    let shade = bar.wordmark_shade;
    assert_eq!(shade.color, color("wordmark_shadow/color"));
    let opacity = tokens.number("colors/top_bar/wordmark_shadow/alpha");
    assert_eq!(shade.opacity, opacity);
    let blur = tokens.number("tokens/top_bar_wordmark_shadow_blur");
    assert_eq!(shade.blur, blur);
}

/// ui-layout-loading.py `mark()`.
#[test]
fn the_loading_mark_has_the_render_scripts_shape_and_times() {
    let script = spec_file("ui-layout-loading.py");
    let mark = script_function(&script, "mark");
    let size = number_after(&script, "MARK_ZONE = ") * unit();
    let line = unit();
    let shape = signin::loading_mark(size, line, unit());
    assert_eq!(
        shape.corner,
        size * number_after(mark, "border-radius:{size*")
    );
    let [left, _, _, height] = shape.bands[0];
    assert_eq!(left, line + size * number_after(mark, "pad = size*"));
    assert_eq!(height, size / number_after(mark, "band = max(u/2, size/"));
    let outline = number_after(mark, "outline=\"rgba(255,255,255,");
    assert_eq!(signin::MARK_OUTLINE, outline);
    // The mark in ink, on a white button.
    let ink_outline = number_after(&script, "outline='rgba(0,0,0,");
    assert_eq!(signin::MARK_INK_OUTLINE, ink_outline);

    let (_, times) = script.split_once("MARK_STEP_MS = ").unwrap();
    let times: Vec<&str> = times.lines().next().unwrap().split(", ").collect();
    let times: Vec<f32> = times.iter().map(|time| time.parse().unwrap()).collect();
    let drawn = [signin::MARK_MS as f32, signin::MARK_STAGGER_MS];
    assert_eq!(drawn, times[1..]);
}

/// ui-layout-loading.py `start()`.
#[test]
fn the_apps_start_bar_is_the_render_scripts() {
    let script = spec_file("ui-layout-loading.py");
    let start = script_function(&script, "start");
    let l = Layout::new(XBOX);
    let window = (l.platform.width, l.platform.height);
    let [left, top, width, height] = over_page::start_bar(&l, window);
    let units = |marker| number_after(start, marker) * unit();
    assert!(start.contains("px;width:{48*u}px;height:{u}px;"));
    assert_eq!((width, height), (units("px;width:{"), unit()));
    assert_eq!(left, (window.0 - width) / 2.0);
    assert_eq!(top, window.1 / 2.0 + units("top:{cy + "));
    let track = number_after(start, "background:rgba(255,255,255,");
    assert_eq!(over_page::TRACK, color::with_alpha(color::PRIMARY, track));
    let segment = percent_after(start, "top:0;bottom:0;width:");
    assert_eq!(over_page::SEGMENT, segment);
    let time = number_after(start, "animation:bar ");
    assert_eq!(over_page::SWEEP_MS as f32, time);
}

/// ui-pages.md B.2 item 6, "Card art".
#[test]
fn a_calendar_cards_logo_and_poster_look_as_the_spec_says() {
    let pages = spec_file("ui-pages.md");
    let pages = pages.split_whitespace().collect::<Vec<_>>().join(" ");
    let (_, art) = pages.split_once("Card art (owner 12-05)").unwrap();
    // At two pixels to an epx: the scale is in every length.
    let look = CardArtLook::new(&Layout::new(XBOX), 2.0);
    let title = look.title;
    let behind_logo = "the poster filling the card blurred ";
    assert_eq!(title.blur, number_after(art, behind_logo) * 2.0);
    let (_, behind) = art.split_once(behind_logo).unwrap();
    let dimmed = |text: &str| percent_after(text.split_once("dimmed").unwrap().1, " to ");
    assert_eq!(title.brightness, dimmed(&behind[..60]));
    let width = percent_after(art, "The logo box (3, 4) is ");
    let height = percent_after(art, "% of the card's width and ");
    assert_eq!(title.logo_box, (width, height));
    assert_eq!(
        title.shadow_opacity,
        percent_after(art, "soft shadow (black ")
    );
    // A blur's radius is two of the deviations that it is drawn with.
    let blur = number_after(art, "soft shadow (black 50 %, ") * unit();
    assert_eq!(title.shadow_blur * 2.0, blur * 2.0);

    let edges = "stretched across, blurred ";
    assert_eq!(look.poster.blur, number_after(art, edges) * 2.0);
    let (_, edge) = art.split_once(edges).unwrap();
    assert_eq!(look.poster.brightness, dimmed(&edge[..40]));
}

/// ui-layout-overlays.py: the rows of months and years share the height of the days.
#[test]
fn the_calendars_picker_has_the_specs_width_and_row_gap() {
    let script = spec_file("ui-layout-overlays.py");
    let gap = "row_gap = (6 * day_gap + C.TXT[\"cap\"][1] + 2 * C.TAB_H) / 4";
    assert!(script.contains(gap));
    let tokens = Tokens::xbox();
    let metrics = PickerMetrics {
        pad: tokens.number("tokens/gap/S"),
        tab: tokens.number("tokens/tab_height"),
        weekday_line: tokens.number("tokens/text/caption/line"),
        day_width: tokens.number("tokens/calendar_picker_cell_width"),
        day_gap: tokens.number("tokens/calendar_picker_cell_gap"),
    };
    let row_gap = (6.0 * metrics.day_gap + metrics.weekday_line + 2.0 * metrics.tab) / 4.0;
    for level in [PickerLevel::Months, PickerLevel::Years] {
        assert_eq!(metrics.layout(level).row_pitch, metrics.tab + row_gap);
    }
    let width = tokens.number("pages/calendar/picker_width");
    assert_eq!(metrics.layout(PickerLevel::Days).width, width);
}

#[test]
fn a_watched_episodes_mark_has_the_specs_size_and_place() {
    let tokens = Tokens::xbox();
    let l = Layout::new(XBOX);
    let ([left, top, side], check) = Mark::Watched.place(&l, (l.wide.width, l.wide.height));
    let inset = tokens.number("pages/card_progress/inset");
    assert_eq!(side, tokens.number("tokens/watch_badge_size"));
    assert_eq!((l.wide.width - left - side, top), (inset, inset));
    assert_eq!(check, tokens.number("pages/card_progress/check_size"));
}

#[test]
fn the_letters_beside_a_grid_are_as_many_as_the_specs() {
    let entries = Tokens::xbox().number("pages/az_column/entry_count");
    assert_eq!(grid::LETTERS as f32, entries);
}

#[test]
fn a_toast_floats_as_the_specs_panels_do() {
    let tokens = Tokens::xbox();
    assert_eq!(toast::SURFACE, tokens.argb("colors/surface/panel"));
    assert_eq!(toast::TITLE_COLOR, tokens.argb("colors/text/primary"));
    assert_eq!(toast::SHADOW_OPACITY, tokens.number("colors/shadow/alpha"));
    let metrics = toast::Metrics::new(&Layout::new(XBOX), 1.0);
    assert_eq!(metrics.shadow_y, tokens.number("tokens/shadow/offset_y"));
    assert_eq!(metrics.shadow_blur, tokens.number("tokens/shadow/blur"));
}

/// ui-layout-pages.py: a choice's panel in Settings; ui-layout-overlays.py: a dialog scrolls inside the safe area.
#[test]
fn a_dialog_and_a_choice_panel_have_the_specs_room() {
    let script = spec_file("ui-layout-pages.py");
    let share = number_after(&script, "w = C.fl((C.R - C.L)/");
    let tokens = Tokens::xbox();
    let l = Layout::new(XBOX);
    let width = tokens.number("derived/content_width") / share;
    let step = tokens.number("platform/step");
    let panel = (width / step).floor() * step;
    assert_eq!(l.settings_choice_panel_width, panel);
    let (top, bottom) = ("derived/safe_top", "derived/safe_bottom");
    let safe_height = tokens.number(bottom) - tokens.number(top);
    let padding = tokens.number("pages/dialog/padding");
    assert_eq!(l.dialog_inner_max_height, safe_height - 2.0 * padding);
}
