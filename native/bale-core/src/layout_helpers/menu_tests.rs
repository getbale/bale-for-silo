//! Where menus open and how many rows they show: the UI spec's own numbers, and its generator's
//! (docs/ui/ui-layout-overlays.py).

use std::path::PathBuf;

use serde_json::Value;

use super::*;
use crate::layout_tokens::{LayoutPlatform, compute, dialog_button_width};

/// The spec's platforms. Bale runs on the first; the others show that the rules don't lean on its numbers.
const PLATFORMS: [(&str, LayoutPlatform); 3] = [
    ("xbox", LayoutPlatform::XBOX),
    ("tvos", full_hd(80.0, 60.0, 1.0)),
    ("roku", full_hd(96.0, 54.0, 3.0)),
];

const fn full_hd(safe_side: f64, safe_top: f64, step: f64) -> LayoutPlatform {
    LayoutPlatform {
        width: 1920.0,
        height: 1080.0,
        safe_side,
        safe_top,
        step,
    }
}

fn tokens_of(platform: &str) -> LayoutTokensTable {
    let (_, platform) = PLATFORMS
        .iter()
        .find(|(name, _)| *name == platform)
        .unwrap();
    compute(*platform).unwrap()
}

/// The spec as its generator resolved it for a platform.
fn spec(platform: &str) -> Value {
    let file = format!("../../docs/ui/tokens/ui-tokens.{platform}.json");
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(file);
    let text = std::fs::read(&path).unwrap_or_else(|error| {
        panic!("{error}: the UI spec is a submodule (git submodule update --init)")
    });
    serde_json::from_slice(&text).unwrap()
}

fn number(value: &Value) -> f64 {
    value.as_f64().unwrap()
}

fn numbers(value: &Value) -> Vec<f64> {
    value.as_array().unwrap().iter().map(number).collect()
}

/// One height per row: two lines where it has details.
fn rows(tokens: &LayoutTokensTable, details: &[bool]) -> Vec<f64> {
    let height = |&has_details: &bool| match has_details {
        true => tokens.menu_detail_row_height,
        false => tokens.menu_row_height,
    };
    details.iter().map(height).collect()
}

fn one_line(tokens: &LayoutTokensTable, count: usize) -> Vec<f64> {
    vec![tokens.menu_row_height; count]
}

/// Off, then 13 tracks with details.
fn long_subtitles(tokens: &LayoutTokensTable) -> Vec<f64> {
    let mut rows = vec![tokens.menu_row_height];
    rows.extend([tokens.menu_detail_row_height; 13]);
    rows
}

fn bottom(layout: &OverlayMenuLayout) -> f64 {
    layout.top + layout.height
}

#[test]
fn a_cards_menu_is_where_the_spec_has_it() {
    for (name, platform) in PLATFORMS {
        let tokens = compute(platform).unwrap();
        let spec = spec(name);
        let examples = spec["pages"]["menu"]["card_examples"].as_object().unwrap();
        assert!(!examples.is_empty());
        for (example, menu) in examples {
            let card = numbers(&menu["anchor"]);
            let rows = numbers(&menu["heights"]);
            let place = overlay_for_card(&tokens, card[0], card[1], card[2], &rows);
            let expected = &menu["layout"];
            for (member, actual) in [
                ("left", place.left),
                ("top", place.top),
                ("bottom", bottom(&place)),
                ("width", place.width),
                ("height", place.height),
                ("rows_height", place.rows_height),
                ("whole_rows", place.whole_rows.into()),
            ] {
                assert_eq!(
                    actual,
                    number(&expected[member]),
                    "{name} {example} {member}"
                );
            }
            assert_eq!(expected["is_capped"], place.is_capped, "{name} {example}");
        }
    }
}

#[test]
fn a_dialogs_buttons_are_as_wide_as_the_spec_has_them() {
    for (name, platform) in PLATFORMS {
        let tokens = compute(platform).unwrap();
        let dialog = &spec(name)["pages"]["dialog"];
        let width = |count| {
            dialog_button_width(
                tokens.dialog_inner_width,
                tokens.gap_medium,
                platform.step,
                count,
            )
        };
        assert_eq!(
            width(1),
            Some(number(&dialog["one_button_width"])),
            "{name}"
        );
        assert_eq!(
            width(2),
            Some(number(&dialog["two_button_width"])),
            "{name}"
        );
        for count in 2..=5 {
            // All of them and their gaps fill the dialog, but for each being rounded down.
            let gaps = tokens.gap_medium * f64::from(count - 1);
            let used = width(count).unwrap() * f64::from(count) + gaps;
            let left_over = tokens.dialog_inner_width - used;
            assert!((0.0..platform.step * f64::from(count)).contains(&left_over));
        }
        assert_eq!((width(0), width(-3)), (None, None));
    }
}

#[test]
fn a_titles_menu_ends_where_its_button_ends_at_the_right_of_the_content() {
    let tokens = tokens_of("xbox");
    let rows = one_line(&tokens, 5);
    let place = overlay_for_detail(
        &tokens,
        tokens.menu_panel_bottom,
        &rows,
        true,
        tokens.gap_small,
    );
    assert_eq!((place.left, place.width), (650.0, 256.0));
    assert_eq!((place.top, bottom(&place)), (30.5, 290.5));
    assert_eq!((place.rows_height, place.whole_rows), (208.0, 5));
    assert!(!place.is_capped);

    // The menu of another button ends at that button.
    let place = overlay_for_detail(&tokens, 310.0, &one_line(&tokens, 2), true, 0.0);
    let expected = OverlayMenuLayout {
        left: 650.0,
        top: 178.0,
        width: 256.0,
        height: 132.0,
        rows_height: 80.0,
        whole_rows: 2,
        is_capped: false,
    };
    assert_eq!(place, expected);
}

/// The generator's `o-audio`: four rows with details, and one action after the separator.
#[test]
fn the_audio_menu_matches_the_generated_panel() {
    for (platform, [left, top, width, height, rows_height], whole_rows) in [
        ("xbox", [650.0, 70.5, 256.0, 220.0, 168.0], 3),
        ("tvos", [1316.0, 129.0, 512.0, 440.0, 336.0], 3),
        ("roku", [1305.0, 63.0, 510.0, 522.0, 423.0], 4),
    ] {
        let tokens = tokens_of(platform);
        let rows = rows(&tokens, &[true, true, true, true, false]);
        let place = overlay_for_detail(
            &tokens,
            tokens.menu_panel_bottom,
            &rows,
            true,
            tokens.gap_small,
        );
        let expected = OverlayMenuLayout {
            left,
            top,
            width,
            height,
            rows_height,
            whole_rows,
            is_capped: true,
        };
        assert_eq!(place, expected, "{platform}");
    }
}

#[test]
fn a_cards_menu_uses_the_side_with_room_and_stays_inside_the_safe_height() {
    let tokens = tokens_of("xbox");
    let rows = one_line(&tokens, 5);
    for (x, y, left, top) in [
        (54.0, 100.0, 163.0, 100.0),
        (813.0, 100.0, 541.0, 100.0),
        (54.0, 470.0, 163.0, 297.0),
        (54.0, 5.0, 163.0, 27.0),
    ] {
        let place = overlay_for_card(&tokens, x, y, 93.0, &rows);
        assert_eq!((place.left, place.top), (left, top));
        assert_eq!((place.height, place.whole_rows), (216.0, 5));
    }
}

#[test]
fn a_long_menu_of_a_card_has_its_count_and_fills_the_safe_height() {
    let tokens = tokens_of("xbox");
    let place = overlay_for_card(&tokens, 813.0, 350.0, 93.0, &one_line(&tokens, 20));
    assert!(place.is_capped);
    assert_eq!((place.whole_rows, place.rows_height), (10, 420.0));
    assert_eq!((place.top, bottom(&place)), (41.0, tokens.safe_bottom));
}

/// The generator's `o-subs-long-top`, and a list of one-line rows.
#[test]
fn a_list_too_long_for_its_place_shows_half_of_the_row_it_cuts() {
    let tokens = tokens_of("xbox");
    let at_button =
        |rows: &[f64]| overlay_for_detail(&tokens, tokens.menu_panel_bottom, rows, true, 0.0);
    let place = at_button(&one_line(&tokens, 14));
    assert!(place.is_capped);
    assert_eq!((place.whole_rows, place.rows_height), (4, 180.0));
    assert_eq!((place.top, bottom(&place)), (58.5, 290.5));

    // Off and three tracks, then half of the fourth.
    let place = at_button(&long_subtitles(&tokens));
    assert!(place.is_capped);
    assert_eq!((place.whole_rows, place.rows_height), (4, 208.0));
    assert_eq!((place.top, place.height), (30.5, 260.0));
    assert_eq!(bottom(&place), tokens.menu_panel_bottom);
}

/// The generator's `o-more`: three playback rows with values, a separator, two actions.
#[test]
fn a_titles_more_menu_is_capped_once_its_rows_pass_the_safe_top() {
    let tokens = tokens_of("xbox");
    let more = |details: &[bool]| {
        let rows = rows(&tokens, details);
        overlay_for_detail(
            &tokens,
            tokens.menu_panel_bottom,
            &rows,
            true,
            tokens.gap_small,
        )
    };
    let place = more(&[true, true, true, false, false]);
    assert!(place.is_capped);
    assert_eq!((place.whole_rows, place.rows_height), (4, 204.0));
    assert_eq!(place.top, 34.5);

    // With two playback rows it fits, separator included.
    let place = more(&[true, true, false, false]);
    assert!(!place.is_capped);
    assert_eq!(
        place.rows_height,
        2.0 * 48.0 + 2.0 * 40.0 + tokens.gap_small
    );
}

#[test]
fn a_menus_panel_has_whole_pixels_on_a_roku_at_720p() {
    let tokens = tokens_of("roku");
    let rows = long_subtitles(&tokens);
    let place = overlay_for_detail(&tokens, tokens.menu_panel_bottom, &rows, true, 0.0);
    for length in [place.top, place.height, place.rows_height] {
        assert_eq!(length % 3.0, 0.0);
    }
}

/// Every place of a button and a card, with lists of one to 24 rows of both heights.
#[test]
fn every_menu_stays_inside_the_safe_area_with_its_rows_in_its_panel() {
    for (name, platform) in PLATFORMS {
        let tokens = compute(platform).unwrap();
        for count in 1..=24_usize {
            let details: Vec<bool> = (0..count).map(|row| (row * 7 + count) % 3 == 0).collect();
            let rows = rows(&tokens, &details);
            let full_height: f64 = rows.iter().sum();
            for step in 0..=20 {
                let share = f64::from(step) / 20.0;
                let (x, y) = (platform.width * share, platform.height * share);
                let card = overlay_for_card(&tokens, x, y, tokens.poster.width, &rows);
                check_place(&tokens, &card, card.is_capped, &rows);
                assert!(card.left >= tokens.content_left, "{name} {count} {step}");
                assert!(card.left + card.width <= tokens.content_right);
                assert!(bottom(&card) <= tokens.safe_bottom);

                // A button with no room for a row above it is on no page.
                if y - tokens.safe_top < 4.0 * tokens.menu_detail_row_height {
                    continue;
                }
                for has_header in [false, true] {
                    let detail = overlay_for_detail(&tokens, y, &rows, has_header, 0.0);
                    check_place(&tokens, &detail, has_header, &rows);
                    let end = snap(y, platform.step).clamp(tokens.safe_top, tokens.safe_bottom);
                    assert_eq!(
                        (detail.left, bottom(&detail)),
                        (tokens.menu_panel_left, end)
                    );
                    if !detail.is_capped {
                        assert_eq!(detail.rows_height, full_height);
                    }
                }
            }
        }
    }
}

fn check_place(
    tokens: &LayoutTokensTable,
    place: &OverlayMenuLayout,
    has_header: bool,
    rows: &[f64],
) {
    let header = if has_header {
        tokens.menu_header_height
    } else {
        0.0
    };
    let around = header + 2.0 * tokens.menu_panel_padding;
    assert!(place.top >= tokens.safe_top);
    assert_eq!(place.height, around + place.rows_height);
    let whole: f64 = rows[..place.whole_rows as usize].iter().sum();
    let cut = place.rows_height - whole;
    if place.is_capped {
        // At most half of the row it cuts.
        assert!(cut > 0.0 && cut <= rows[place.whole_rows as usize] / 2.0 + 1.0);
    } else {
        assert_eq!((place.whole_rows as usize, cut), (rows.len(), 0.0));
    }
}
