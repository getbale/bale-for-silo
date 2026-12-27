//! The sizes that what opens over a page is drawn with (ui-tokens.md).

use std::sync::LazyLock;

use bale_core::layout_tokens::{LayoutPlatform, LayoutTokensTable, compute, dialog_button_width};
use ui::dialog::Places;

pub static TOKENS: LazyLock<LayoutTokensTable> =
    LazyLock::new(|| compute(LayoutPlatform::XBOX).expect("the Xbox has a layout"));

/// Of a dialog with this many buttons.
pub fn dialog_places(buttons: usize) -> Places {
    let tokens = &*TOKENS;
    let count = i32::try_from(buttons).unwrap_or(1);
    let button = dialog_button_width(
        tokens.dialog_inner_width,
        tokens.gap_medium,
        tokens.platform.step,
        count,
    );
    Places {
        width: tokens.dialog_width as f32,
        inner: tokens.dialog_inner_width as f32,
        button_width: button.unwrap_or(tokens.dialog_inner_width) as f32,
        button_radius: tokens.button_radius as f32,
    }
}
