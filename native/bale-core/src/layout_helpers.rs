//! Pure TV layout helpers ported from `src/Bale.Core/Layout/` (docs/rust-port.md, slice 12):
//! - `AccentMark`: 3:1 non-text and 4.5:1 text accent color derivation against UI surfaces
//! - `OverlayMenuLayout`: detail, calendar-filter and card menu placement

use crate::layout_tokens::{LayoutTokensTable, clamp_dotnet, max_dotnet, min_dotnet, snap};

// ---- AccentMark ----

const PAGE_BACKGROUND: u32 = 0xFF0C_0D10;
const TEXT_PRIMARY: u32 = 0xFFFF_FFFF;
/// Bale's own accent.
pub const ACCENT_DEFAULT: u32 = 0xFFE3_B54B;
const DIALOG_SURFACE: u32 = 0xFF1B_1D22;
const PANEL_SURFACE: u32 = 0xFF1C_1E23;
const ACCENT_TINT_OPACITY: f64 = 0.20;
const ACCENT_STEPS: i32 = 20;

const ACCENT_SURFACES: [u32; 3] = [PAGE_BACKGROUND, PANEL_SURFACE, DIALOG_SURFACE];

fn hex_nibble(unit: u16) -> Option<u32> {
    match unit {
        0x30..=0x39 => Some((unit - 0x30) as u32),
        0x41..=0x46 => Some((unit - 0x41 + 10) as u32),
        0x61..=0x66 => Some((unit - 0x61 + 10) as u32),
        _ => None,
    }
}

/// Parses `#RGB` or `#RRGGBB` into `0xFFRRGGBB` ; None for anything else.
pub fn accent_parse_utf16(chars: &[u16]) -> Option<u32> {
    if (chars.len() != 4 && chars.len() != 7) || chars[0] != b'#' as u16 {
        return None;
    }
    let mut rgb = 0u32;
    for &c in &chars[1..] {
        rgb = (rgb << 4) | hex_nibble(c)?;
    }
    if chars.len() == 7 {
        Some(0xFF00_0000 | rgb)
    } else {
        Some(
            0xFF00_0000
                | (((rgb >> 8) & 0xF) * 0x11_0000)
                | (((rgb >> 4) & 0xF) * 0x1100)
                | ((rgb & 0xF) * 0x11),
        )
    }
}

fn mix_argb(from: u32, to: u32, amount: f64) -> u32 {
    let blend = |shift: u32| -> u32 {
        let start = ((from >> shift) & 0xFF) as f64;
        let end = ((to >> shift) & 0xFF) as f64;
        // C# Math.Round(double) uses round-half-to-even.
        let rounded = (start + (end - start) * amount).round_ties_even() as u32;
        rounded << shift
    };
    0xFF00_0000 | blend(16) | blend(8) | blend(0)
}

fn luminance(color: u32) -> f64 {
    let linear = |shift: u32| -> f64 {
        let value = ((color >> shift) & 0xFF) as f64 / 255.0;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(16) + 0.7152 * linear(8) + 0.0722 * linear(0)
}

fn derive_accent(parsed: Option<u32>, minimum_contrast: f64, include_pills: bool) -> u32 {
    let accent = parsed.unwrap_or(ACCENT_DEFAULT);
    let mut grounds = [0.0f64; 10];
    let mut count = 0usize;
    for &surface in &ACCENT_SURFACES {
        grounds[count] = luminance(surface);
        count += 1;
        grounds[count] = luminance(mix_argb(surface, accent, ACCENT_TINT_OPACITY));
        count += 1;
    }
    if include_pills {
        for &surface in &[PAGE_BACKGROUND, PANEL_SURFACE] {
            grounds[count] = luminance(mix_argb(surface, TEXT_PRIMARY, 0.10));
            count += 1;
            grounds[count] = luminance(mix_argb(surface, TEXT_PRIMARY, 0.20));
            count += 1;
        }
    }

    for step in 0..=ACCENT_STEPS {
        let candidate = mix_argb(accent, TEXT_PRIMARY, (step as f64) / (ACCENT_STEPS as f64));
        let lum = luminance(candidate);
        let passes = grounds[..count].iter().all(|&ground| {
            (max_dotnet(lum, ground) + 0.05) / (min_dotnet(lum, ground) + 0.05) >= minimum_contrast
        });
        if passes {
            return candidate;
        }
    }
    TEXT_PRIMARY
}

pub fn accent_from_server_color(chars: Option<&[u16]>) -> u32 {
    derive_accent(chars.and_then(accent_parse_utf16), 3.0, false)
}

pub fn accent_text_from_server_color(chars: Option<&[u16]>) -> u32 {
    derive_accent(chars.and_then(accent_parse_utf16), 4.5, true)
}

/// ui-tokens `colors.accent.ink`: the light or the dark ink, whichever reads better on the accent; black when neither
/// reaches 4.5:1.
pub fn accent_ink_on(mark: u32) -> u32 {
    const LIGHT: u32 = 0xFFFF_FFFF;
    const DARK: u32 = 0xFF14_1417;
    const BLACK: u32 = 0xFF00_0000;
    let contrast = |ink: u32| {
        let (ink, mark) = (luminance(ink), luminance(mark));
        (ink.max(mark) + 0.05) / (ink.min(mark) + 0.05)
    };
    let (on_light, on_dark) = (contrast(LIGHT), contrast(DARK));
    if on_light.max(on_dark) < 4.5 {
        BLACK
    } else if on_light >= on_dark {
        LIGHT
    } else {
        DARK
    }
}

const BACKDROP_MAX_SATURATION: f64 = 0.7;
const BACKDROP_MIN_VALUE: f64 = 0.45;
const BACKDROP_MAX_VALUE: f64 = 0.8;
const BACKDROP_CONTRAST: f64 = 4.5;

/// The accent backdrop (ui-tokens.md §2.2): the accent's hue with its saturation and brightness clamped, mixed toward
/// the page colour until white text on it reaches 4.5:1.
pub fn accent_backdrop_from_server_color(chars: Option<&[u16]>) -> u32 {
    let accent = chars.and_then(accent_parse_utf16).unwrap_or(ACCENT_DEFAULT);
    let channel = |shift: u32| ((accent >> shift) & 0xFF) as f64 / 255.0;
    let (r, g, b) = (channel(16), channel(8), channel(0));
    let max = max_dotnet(r, max_dotnet(g, b));
    let range = max - min_dotnet(r, min_dotnet(g, b));
    // Hue in sixths of the circle.
    let sixths = if range == 0.0 {
        0.0
    } else if r == max {
        ((g - b) / range).rem_euclid(6.0)
    } else if g == max {
        2.0 + (b - r) / range
    } else {
        4.0 + (r - g) / range
    };
    let saturation = if max == 0.0 { 0.0 } else { range / max };
    let saturation = min_dotnet(saturation, BACKDROP_MAX_SATURATION);
    let value = clamp_dotnet(max, BACKDROP_MIN_VALUE, BACKDROP_MAX_VALUE);
    // HSV to RGB by each channel's distance from its own hue.
    let encode = |offset: f64, shift: u32| -> u32 {
        let k = (offset + sixths).rem_euclid(6.0);
        let fall = clamp_dotnet(min_dotnet(k, 4.0 - k), 0.0, 1.0);
        ((value * (1.0 - saturation * fall) * 255.0).round_ties_even() as u32) << shift
    };
    let clamped = 0xFF00_0000 | encode(5.0, 16) | encode(3.0, 8) | encode(1.0, 0);

    let white = luminance(TEXT_PRIMARY) + 0.05;
    (0..=ACCENT_STEPS)
        .map(|step| mix_argb(clamped, PAGE_BACKGROUND, step as f64 / ACCENT_STEPS as f64))
        .find(|&candidate| white / (luminance(candidate) + 0.05) >= BACKDROP_CONTRAST)
        .unwrap_or(PAGE_BACKGROUND)
}

// ---- OverlayMenuLayout ----

/// A menu's panel, and how many of its rows it shows whole when they don't all fit.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct OverlayMenuLayout {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
    pub rows_height: f64,
    pub whole_rows: i32,
    pub is_capped: bool,
}

#[inline]
fn menu_hint(cut_row_height: f64, step: f64) -> f64 {
    snap(cut_row_height / 2.0, step)
}

fn overlay_fit(
    tokens: &LayoutTokensTable,
    available: f64,
    rows: &[f64],
    has_header: bool,
    divider_height: f64,
) -> OverlayMenuLayout {
    let chrome = (if has_header {
        tokens.menu_header_height
    } else {
        0.0
    }) + 2.0 * tokens.menu_panel_padding;
    let mut sum = 0.0;
    for &h in rows {
        sum += h;
    }
    let full_height = sum + divider_height;
    let row_space = max_dotnet(0.0, available - chrome);
    if full_height <= row_space {
        return OverlayMenuLayout {
            left: 0.0,
            top: 0.0,
            width: tokens.menu_panel_width,
            height: chrome + full_height,
            rows_height: full_height,
            whole_rows: rows.len() as i32,
            is_capped: false,
        };
    }

    let step = tokens.platform.step;
    let mut whole = 0usize;
    let mut used = 0.0;
    while whole + 1 < rows.len()
        && used + rows[whole] + menu_hint(rows[whole + 1], step) <= row_space
    {
        used += rows[whole];
        whole += 1;
    }
    let cut_hint = rows.get(whole).map_or(0.0, |&h| menu_hint(h, step));
    let height = min_dotnet(row_space, used + cut_hint);
    OverlayMenuLayout {
        left: 0.0,
        top: 0.0,
        width: tokens.menu_panel_width,
        height: min_dotnet(available, chrome + height),
        rows_height: height,
        whole_rows: whole as i32,
        is_capped: true,
    }
}

pub fn overlay_for_detail(
    tokens: &LayoutTokensTable,
    opener_bottom: f64,
    row_heights: &[f64],
    has_header: bool,
    divider_height: f64,
) -> OverlayMenuLayout {
    let bottom = clamp_dotnet(
        snap(opener_bottom, tokens.platform.step),
        tokens.safe_top,
        tokens.safe_bottom,
    );
    let mut size = overlay_fit(
        tokens,
        bottom - tokens.safe_top,
        row_heights,
        has_header,
        divider_height,
    );
    size.left = tokens.menu_panel_left;
    size.top = bottom - size.height;
    size
}

pub fn overlay_for_calendar_filter(
    tokens: &LayoutTokensTable,
    opener_bottom: f64,
    row_heights: &[f64],
    has_header: bool,
) -> OverlayMenuLayout {
    let top = snap(opener_bottom + tokens.gap_small, tokens.platform.step);
    let available = tokens.safe_bottom - top;
    // One fit decides the panel's height and its rows' window. A capped list shows the count, so its header counts.
    let mut size = overlay_fit(tokens, available, row_heights, has_header, 0.0);
    if size.is_capped && !has_header {
        size = overlay_fit(tokens, available, row_heights, true, 0.0);
    }
    size.left = tokens.menu_panel_left;
    size.top = top;
    size
}

pub fn overlay_for_card(
    tokens: &LayoutTokensTable,
    card_left: f64,
    card_top: f64,
    card_width: f64,
    row_heights: &[f64],
) -> OverlayMenuLayout {
    let available = tokens.safe_bottom - tokens.safe_top;
    let mut size = overlay_fit(tokens, available, row_heights, false, 0.0);
    if size.is_capped {
        size = overlay_fit(tokens, available, row_heights, true, 0.0);
    }
    let step = tokens.platform.step;
    let right_of_card = snap(card_left + card_width + tokens.gap_medium, step);
    let left_of_card = snap(card_left - tokens.gap_medium - size.width, step);
    let last_left = tokens.content_right - size.width;
    let left = if right_of_card <= last_left {
        right_of_card
    } else {
        left_of_card
    };
    size.left = clamp_dotnet(left, tokens.content_left, last_left);
    size.top = clamp_dotnet(
        snap(card_top, step),
        tokens.safe_top,
        tokens.safe_bottom - size.height,
    );
    size
}

#[cfg(test)]
mod accent_tests;
#[cfg(test)]
mod menu_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout_tokens::{LayoutPlatform, compute};

    const XBOX: LayoutPlatform = LayoutPlatform::XBOX;

    fn utf16(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    #[test]
    fn the_ink_on_an_accent_is_the_one_that_reads_better() {
        assert_eq!(accent_ink_on(0xFF00_0000), 0xFFFF_FFFF);
        assert_eq!(accent_ink_on(0xFF1F_3A8A), 0xFFFF_FFFF);
        assert_eq!(accent_ink_on(0xFFFF_FFFF), 0xFF14_1417);
        assert_eq!(accent_ink_on(0xFFFF_D54F), 0xFF14_1417);
        // Neither of the two inks reaches 4.5:1 here.
        assert_eq!(accent_ink_on(0xFF79_7979), 0xFF00_0000);
    }

    /// The colours of ui-layout-gen.py (docs/ui), with its 20% accent-tinted surfaces.
    #[test]
    fn a_mark_is_the_first_lighter_accent_that_can_be_seen() {
        for (source, expected) in [
            (Some("#123"), 0xFF64_6F7A),
            (Some("#112233"), 0xFF64_6F7A),
            (Some("#212121"), 0xFF6F_6F6F),
            (Some("#001050"), 0xFF66_7096),
            (Some("#8a0011"), 0xFFAD_4C58),
            (Some("#fff"), 0xFFFF_FFFF),
            (Some("#E3B54B"), ACCENT_DEFAULT),
            (None, ACCENT_DEFAULT),
            (Some("#12345678"), ACCENT_DEFAULT),
            (Some("#XYZ"), ACCENT_DEFAULT),
            (Some("112233"), ACCENT_DEFAULT),
        ] {
            let units = source.map(utf16);
            let mark = accent_from_server_color(units.as_deref());
            assert_eq!(mark, expected, "{source:?}");
        }
    }

    /// `accent_set()` of the same.
    #[test]
    fn a_backdrop_keeps_the_hue_and_carries_white_text() {
        for (source, expected) in [
            (Some("#123"), 0xFF26_4C73),
            (Some("#212121"), 0xFF73_7373),
            (Some("#001050"), 0xFF22_3273),
            (Some("#8a0011"), 0xFF8A_2935),
            (Some("#fff"), 0xFF76_7677),
            (Some("#000"), 0xFF73_7373),
            (Some("#F59E0B"), 0xFF92_6E30),
            (Some("#EF4444"), 0xFFCC_3D3D),
            (Some("#64748B"), 0xFF64_748B),
            (Some("#10B981"), 0xFF2B_8568),
            (Some("#2BB3E8"), 0xFF31_7E9D),
            (Some("#E3B54B"), 0xFF89_6E31),
            (None, 0xFF89_6E31),
        ] {
            let units = source.map(utf16);
            let backdrop = accent_backdrop_from_server_color(units.as_deref());
            assert_eq!(backdrop, expected, "{source:?}");
        }
    }

    /// Colours with what C# made of them: parsed, for marks, and for text. No backdrop is too light for white text.
    #[test]
    fn any_text_gives_the_colours_it_always_gave() {
        type Row = (String, Option<String>, String, String);
        let rows = include_str!("../tests/fixtures/accents.json");
        let rows: Vec<Row> = serde_json::from_str(rows).unwrap();
        assert!(rows.len() > 200);
        let hex = |argb: u32| format!("{argb:08X}");
        for (source, parsed, mark, text) in rows {
            let units = utf16(&source);
            assert_eq!(accent_parse_utf16(&units).map(hex), parsed, "{source}");
            let units = Some(units.as_slice());
            assert_eq!(hex(accent_from_server_color(units)), mark, "{source}");
            assert_eq!(hex(accent_text_from_server_color(units)), text, "{source}");
            let backdrop = luminance(accent_backdrop_from_server_color(units));
            assert!(1.05 / (backdrop + 0.05) >= 4.5, "{source}");
        }
    }

    #[test]
    fn below_pill_menu_fits_panel_and_rows_in_one_band() {
        let tokens = compute(XBOX).unwrap();
        let rows = vec![tokens.menu_detail_row_height; 16];
        let bottom = 138.5;
        for has_header in [false, true] {
            let fit = overlay_for_calendar_filter(&tokens, bottom, &rows, has_header);
            assert!(fit.is_capped);
            // The capped list's header (its count) is inside the panel's height, and the panel ends by the safe bottom.
            let chrome = tokens.menu_header_height + 2.0 * tokens.menu_panel_padding;
            assert!((fit.height - (chrome + fit.rows_height)).abs() < 1e-9);
            assert!(fit.top + fit.height <= tokens.safe_bottom + 1e-9);
        }
        // Uncapped with a title: the header counts too; without one it doesn't.
        let short = vec![tokens.menu_row_height; 2];
        let titled = overlay_for_calendar_filter(&tokens, bottom, &short, true);
        let plain = overlay_for_calendar_filter(&tokens, bottom, &short, false);
        assert_eq!(titled.height - plain.height, tokens.menu_header_height);
    }
}
