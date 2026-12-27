//! Where a menu goes, and how large it is (ui-components.md B.3).

use bale_core::layout_helpers::{
    NativeOverlayMenuLayout, overlay_for_calendar_filter, overlay_for_card, overlay_for_detail,
};
use bale_core::layout_tokens::snap;

use super::layout::TOKENS;

/// Black over the page under a menu.
pub const MENU_SCRIM: f32 = 0.40;

/// Where a menu opens. In the window's units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Spot {
    /// Over a button of a title's page, whose bottom this is.
    Button { bottom: f32 },
    /// Under a pill, whose bottom this is.
    Under { bottom: f32 },
    /// Beside Customize Home's rows, from this height on, as low as the list allows.
    BesideRows { top: f32 },
    /// Beside a card, from the top of its art on.
    Card { left: f32, top: f32, width: f32 },
}

impl Spot {
    /// Under the title line's pills.
    pub fn under_title_line() -> Self {
        let bottom = TOKENS.info_box.logo.bottom as f32;
        Self::Under { bottom }
    }

    /// Customize Home's panel lies beside the page's own list, which stays as bright as it was.
    pub fn is_beside_rows(self) -> bool {
        matches!(self, Self::BesideRows { .. })
    }
}

/// The heights of a menu's rows at this spot: one line, or two with a value.
pub fn row_height(spot: Spot, is_heading: bool, has_value: bool) -> f64 {
    let tokens = &*TOKENS;
    match (spot.is_beside_rows(), is_heading, has_value) {
        (true, true, _) => heading_height(),
        (true, false, false) => tokens.button_height,
        (_, _, true) => tokens.menu_detail_row_height,
        (false, _, false) => tokens.menu_row_height,
    }
}

pub fn heading_height() -> f64 {
    TOKENS.caption.line_height + 2.0 * TOKENS.gap_small
}

/// The padding round a menu's rows.
pub fn menu_padding(spot: Spot) -> f64 {
    if spot.is_beside_rows() {
        TOKENS.gap_small
    } else {
        TOKENS.menu_panel_padding
    }
}

/// A menu's panel, as large as its rows need and its spot allows.
pub fn menu_panel(
    spot: Spot,
    rows: &[f64],
    has_title: bool,
    has_divider: bool,
) -> NativeOverlayMenuLayout {
    let tokens = &*TOKENS;
    match spot {
        Spot::Button { bottom } => {
            let divider = if has_divider { tokens.gap_small } else { 0.0 };
            overlay_for_detail(tokens, bottom.into(), rows, true, divider)
        }
        Spot::Under { bottom } => {
            overlay_for_calendar_filter(tokens, bottom.into(), rows, has_title)
        }
        Spot::BesideRows { top } => beside_rows(top.into(), rows),
        Spot::Card { left, top, width } => {
            overlay_for_card(tokens, left.into(), top.into(), width.into(), rows)
        }
    }
}

/// Of Customize Home's list.
fn list_band() -> (f64, f64) {
    let tokens = &*TOKENS;
    let bottom = tokens.safe_bottom - tokens.caption.line_height - tokens.gap_medium;
    (tokens.grid_first_art_top, bottom)
}

/// The width of the options beside Customize Home's rows, in units.
const OPTIONS_UNITS: f64 = 120.0;

/// The fit is a menu's over a button; the list's band and the smaller padding are moved to where that one starts.
fn beside_rows(top: f64, rows: &[f64]) -> NativeOverlayMenuLayout {
    let tokens = &*TOKENS;
    let (list_top, list_bottom) = list_band();
    let less_padding = 2.0 * (tokens.menu_panel_padding - tokens.gap_small);
    let room = tokens.safe_top + list_bottom - list_top + less_padding;
    let mut fit = overlay_for_detail(tokens, room, rows, false, 0.0);
    if fit.is_capped != 0 {
        fit = overlay_for_detail(tokens, room, rows, true, 0.0);
    }
    fit.height -= less_padding;
    fit.width = OPTIONS_UNITS * tokens.unit;
    fit.left = tokens.content_right - fit.width;
    let lowest = list_bottom - fit.height;
    fit.top = snap(top, tokens.platform.step).min(lowest).max(list_top);
    fit
}
