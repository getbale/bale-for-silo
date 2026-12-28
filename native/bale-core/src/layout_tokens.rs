//! Foundation tokens and TV layout geometry from `docs/ui/ui-spec.md`.
//!
//! Ported from `src/Bale.Core/Layout/LayoutTokens.cs` (docs/rust-port.md, slice 12).
//! Computed once per platform into a fixed-layout struct so C# callers read cached values
//! with no per-property FFI calls or allocations.

pub const SYNOPSIS_LINES: i32 = 2;
pub const POSTER_ASPECT: f64 = 2.0 / 3.0;
pub const WIDE_ASPECT: f64 = 16.0 / 9.0;
pub const CAST_ASPECT: f64 = 1.0;

// Inter Variable, the bundled UI font (src/Bale.Xbox/Assets/Fonts/InterVariable.ttf), in font units
// from its head, hhea and OS/2 tables; LayoutTokensTests reads the file and checks them.
pub const INTER_UNITS_PER_EM: i32 = 2048;
pub const INTER_CAP_HEIGHT_UNITS: i32 = 1490;
pub const INTER_X_HEIGHT_UNITS: i32 = 1118;
pub const INTER_ASCENT_UNITS: i32 = 1984;
pub const INTER_DESCENT_UNITS: i32 = 494;

const INTER_CAP_HEIGHT_EM: f64 = (INTER_CAP_HEIGHT_UNITS as f64) / (INTER_UNITS_PER_EM as f64);
const INTER_X_HEIGHT_EM: f64 = (INTER_X_HEIGHT_UNITS as f64) / (INTER_UNITS_PER_EM as f64);
const INTER_ASCENT_EM: f64 = (INTER_ASCENT_UNITS as f64) / (INTER_UNITS_PER_EM as f64);
const INTER_DESCENT_EM: f64 = (INTER_DESCENT_UNITS as f64) / (INTER_UNITS_PER_EM as f64);

pub const SETTINGS_DESCRIPTION_LINES: i32 = 2;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LayoutPlatform {
    pub width: f64,
    pub height: f64,
    pub safe_side: f64,
    pub safe_top: f64,
    pub step: f64,
}

impl LayoutPlatform {
    /// `LayoutPlatform.Xbox` in C#.
    pub const XBOX: Self = Self {
        width: 960.0,
        height: 540.0,
        safe_side: 48.0,
        safe_top: 27.0,
        step: 0.5,
    };
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LayoutText {
    pub size: f64,
    pub line_height: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LayoutBand {
    pub top: f64,
    pub bottom: f64,
}

impl LayoutBand {
    pub fn height(self) -> f64 {
        self.bottom - self.top
    }

    pub fn ending_at(bottom: f64, height: f64) -> Self {
        Self {
            top: bottom - height,
            bottom,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct InfoBoxLayout {
    pub logo: LayoutBand,
    pub metadata: LayoutBand,
    pub synopsis: LayoutBand,
    pub details: LayoutBand,
    pub buttons: LayoutBand,
    pub synopsis_width: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CardSlots {
    pub minimum_width: f64,
    pub width: f64,
    pub height: f64,
    pub pitch: f64,
    pub artwork_width: f64,
    pub artwork_left_offset: f64,
    pub first_left: f64,
    pub count: i32,
    pub _pad: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FirstRowHeights {
    pub poster: f64,
    pub wide: f64,
    pub episodes: f64,
    pub cast: f64,
}

impl FirstRowHeights {
    pub fn tallest(self) -> f64 {
        max_dotnet(
            max_dotnet(self.poster, self.wide),
            max_dotnet(self.episodes, self.cast),
        )
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BackdropLayout {
    pub height: f64,
    pub opaque_through_x: f64,
    pub middle_scrim_x: f64,
    pub clear_from_x: f64,
    pub clear_through_y: f64,
    pub row_scrim_y: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LayoutTokensTable {
    pub platform: LayoutPlatform,
    pub unit: f64,

    pub loading_mark_zone: f64,
    pub loading_mark_inline: f64,
    pub loading_mark_zone_outline: f64,
    pub loading_mark_inline_outline: f64,
    pub player_start_bar_height: f64,
    pub player_start_blur: f64,
    pub player_start_logo_height: f64,
    pub app_start_bar_width: f64,
    pub app_start_bar_height: f64,
    pub app_start_wordmark_offset: f64,
    pub app_start_bar_offset: f64,

    pub safe_left: f64,
    pub safe_right: f64,
    pub safe_top: f64,
    pub safe_bottom: f64,
    pub content_left: f64,
    pub content_right: f64,
    pub content_width: f64,

    pub gap_small: f64,
    pub gap_medium: f64,
    pub gap_large: f64,
    pub caption: LayoutText,
    pub body: LayoutText,
    pub heading: LayoutText,
    pub page_title: LayoutText,
    pub dialog_title: LayoutText,

    pub button_height: f64,
    pub menu_row_height: f64,
    pub menu_detail_row_height: f64,
    pub tab_height: f64,
    pub pill_height: f64,
    pub top_bar_height: f64,
    pub top_bar_icon_size: f64,
    pub top_bar_label_gap: f64,
    pub top_bar_label_end_padding: f64,
    pub top_bar_mark_height: f64,
    pub top_bar_cursor: f64,
    pub top_bar_wordmark_shadow_blur: f64,
    pub top_bar_bottom: f64,

    pub logo_slot_max_height: f64,
    pub focus_line: f64,
    pub focus_offset: f64,
    pub focus_reach: f64,
    pub card_radius: f64,
    pub poster_radius: f64,
    pub dialog_width: f64,
    pub dialog_padding: f64,
    pub dialog_inner_width: f64,
    pub dialog_inner_max_height: f64,
    pub dialog_radius: f64,
    pub panel_radius: f64,
    pub floating_surface_shadow_offset_y: f64,
    pub floating_surface_shadow_blur: f64,
    pub pill_radius: f64,
    pub tab_radius: f64,
    pub button_radius: f64,
    pub ring_radius: f64,
    pub poster_ring_radius: f64,

    pub menu_panel_width: f64,
    pub menu_panel_padding: f64,
    pub menu_panel_inner_width: f64,
    pub menu_header_height: f64,
    pub menu_header_top_inset: f64,
    pub menu_panel_left: f64,
    pub menu_panel_bottom: f64,

    pub poster: CardSlots,
    pub wide: CardSlots,
    pub cast: CardSlots,
    pub calendar_wide: CardSlots,
    pub calendar_row_height: f64,
    pub rows: FirstRowHeights,
    pub first_row_line: f64,
    pub info_box: InfoBoxLayout,
    pub info_box_top_fade: LayoutBand,
    pub backdrop: BackdropLayout,

    pub logo_max_width: f64,
    pub backdrop_left: f64,
    pub backdrop_width: f64,
    pub progress_height: f64,
    pub progress_inset: f64,
    pub label_optical_centre_above_baseline: f64,
    pub label_box_lift: f64,
    pub button_label_margin_bottom: f64,
    pub button_icon_size: f64,
    pub watch_badge_size: f64,
    pub watch_check_size: f64,
    pub button_gap: f64,
    pub season_rail_gap: f64,
    pub heading_rail_top: f64,
    pub detail_lead_gap: f64,
    pub episode_rail_height: f64,
    pub row_header_to_viewport: f64,

    pub calendar_header_top: f64,
    pub calendar_strip_top: f64,
    pub calendar_grid_top: f64,
    pub calendar_grid_pitch: f64,
    pub calendar_day_width: f64,
    pub calendar_day_height: f64,
    pub calendar_today_width: f64,
    pub calendar_today_height: f64,
    pub calendar_today_bottom: f64,
    pub calendar_empty_icon_size: f64,
    pub calendar_picker_cell_width: f64,
    pub calendar_picker_cell_gap: f64,
    pub calendar_picker_width: f64,
    pub calendar_triangle_width: f64,
    pub calendar_triangle_height: f64,
    pub calendar_triangle_offset: f64,
    pub calendar_logo_shadow_blur: f64,

    pub grid_title_line: LayoutBand,
    pub grid_first_art_top: f64,
    pub grid_top_fade: LayoutBand,
    pub grid_second_art_top: f64,
    pub grid_row_pitch: f64,
    pub grid_row_gap: f64,

    pub person_filter_top: f64,
    pub person_first_art_top: f64,

    pub empty_message_height: f64,
    pub empty_centre_x: f64,
    pub empty_centre_y: f64,

    pub search_header_top: f64,
    pub search_field_width: f64,

    pub settings_choice_panel_width: f64,
    pub settings_category_width: f64,
    pub settings_description_height: f64,
    pub settings_subtitle_preview_height: f64,

    pub landing_viewport_height: f64,
    pub pinned_row_minimum_height: f64,

    pub az_column_width: f64,
    pub az_column_left: f64,
    pub az_column_band: LayoutBand,
    pub az_scrim_start: f64,
    pub az_chip_radius: f64,
    pub az_highlight_text: LayoutText,
    pub az_adjacent_text: LayoutText,
    pub az_near_text: LayoutText,
    pub az_rest_text: LayoutText,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayoutError {
    InvalidWidth,
    InvalidHeight,
    InvalidStep,
    InvalidSafeSide,
    InvalidSafeTop,
    NonFinite,
    TooLittleRoomForCard,
}

/// .NET `Math.Max(double, double)` semantics: NaN propagates and `+0.0` wins over `-0.0`.
#[inline]
pub fn max_dotnet(a: f64, b: f64) -> f64 {
    if a.is_nan() {
        a
    } else if b.is_nan() {
        b
    } else if a > b {
        a
    } else if b > a {
        b
    } else if a.is_sign_positive() {
        a
    } else {
        b
    }
}

/// .NET `Math.Min(double, double)` semantics: NaN propagates and `-0.0` wins over `+0.0`.
#[inline]
pub fn min_dotnet(a: f64, b: f64) -> f64 {
    if a.is_nan() {
        a
    } else if b.is_nan() {
        b
    } else if a < b {
        a
    } else if b < a {
        b
    } else if a.is_sign_negative() {
        a
    } else {
        b
    }
}

/// .NET `Math.Clamp(double, double, double)` semantics (assuming `min <= max`).
#[inline]
pub fn clamp_dotnet(value: f64, min: f64, max: f64) -> f64 {
    if value < min {
        min
    } else if value > max {
        max
    } else {
        value
    }
}

#[inline]
pub fn snap(value: f64, step: f64) -> f64 {
    (value / step).floor() * step
}

#[inline]
fn scale(units: f64, unit: f64, step: f64) -> f64 {
    snap(units * unit, step)
}

#[inline]
fn snap_to_canvas_and_unit(value: f64, unit: f64, step: f64) -> f64 {
    snap((value / unit).floor() * unit, step)
}

#[derive(Clone, Copy)]
struct FitContext {
    content_left: f64,
    content_width: f64,
    gap: f64,
    unit: f64,
    step: f64,
}

fn fit(
    ctx: FitContext,
    minimum_units: f64,
    aspect: f64,
    square_photo: bool,
) -> Result<CardSlots, LayoutError> {
    let minimum = scale(minimum_units, ctx.unit, ctx.step);
    if minimum <= 0.0 || ctx.content_width < minimum {
        return Err(LayoutError::TooLittleRoomForCard);
    }

    let count_f = ((ctx.content_width + ctx.gap) / (minimum + ctx.gap)).floor();
    if !count_f.is_finite() || count_f < 1.0 || count_f > (i32::MAX as f64) {
        return Err(LayoutError::TooLittleRoomForCard);
    }
    let count = count_f as i32;
    let width = snap(
        (ctx.content_width - ((count - 1) as f64) * ctx.gap) / (count as f64),
        ctx.step,
    );
    let height = if square_photo {
        snap_to_canvas_and_unit(width, ctx.unit, ctx.step)
    } else {
        snap(width * (1.0 / aspect), ctx.step)
    };
    let artwork_width = if square_photo { height } else { width };
    let artwork_left_offset = snap((width - artwork_width) / 2.0, ctx.step);
    let pitch = width + ctx.gap;
    let unused = ctx.content_width - ((count as f64) * width + ((count - 1) as f64) * ctx.gap);
    // An odd leftover step cannot be split exactly in the platform's authoring grid.
    let first_left = ctx.content_left + snap(unused / 2.0, ctx.step);

    Ok(CardSlots {
        minimum_width: minimum,
        width,
        height,
        pitch,
        artwork_width,
        artwork_left_offset,
        first_left,
        count,
        _pad: 0,
    })
}

pub fn fill_card_positions(first_left: f64, pitch: f64, out: &mut [f64]) {
    for (i, slot) in out.iter_mut().enumerate() {
        *slot = first_left + (i as f64) * pitch;
    }
}

pub fn dialog_button_width(
    dialog_inner_width: f64,
    gap_medium: f64,
    step: f64,
    button_count: i32,
) -> Option<f64> {
    if button_count <= 0 {
        return None;
    }
    let width = if button_count == 1 {
        snap(dialog_inner_width / 2.0, step)
    } else {
        snap(
            (dialog_inner_width - ((button_count - 1) as f64) * gap_medium) / (button_count as f64),
            step,
        )
    };
    Some(width)
}

pub fn compute(platform: LayoutPlatform) -> Result<LayoutTokensTable, LayoutError> {
    // Match the exact order of C#'s ArgumentOutOfRangeException / ArgumentException checks
    // (including .NET's sign-bit check on NaN in ThrowIfNegativeOrZero / ThrowIfNegative).
    if platform.width <= 0.0 || (platform.width.is_nan() && platform.width.is_sign_negative()) {
        return Err(LayoutError::InvalidWidth);
    }
    if platform.height <= 0.0 || (platform.height.is_nan() && platform.height.is_sign_negative()) {
        return Err(LayoutError::InvalidHeight);
    }
    if platform.step <= 0.0 || (platform.step.is_nan() && platform.step.is_sign_negative()) {
        return Err(LayoutError::InvalidStep);
    }
    if platform.safe_side < 0.0
        || (platform.safe_side.is_nan() && platform.safe_side.is_sign_negative())
    {
        return Err(LayoutError::InvalidSafeSide);
    }
    if platform.safe_top < 0.0
        || (platform.safe_top.is_nan() && platform.safe_top.is_sign_negative())
    {
        return Err(LayoutError::InvalidSafeTop);
    }
    if !platform.width.is_finite()
        || !platform.height.is_finite()
        || !platform.step.is_finite()
        || !platform.safe_side.is_finite()
        || !platform.safe_top.is_finite()
    {
        return Err(LayoutError::NonFinite);
    }

    let step = platform.step;
    let unit = platform.height / 270.0;

    let focus_line = scale(1.0, unit, step);
    let focus_offset = scale(2.0, unit, step);
    let focus_reach = focus_line + focus_offset;

    let safe_left = snap(platform.safe_side, step);
    let safe_right = snap(platform.width - platform.safe_side, step);
    let safe_top = snap(platform.safe_top, step);
    let safe_bottom = snap(platform.height - platform.safe_top, step);
    let content_left = safe_left + focus_reach;
    let content_right = safe_right - focus_reach;
    let content_width = content_right - content_left;

    let gap_small = scale(4.0, unit, step);
    let gap_medium = scale(8.0, unit, step);
    let gap_large = scale(12.0, unit, step);

    let caption = LayoutText {
        size: scale(5.0, unit, step),
        line_height: scale(8.0, unit, step),
    };
    let body = LayoutText {
        size: scale(6.0, unit, step),
        line_height: scale(8.0, unit, step),
    };
    let heading = LayoutText {
        size: scale(8.0, unit, step),
        line_height: scale(10.0, unit, step),
    };
    let page_title = LayoutText {
        size: scale(12.0, unit, step),
        line_height: scale(14.0, unit, step),
    };
    let dialog_title = LayoutText {
        size: scale(10.0, unit, step),
        line_height: scale(12.0, unit, step),
    };

    let button_height = scale(20.0, unit, step);
    let menu_row_height = button_height;
    let menu_detail_row_height = scale(24.0, unit, step);
    let tab_height = scale(14.0, unit, step);
    let pill_height = tab_height;
    let top_bar_height = tab_height;
    let top_bar_icon_size = scale(8.0, unit, step);
    let top_bar_label_gap = scale(3.0, unit, step);
    let top_bar_label_end_padding = scale(6.0, unit, step);
    let top_bar_mark_height = scale(0.75, unit, step);
    let top_bar_cursor = scale(1.0, unit, step);
    let top_bar_wordmark_shadow_blur = scale(1.5, unit, step);
    let top_bar_bottom = safe_top + top_bar_height;

    let fit_ctx = FitContext {
        content_left,
        content_width,
        gap: gap_medium,
        unit,
        step,
    };
    let poster = fit(fit_ctx, 44.0, POSTER_ASPECT, false)?;
    let wide = fit(fit_ctx, 96.0, WIDE_ASPECT, false)?;
    let cast = fit(fit_ctx, 44.0, CAST_ASPECT, true)?;
    let calendar_wide = fit(fit_ctx, 72.0, WIDE_ASPECT, false)?;

    let row_heading = heading.line_height + gap_medium;
    let row_caption = gap_small + body.line_height;
    let rows = FirstRowHeights {
        poster: row_heading + poster.height + row_caption,
        wide: row_heading + wide.height + row_caption,
        episodes: tab_height + gap_medium + wide.height + row_caption,
        cast: row_heading + cast.height + row_caption + caption.line_height,
    };
    let calendar_row_height =
        row_heading + calendar_wide.height + row_caption + caption.line_height;
    let first_row_line = safe_bottom - rows.tallest();

    let buttons = LayoutBand::ending_at(first_row_line - gap_large, button_height);
    let details = LayoutBand::ending_at(buttons.top - gap_medium, body.line_height);
    let synopsis = LayoutBand::ending_at(
        details.top - gap_small,
        (SYNOPSIS_LINES as f64) * body.line_height,
    );
    let metadata = LayoutBand::ending_at(synopsis.top - gap_small, body.line_height);
    let logo_bottom = metadata.top - gap_medium;
    let logo_available = logo_bottom - (top_bar_bottom + gap_medium);
    let logo_height =
        snap_to_canvas_and_unit(clamp_dotnet(logo_available, 0.0, 40.0 * unit), unit, step);
    let info_box = InfoBoxLayout {
        logo: LayoutBand::ending_at(logo_bottom, logo_height),
        metadata,
        synopsis,
        details,
        buttons,
        synopsis_width: snap(content_width / 2.0, step),
    };
    let info_box_top_fade = LayoutBand {
        top: top_bar_bottom,
        bottom: info_box.logo.top,
    };

    let backdrop = BackdropLayout {
        height: first_row_line + 4.0 * gap_medium,
        opaque_through_x: content_left + snap(content_width / 4.0, step),
        middle_scrim_x: content_left + snap(content_width / 2.0, step),
        clear_from_x: content_left + snap(3.0 * content_width / 4.0, step),
        clear_through_y: details.top,
        row_scrim_y: first_row_line,
    };

    let loading_mark_zone = 20.0 * unit;
    let loading_mark_inline = 8.0 * unit;
    let loading_mark_zone_outline = unit;
    let loading_mark_inline_outline =
        max_dotnet(unit / 2.0, snap(loading_mark_inline / 20.0, step));

    let player_start_bar_height = 2.0 * unit;
    let player_start_blur = 4.0 * unit;
    let player_start_logo_height = 40.0 * unit;

    let app_start_bar_width = 48.0 * unit;
    let app_start_bar_height = unit;
    let app_start_wordmark_offset = 8.0 * unit;
    let app_start_bar_offset = 16.0 * unit;

    let logo_max_width = snap(content_width * 0.4, step);
    let backdrop_left = backdrop.opaque_through_x;
    let backdrop_width = platform.width - backdrop_left;
    let progress_height = scale(1.5, unit, step);
    let progress_inset = gap_medium;

    let label_optical_centre_above_baseline =
        (INTER_CAP_HEIGHT_EM + INTER_X_HEIGHT_EM) / 4.0 * body.size;
    let label_box_lift = ((INTER_ASCENT_EM - INTER_DESCENT_EM) / 2.0
        - (INTER_CAP_HEIGHT_EM + INTER_X_HEIGHT_EM) / 4.0)
        * body.size;
    let button_label_margin_bottom = snap(2.0 * label_box_lift, step);
    let button_icon_size = body.size;
    let watch_badge_size = scale(10.0, unit, step);
    let watch_check_size = body.size;
    let button_gap = gap_small;
    let season_rail_gap = gap_medium - focus_reach;
    let row_header_to_viewport = gap_medium - focus_reach;
    let heading_rail_top = heading.line_height + row_header_to_viewport;
    let detail_lead_gap = first_row_line - info_box.buttons.bottom;
    let episode_rail_height = focus_reach + wide.height + gap_small + body.line_height;

    let calendar_day_height = tab_height + gap_small;
    let calendar_header_top = top_bar_bottom + gap_medium;
    let calendar_strip_top = calendar_header_top + tab_height + gap_small;
    let calendar_grid_top = calendar_strip_top + calendar_day_height + gap_large;
    let calendar_grid_pitch =
        wide.height + gap_small + body.line_height + caption.line_height + gap_medium;
    let calendar_day_width = scale(14.0, unit, step) + 2.0 * scale(6.0, unit, step);
    let calendar_today_width = scale(6.0, unit, step);
    let calendar_today_height = scale(0.75, unit, step);
    let calendar_today_bottom = scale(1.5, unit, step);
    let calendar_empty_icon_size = scale(12.0, unit, step);
    let calendar_picker_cell_width = scale(18.0, unit, step);
    let calendar_picker_cell_gap = scale(2.0, unit, step);
    let calendar_picker_width =
        7.0 * calendar_picker_cell_width + 6.0 * calendar_picker_cell_gap + 2.0 * gap_small;
    let calendar_triangle_width = 3.6 * unit;
    let calendar_triangle_height = scale(2.0, unit, step);
    let calendar_triangle_offset = unit / 3.0;
    let calendar_logo_shadow_blur = 1.5 * unit;

    let logo_slot_max_height = scale(40.0, unit, step);
    let card_radius = scale(6.0, unit, step);
    let poster_radius = scale(3.0, unit, step);
    let dialog_width = snap(content_width / 2.0, step);
    let dialog_padding = gap_large;
    let dialog_inner_width = dialog_width - 2.0 * dialog_padding;
    let dialog_inner_max_height = safe_bottom - safe_top - 2.0 * dialog_padding;
    let dialog_radius = scale(8.0, unit, step);
    let panel_radius = dialog_radius;
    let floating_surface_shadow_offset_y = scale(6.0, unit, step);
    let floating_surface_shadow_blur = scale(20.0, unit, step);
    let pill_radius = snap(pill_height / 2.0, step);
    let tab_radius = tab_height / 2.0;
    let button_radius = snap(button_height / 2.0, step);
    let ring_radius = card_radius + focus_offset;
    let poster_ring_radius = poster_radius + focus_offset;

    let menu_panel_width = scale(128.0, unit, step);
    let menu_panel_padding = gap_small;
    let menu_panel_inner_width = menu_panel_width - 2.0 * menu_panel_padding;
    let menu_header_height = heading.line_height + gap_medium;
    let menu_header_top_inset = gap_small / 2.0;
    let menu_panel_left = content_right - menu_panel_width;
    let menu_panel_bottom = info_box.buttons.bottom;

    let grid_title_line = LayoutBand::ending_at(info_box.logo.bottom, page_title.line_height);
    let grid_first_art_top = grid_title_line.bottom + gap_large;
    let grid_top_fade = LayoutBand {
        top: grid_title_line.bottom,
        bottom: grid_first_art_top,
    };
    let grid_second_art_top = first_row_line + heading.line_height + gap_medium;
    let grid_row_pitch = grid_second_art_top - grid_first_art_top;
    let grid_row_gap = grid_row_pitch - (poster.height + gap_small + body.line_height);

    let person_filter_top = first_row_line - (pill_height - heading.line_height) / 2.0;
    let person_first_art_top = first_row_line + heading.line_height + gap_medium;

    let empty_message_height = heading.line_height + gap_small + caption.line_height;
    let empty_centre_x = platform.width / 2.0;
    let empty_centre_y = platform.height / 2.0;
    let search_header_top = top_bar_bottom + gap_large;
    let search_field_width = snap(content_width / 2.0, step);

    let settings_choice_panel_width = snap(content_width / 3.0, step);
    let settings_category_width = content_width / 4.0;
    let settings_description_height = (SETTINGS_DESCRIPTION_LINES as f64) * caption.line_height;
    let settings_subtitle_preview_height = 2.0 * button_height;

    let landing_viewport_height = platform.height - first_row_line;
    let pinned_row_minimum_height = landing_viewport_height - gap_medium;

    let az_column_width = scale(20.0, unit, step);
    let az_column_left = content_right - az_column_width;
    let az_column_band = LayoutBand {
        top: grid_first_art_top,
        bottom: safe_bottom,
    };
    let az_scrim_index = (poster.count - 2).max(0);
    let az_scrim_start = poster.first_left + (az_scrim_index as f64) * poster.pitch;
    let az_chip_radius = scale(7.0, unit, step);
    let az_highlight_text = LayoutText {
        size: scale(12.0, unit, step),
        line_height: scale(14.0, unit, step),
    };
    let az_adjacent_text = LayoutText {
        size: scale(8.0, unit, step),
        line_height: scale(10.0, unit, step),
    };
    let az_near_text = LayoutText {
        size: scale(6.0, unit, step),
        line_height: scale(8.0, unit, step),
    };
    let az_rest_text = LayoutText {
        size: scale(5.0, unit, step),
        line_height: scale(5.0, unit, step),
    };

    Ok(LayoutTokensTable {
        platform,
        unit,
        loading_mark_zone,
        loading_mark_inline,
        loading_mark_zone_outline,
        loading_mark_inline_outline,
        player_start_bar_height,
        player_start_blur,
        player_start_logo_height,
        app_start_bar_width,
        app_start_bar_height,
        app_start_wordmark_offset,
        app_start_bar_offset,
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
        dialog_inner_max_height,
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
        menu_header_top_inset,
        menu_panel_left,
        menu_panel_bottom,
        poster,
        wide,
        cast,
        calendar_wide,
        calendar_row_height,
        rows,
        first_row_line,
        info_box,
        info_box_top_fade,
        backdrop,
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
        season_rail_gap,
        heading_rail_top,
        detail_lead_gap,
        episode_rail_height,
        row_header_to_viewport,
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
        calendar_triangle_width,
        calendar_triangle_height,
        calendar_triangle_offset,
        calendar_logo_shadow_blur,
        grid_title_line,
        grid_first_art_top,
        grid_top_fade,
        grid_second_art_top,
        grid_row_pitch,
        grid_row_gap,
        person_filter_top,
        person_first_art_top,
        empty_message_height,
        empty_centre_x,
        empty_centre_y,
        search_header_top,
        search_field_width,
        settings_choice_panel_width,
        settings_category_width,
        settings_description_height,
        settings_subtitle_preview_height,
        landing_viewport_height,
        pinned_row_minimum_height,
        az_column_width,
        az_column_left,
        az_column_band,
        az_scrim_start,
        az_chip_radius,
        az_highlight_text,
        az_adjacent_text,
        az_near_text,
        az_rest_text,
    })
}

#[cfg(test)]
mod formula_tests;
#[cfg(test)]
mod rule_tests;
#[cfg(test)]
mod spec_tests;
#[cfg(test)]
pub(crate) mod test_spec;

#[cfg(test)]
mod tests {
    use super::*;

    const XBOX: LayoutPlatform = LayoutPlatform::XBOX;

    const TVOS: LayoutPlatform = LayoutPlatform {
        width: 1920.0,
        height: 1080.0,
        safe_side: 80.0,
        safe_top: 60.0,
        step: 1.0,
    };

    const ROKU: LayoutPlatform = LayoutPlatform {
        width: 1920.0,
        height: 1080.0,
        safe_side: 96.0,
        safe_top: 54.0,
        step: 3.0,
    };

    #[test]
    fn xbox_matches_generator_values() {
        let t = compute(XBOX).unwrap();
        assert_eq!(t.unit, 2.0);
        assert_eq!(t.content_left, 54.0);
        assert_eq!(t.content_right, 906.0);
        assert_eq!(t.first_row_line, 314.5);
        assert_eq!(t.poster.count, 8);
        assert_eq!(t.poster.width, 92.5);
        assert_eq!(t.poster.height, 138.5);
        assert_eq!(t.wide.count, 4);
        assert_eq!(t.wide.width, 201.0);
        assert_eq!(t.wide.height, 113.0);
        assert_eq!(t.cast.height, 92.0);
        assert_eq!(t.calendar_wide.count, 5);
        assert_eq!(t.az_scrim_start, 705.0);
        assert_eq!(t.label_optical_centre_above_baseline, 3.8203125);
        assert_eq!(t.label_box_lift, 0.544921875);
        assert_eq!(t.button_label_margin_bottom, 1.0);
    }

    #[test]
    fn tvos_and_roku_match_generator_values() {
        let tvos = compute(TVOS).unwrap();
        assert_eq!(tvos.unit, 4.0);
        assert_eq!(tvos.first_row_line, 617.0);
        assert_eq!(tvos.poster.width, 189.0);
        assert_eq!(tvos.poster.height, 283.0);

        let roku = compute(ROKU).unwrap();
        assert_eq!(roku.unit, 4.0);
        assert_eq!(roku.first_row_line, 633.0);
        assert_eq!(roku.poster.width, 186.0);
        assert_eq!(roku.poster.height, 279.0);
        assert_eq!(roku.poster.first_left, 111.0);
    }

    #[test]
    fn validates_platform_inputs() {
        assert_eq!(
            compute(LayoutPlatform { width: 0.0, ..XBOX }),
            Err(LayoutError::InvalidWidth)
        );
        assert_eq!(
            compute(LayoutPlatform {
                height: -1.0,
                ..XBOX
            }),
            Err(LayoutError::InvalidHeight)
        );
        assert_eq!(
            compute(LayoutPlatform { step: 0.0, ..XBOX }),
            Err(LayoutError::InvalidStep)
        );
        assert_eq!(
            compute(LayoutPlatform {
                safe_side: -1.0,
                ..XBOX
            }),
            Err(LayoutError::InvalidSafeSide)
        );
        assert_eq!(
            compute(LayoutPlatform {
                safe_top: -1.0,
                ..XBOX
            }),
            Err(LayoutError::InvalidSafeTop)
        );
        assert_eq!(
            compute(LayoutPlatform {
                width: f64::NAN,
                ..XBOX
            }),
            Err(LayoutError::NonFinite)
        );
        assert_eq!(
            compute(LayoutPlatform {
                width: -f64::NAN,
                ..XBOX
            }),
            Err(LayoutError::InvalidWidth)
        );
        assert_eq!(
            compute(LayoutPlatform {
                width: 100.0,
                ..XBOX
            }),
            Err(LayoutError::TooLittleRoomForCard)
        );
    }

    #[test]
    fn dialog_button_width_matches_spec() {
        let t = compute(XBOX).unwrap();
        assert_eq!(
            dialog_button_width(t.dialog_inner_width, t.gap_medium, XBOX.step, 1),
            Some(189.0)
        );
        assert_eq!(
            dialog_button_width(t.dialog_inner_width, t.gap_medium, XBOX.step, 2),
            Some(181.0)
        );
        assert_eq!(
            dialog_button_width(t.dialog_inner_width, t.gap_medium, XBOX.step, 3),
            Some(115.0)
        );
        assert_eq!(
            dialog_button_width(t.dialog_inner_width, t.gap_medium, XBOX.step, 0),
            None
        );
    }
}
