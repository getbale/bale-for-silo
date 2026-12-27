//! Pure TV layout helpers ported from `src/Bale.Core/Layout/` (docs/rust-port.md, slice 12):
//! - `AccentMark`: 3:1 non-text and 4.5:1 text accent color derivation against UI surfaces
//! - `EdgeFadeMask` / `EdgeRamp`: linear edge-fade opacity masks for scrolling viewports
//! - `OverlayMenuLayout` / `OverlayMenuViewport`: detail, calendar-filter and card menu placement & scrolling
//! - `AzColumnLayout`: gapless vertically centred 28-entry magnified A–Z column
//! - `TopBarTabState` / `TopBarLayout`: top-bar tab state, destination mapping, widths and mark geometry

use crate::layout_tokens::{
    INTER_ASCENT_UNITS, INTER_DESCENT_UNITS, INTER_UNITS_PER_EM, LayoutBand, LayoutText,
    LayoutTokensTable, clamp_dotnet, max_dotnet, min_dotnet, snap,
};

// ---- AccentMark ----

const PAGE_BACKGROUND: u32 = 0xFF0C_0D10;
const TEXT_PRIMARY: u32 = 0xFFFF_FFFF;
const ACCENT_DEFAULT: u32 = 0xFFE3_B54B;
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

/// Parses `#RGB` or `#RRGGBB` into `0xFFRRGGBB` (matching `AccentMark.Parse`).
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

// ---- EdgeFadeMask ----

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NativeEdgeRamp {
    pub opaque: f64,
    pub clear: f64,
    pub band_start: f64,
    pub band_end: f64,
    pub has_value: u8,
    pub _pad: [u8; 7],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NativeEdgeFadeMask {
    pub extent: f64,
    pub start: NativeEdgeRamp,
    pub end: NativeEdgeRamp,
    pub vertical: u8,
    pub _pad: [u8; 7],
}

pub fn edge_ramp_opacity(opaque: f64, clear: f64, position: f64) -> f64 {
    let length = (opaque - clear).abs();
    if length == 0.0 {
        1.0
    } else {
        clamp_dotnet((position - clear) / (opaque - clear), 0.0, 1.0)
    }
}

pub fn edge_fade_opacity(mask: &NativeEdgeFadeMask, position: f64) -> f64 {
    if mask.start.has_value != 0 && position < mask.start.band_end {
        return edge_ramp_opacity(mask.start.opaque, mask.start.clear, position);
    }
    if mask.end.has_value != 0 && position > mask.end.band_start {
        return edge_ramp_opacity(mask.end.opaque, mask.end.clear, position);
    }
    1.0
}

fn build_ramp(opaque: f64, clear: f64, origin: f64, extent: f64) -> NativeEdgeRamp {
    let o = opaque - origin;
    let c = clear - origin;
    let start = max_dotnet(0.0, min_dotnet(o, c));
    let end = min_dotnet(extent, max_dotnet(o, c));
    if end > start {
        NativeEdgeRamp {
            opaque: o,
            clear: c,
            band_start: start,
            band_end: end,
            has_value: 1,
            _pad: [0; 7],
        }
    } else {
        NativeEdgeRamp::default()
    }
}

fn edge_fade_along(
    vertical: bool,
    origin: f64,
    length: f64,
    safe_start: f64,
    safe_end: f64,
    edge: f64,
) -> NativeEdgeFadeMask {
    let extent = max_dotnet(0.0, length);
    NativeEdgeFadeMask {
        extent,
        start: build_ramp(safe_start, 0.0, origin, extent),
        end: build_ramp(safe_end, edge, origin, extent),
        vertical: u8::from(vertical),
        _pad: [0; 7],
    }
}

pub fn edge_fade_for_row(tokens: &LayoutTokensTable, left: f64, width: f64) -> NativeEdgeFadeMask {
    edge_fade_along(
        false,
        left,
        width,
        tokens.safe_left,
        tokens.safe_right,
        tokens.platform.width,
    )
}

pub fn edge_fade_for_grid(
    tokens: &LayoutTokensTable,
    top: f64,
    height: f64,
    aligned_grid: bool,
) -> NativeEdgeFadeMask {
    if !aligned_grid {
        edge_fade_along(
            true,
            top,
            height,
            tokens.safe_top,
            tokens.safe_bottom,
            tokens.platform.height,
        )
    } else {
        edge_fade_for_grid_band(tokens, top, height, tokens.grid_top_fade)
    }
}

pub fn edge_fade_for_grid_band(
    tokens: &LayoutTokensTable,
    top: f64,
    height: f64,
    top_fade: LayoutBand,
) -> NativeEdgeFadeMask {
    let extent = max_dotnet(0.0, height);
    NativeEdgeFadeMask {
        extent,
        start: build_ramp(top_fade.bottom, top_fade.top, top, extent),
        end: build_ramp(tokens.safe_bottom, tokens.platform.height, top, extent),
        vertical: 1,
        _pad: [0; 7],
    }
}

// ---- OverlayMenuLayout ----

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NativeOverlayMenuLayout {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
    pub rows_height: f64,
    pub whole_rows: i32,
    pub is_capped: u8,
    pub _pad: [u8; 3],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NativeOverlayMenuViewport {
    pub offset: f64,
    pub height: f64,
    pub hint_above: f64,
    pub hint_below: f64,
    pub first_row: i32,
    pub _pad: i32,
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
) -> NativeOverlayMenuLayout {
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
        return NativeOverlayMenuLayout {
            left: 0.0,
            top: 0.0,
            width: tokens.menu_panel_width,
            height: chrome + full_height,
            rows_height: full_height,
            whole_rows: rows.len() as i32,
            is_capped: 0,
            _pad: [0; 3],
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
    NativeOverlayMenuLayout {
        left: 0.0,
        top: 0.0,
        width: tokens.menu_panel_width,
        height: min_dotnet(available, chrome + height),
        rows_height: height,
        whole_rows: whole as i32,
        is_capped: 1,
        _pad: [0; 3],
    }
}

pub fn overlay_for_detail(
    tokens: &LayoutTokensTable,
    opener_bottom: f64,
    row_heights: &[f64],
    has_header: bool,
    divider_height: f64,
) -> NativeOverlayMenuLayout {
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
) -> NativeOverlayMenuLayout {
    let top = snap(opener_bottom + tokens.gap_small, tokens.platform.step);
    let available = tokens.safe_bottom - top;
    // One fit decides the panel's height and its rows' window. A capped list shows the count, so its header counts.
    let mut size = overlay_fit(tokens, available, row_heights, has_header, 0.0);
    if size.is_capped != 0 && !has_header {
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
) -> NativeOverlayMenuLayout {
    let available = tokens.safe_bottom - tokens.safe_top;
    let mut size = overlay_fit(tokens, available, row_heights, false, 0.0);
    if size.is_capped != 0 {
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

pub fn overlay_viewport(
    is_capped: bool,
    rows_height: f64,
    step: f64,
    row_heights: &[f64],
    previous_first: i32,
    focused_row: i32,
) -> NativeOverlayMenuViewport {
    if !is_capped || row_heights.is_empty() {
        return NativeOverlayMenuViewport {
            offset: 0.0,
            height: rows_height,
            hint_above: 0.0,
            hint_below: 0.0,
            first_row: 0,
            _pad: 0,
        };
    }

    let count = row_heights.len() as i32;
    let frame = rows_height;
    let above = |first: i32| -> f64 {
        if first > 0 {
            menu_hint(row_heights[(first - 1) as usize], step)
        } else {
            0.0
        }
    };
    let below = |last: i32| -> f64 {
        if last < count - 1 {
            menu_hint(row_heights[(last + 1) as usize], step)
        } else {
            0.0
        }
    };
    let rows_sum = |first: i32, last: i32| -> f64 {
        let mut sum = 0.0;
        let mut i = first;
        while i <= last {
            sum += row_heights[i as usize];
            i += 1;
        }
        sum
    };
    let extent =
        |first: i32, last: i32| -> f64 { above(first) + rows_sum(first, last) + below(last) };
    let last_from = |first: i32| -> i32 {
        let mut last = first;
        while last + 1 < count && extent(first, last + 1) <= frame {
            last += 1;
        }
        last
    };
    let first_to = |last: i32| -> i32 {
        let mut first = last;
        while first > 0 && extent(first - 1, last) <= frame {
            first -= 1;
        }
        first
    };

    let last_first = first_to(count - 1);
    let focused = focused_row.clamp(0, count - 1);
    let mut start = previous_first.clamp(0, last_first);
    if focused < start {
        start = focused;
    } else if focused > last_from(start) {
        start = first_to(focused);
    }
    start = start.clamp(0, last_first);
    let end = last_from(start);
    let above_h = above(start);
    NativeOverlayMenuViewport {
        offset: rows_sum(0, start - 1) - above_h,
        height: extent(start, end),
        hint_above: above_h,
        hint_below: below(end),
        first_row: start,
        _pad: 0,
    }
}

// ---- AzColumnLayout ----

pub const AZ_ENTRY_COUNT: usize = 28;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NativeAzColumnRow {
    pub top: f64,
    pub text: LayoutText,
}

pub fn az_column_rows(
    tokens: &LayoutTokensTable,
    highlight: i32,
    out: &mut [NativeAzColumnRow; AZ_ENTRY_COUNT],
) -> bool {
    if highlight < 0 || highlight >= AZ_ENTRY_COUNT as i32 {
        return false;
    }
    let mut height = 0.0;
    for (index, row) in out.iter_mut().enumerate() {
        let text = match (index as i32 - highlight).abs() {
            0 => tokens.az_highlight_text,
            1 => tokens.az_adjacent_text,
            2 => tokens.az_near_text,
            _ => tokens.az_rest_text,
        };
        *row = NativeAzColumnRow { top: height, text };
        height += text.line_height;
    }

    let band = tokens.az_column_band;
    // Snap the centred stack to the platform grid (ui-spec §2.3 rule 6).
    let top = snap(
        band.top + (band.height() - height) / 2.0,
        tokens.platform.step,
    );
    for row in out.iter_mut() {
        row.top += top;
    }
    true
}

// ---- TopBarTab / TopBarTabState / TopBarLayout ----

const TOP_BAR_PILL_REST_OPACITY: f64 = 0.35;
const TOP_BAR_PILL_FOCUSED_OPACITY: f64 = 0.70;
const TOP_BAR_CURRENT_PILL_REST_OPACITY: f64 = 0.45;
const TOP_BAR_CURRENT_PILL_FOCUSED_OPACITY: f64 = 0.90;
const TOP_BAR_OTHER_LABEL_REST_OPACITY: f64 = 0.35;
const TOP_BAR_OTHER_LABEL_FOCUSED_OPACITY: f64 = 1.0;

pub const TOP_BAR_GLYPH_GRID: f64 = 24.0;

pub const TOP_BAR_TAB_SEARCH: i32 = 0;
pub const TOP_BAR_TAB_HOME: i32 = 1;
pub const TOP_BAR_TAB_MOVIES: i32 = 2;
pub const TOP_BAR_TAB_SERIES: i32 = 3;
pub const TOP_BAR_TAB_MUSIC: i32 = 4;
pub const TOP_BAR_TAB_AUDIOBOOKS: i32 = 5;
pub const TOP_BAR_TAB_MIXED: i32 = 6;
pub const TOP_BAR_TAB_FOR_YOU: i32 = 7;
pub const TOP_BAR_TAB_CALENDAR: i32 = 8;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NativeTopBarTabState {
    pub pill_opacity: f64,
    pub icon_opacity: f64,
    pub current: u8,
    pub expanded: u8,
    pub _pad: [u8; 6],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NativeTopBarMark {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

pub fn top_bar_tab_state_resolve(
    tab: i32,
    current: Option<i32>,
    focused: Option<i32>,
    bar_focused: bool,
) -> NativeTopBarTabState {
    let selected = current == Some(tab);
    let fill = match (selected, bar_focused) {
        (true, true) => TOP_BAR_CURRENT_PILL_FOCUSED_OPACITY,
        (true, false) => TOP_BAR_CURRENT_PILL_REST_OPACITY,
        (false, true) => TOP_BAR_PILL_FOCUSED_OPACITY,
        (false, false) => TOP_BAR_PILL_REST_OPACITY,
    };
    let icon = if selected || bar_focused {
        TOP_BAR_OTHER_LABEL_FOCUSED_OPACITY
    } else {
        TOP_BAR_OTHER_LABEL_REST_OPACITY
    };
    NativeTopBarTabState {
        pill_opacity: fill,
        icon_opacity: icon,
        current: u8::from(selected),
        expanded: u8::from(focused == Some(tab)),
        _pad: [0; 6],
    }
}

fn eq_ascii_utf16(chars: &[u16], literal: &[u8]) -> bool {
    chars.len() == literal.len()
        && chars
            .iter()
            .zip(literal.iter())
            .all(|(&u, &b)| u == b as u16)
}

pub fn top_bar_destination(page: Option<&[u16]>, library: Option<i32>) -> i32 {
    if let Some(p) = page {
        if eq_ascii_utf16(p, b"search") {
            return TOP_BAR_TAB_SEARCH;
        }
        if eq_ascii_utf16(p, b"foryou") {
            return TOP_BAR_TAB_FOR_YOU;
        }
        if eq_ascii_utf16(p, b"calendar") {
            return TOP_BAR_TAB_CALENDAR;
        }
    }
    match library {
        Some(0) => TOP_BAR_TAB_MOVIES,
        Some(1) => TOP_BAR_TAB_SERIES,
        Some(2) => TOP_BAR_TAB_MUSIC,
        Some(3) => TOP_BAR_TAB_AUDIOBOOKS,
        None => TOP_BAR_TAB_HOME,
        Some(_) => TOP_BAR_TAB_MIXED,
    }
}

pub fn top_bar_icon_inset(tokens: &LayoutTokensTable) -> f64 {
    (tokens.top_bar_height - tokens.top_bar_icon_size) / 2.0
}

pub fn top_bar_label_left(tokens: &LayoutTokensTable) -> f64 {
    top_bar_icon_inset(tokens) + tokens.top_bar_icon_size + tokens.top_bar_label_gap
}

pub fn top_bar_width(tokens: &LayoutTokensTable, expanded: bool, label_width: f64) -> f64 {
    if expanded {
        top_bar_label_left(tokens) + label_width + tokens.top_bar_label_end_padding
    } else {
        tokens.top_bar_height
    }
}

pub fn top_bar_mark(
    tokens: &LayoutTokensTable,
    expanded: bool,
    label_width: f64,
) -> NativeTopBarMark {
    let icon_unit = tokens.top_bar_icon_size / TOP_BAR_GLYPH_GRID;
    let height = tokens.top_bar_mark_height;
    let ink_bottom = if expanded {
        (tokens.top_bar_height
            + tokens.body.size * ((INTER_ASCENT_UNITS - INTER_DESCENT_UNITS) as f64)
                / (INTER_UNITS_PER_EM as f64))
            / 2.0
    } else {
        top_bar_icon_inset(tokens) + 22.0 * icon_unit
    };
    NativeTopBarMark {
        x: if expanded {
            top_bar_label_left(tokens)
        } else {
            top_bar_icon_inset(tokens) + 4.0 * icon_unit
        },
        y: (ink_bottom + tokens.top_bar_height - height) / 2.0,
        width: if expanded {
            label_width
        } else {
            16.0 * icon_unit
        },
        height,
    }
}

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

    #[test]
    fn accent_mark_matches_spec_examples() {
        assert_eq!(accent_from_server_color(Some(&utf16("#123"))), 0xFF64_6F7A);
        assert_eq!(
            accent_from_server_color(Some(&utf16("#112233"))),
            0xFF64_6F7A
        );
        assert_eq!(
            accent_from_server_color(Some(&utf16("#212121"))),
            0xFF6F_6F6F
        );
        assert_eq!(
            accent_from_server_color(Some(&utf16("#001050"))),
            0xFF66_7096
        );
        assert_eq!(
            accent_from_server_color(Some(&utf16("#8a0011"))),
            0xFFAD_4C58
        );
        assert_eq!(accent_from_server_color(Some(&utf16("#fff"))), 0xFFFF_FFFF);
        assert_eq!(
            accent_from_server_color(Some(&utf16("#E3B54B"))),
            ACCENT_DEFAULT
        );
        assert_eq!(accent_from_server_color(None), ACCENT_DEFAULT);
        assert_eq!(
            accent_from_server_color(Some(&utf16("#XYZ"))),
            ACCENT_DEFAULT
        );
    }

    #[test]
    fn below_pill_menu_fits_panel_and_rows_in_one_band() {
        let tokens = compute(XBOX).unwrap();
        let rows = vec![tokens.menu_detail_row_height; 16];
        let bottom = 138.5;
        for has_header in [false, true] {
            let fit = overlay_for_calendar_filter(&tokens, bottom, &rows, has_header);
            assert_eq!(fit.is_capped, 1);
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

    #[test]
    fn edge_fade_and_az_and_top_bar_match_xbox() {
        let t = compute(XBOX).unwrap();
        let row = edge_fade_for_row(&t, 0.0, XBOX.width);
        assert_eq!(row.start.has_value, 1);
        assert_eq!(row.start.opaque, 48.0);
        assert_eq!(row.start.clear, 0.0);
        assert_eq!(edge_fade_opacity(&row, 24.0), 0.5);

        let mut az = [NativeAzColumnRow::default(); AZ_ENTRY_COUNT];
        assert!(az_column_rows(&t, 14, &mut az));
        assert_eq!(az[0].top, 172.5);

        assert_eq!(top_bar_icon_inset(&t), 6.0);
        assert_eq!(top_bar_width(&t, false, 51.0), 28.0);
        assert_eq!(top_bar_width(&t, true, 51.0), 91.0);
    }
}
