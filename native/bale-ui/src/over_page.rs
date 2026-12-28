//! What Bale draws over a page, whatever the page is: its start screen, an error with Retry in the page's place, a line under
//! the page with Retry, and a line about what went wrong. Plain Rust: sizes in epx and places; `win::over_page` draws them.

use crate::layout::{Layout, TextSize, color};

/// The button of an error and of a warning.
pub const RETRY: &str = "Retry";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Content {
    pub cover: Cover,
    /// The line under the page, with a Retry.
    pub warning: Option<String>,
    /// What went wrong, over the page's rows.
    pub notice: Option<String>,
    /// Of the error, or of the warning when there is none.
    pub retry_has_focus: bool,
}

/// What stands in the page's place.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Cover {
    #[default]
    None,
    /// What Bale shows while it starts. `mark`: the colour of the part that moves.
    Start { mark: u32 },
    /// The text, and a Retry.
    Error(String),
}

/// Left, top, width and height.
pub type Rect = [f32; 4];

// ---- The start screen (ui-components.md B.4 Loading)

/// The size of the wordmark's file in pixels. It is drawn at half of that in epx.
pub const WORDMARK: (u32, u32) = (193, 36);
/// The bar under the wordmark: white 12 %.
pub const TRACK: u32 = 0x1FFF_FFFF;
/// How much of the bar moves, and how much stands still at its start when the system has its animations off.
pub const SEGMENT: f32 = 0.40;
pub const STILL_SEGMENT: f32 = 0.30;
pub const SWEEP_MS: u64 = 1400;

/// The wordmark in the middle of the window.
pub fn wordmark(window: (f32, f32)) -> Rect {
    let size = (WORDMARK.0 as f32 / 2.0, WORDMARK.1 as f32 / 2.0);
    [
        (window.0 - size.0) / 2.0,
        (window.1 - size.1) / 2.0,
        size.0,
        size.1,
    ]
}

/// The bar, below the middle.
pub fn start_bar(layout: &Layout, window: (f32, f32)) -> Rect {
    let (width, height) = (layout.units(48.0), layout.units(1.0));
    let top = window.1 / 2.0 + layout.units(16.0);
    [(window.0 - width) / 2.0, top, width, height]
}

// ---- The line under the page (TvLibraryDetailScreen.kt RecommendedTab)

pub const WARNING_GROUND: u32 = 0xFF0A_0A0A;
pub const WARNING_INK: u32 = 0xFFED_EDED;
/// bodyLarge at the TV's scale.
pub const WARNING_TEXT: TextSize = TextSize {
    size: 17.2,
    line: 24.08,
};
pub const WARNING_LINES: u32 = 8;
/// Its button at rest: white 8 % with a hairline; with focus it is as light as the text, and black on it.
pub const BUTTON_GROUND: u32 = 0x14FF_FFFF;
pub const BUTTON_EDGE: u32 = 0x1FFF_FFFF;
pub const BUTTON_FOCUSED_INK: u32 = 0xFF00_0000;
pub const BUTTON_LINE: f32 = 0.5;
/// Inter's own line height, 1.21 times the size.
pub const BUTTON_TEXT: TextSize = TextSize {
    size: 13.0,
    line: 15.73,
};
const BUTTON_HEIGHT: f32 = 32.0;
const BUTTON_PAD: f32 = 18.0;
const WARNING_PAD: (f32, f32) = (48.0, 16.0);
/// Between the text and the button.
const WARNING_GAP: f32 = 16.0;

/// The whole line, its text and its button.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Warning {
    pub ground: Rect,
    pub text: Rect,
    pub button: Rect,
    /// Of the button.
    pub label: Rect,
}

/// How wide a warning's text can be before it wraps, beside a button whose label is this wide.
pub fn warning_room(window: (f32, f32), label: f32) -> f32 {
    (window.0 - 2.0 * WARNING_PAD.0 - WARNING_GAP - button_width(label)).max(0.0)
}

/// At the bottom of the window, as high as its text or its button needs.
pub fn warning(window: (f32, f32), label: f32, lines: u32) -> Warning {
    let text_height = lines as f32 * WARNING_TEXT.line;
    let inner = text_height.max(BUTTON_HEIGHT);
    let height = inner + 2.0 * WARNING_PAD.1;
    let top = window.1 - height;
    let inside = top + WARNING_PAD.1;
    let width = button_width(label);
    let button = [
        window.0 - WARNING_PAD.0 - width,
        inside + (inner - BUTTON_HEIGHT) / 2.0,
        width,
        BUTTON_HEIGHT,
    ];
    Warning {
        ground: [0.0, top, window.0, height],
        text: [
            WARNING_PAD.0,
            inside + (inner - text_height) / 2.0,
            warning_room(window, label),
            text_height,
        ],
        button,
        label: [
            button[0] + BUTTON_LINE + BUTTON_PAD,
            button[1] + (BUTTON_HEIGHT - BUTTON_TEXT.line) / 2.0,
            label,
            BUTTON_TEXT.line,
        ],
    }
}

fn button_width(label: f32) -> f32 {
    label + 2.0 * (BUTTON_PAD + BUTTON_LINE)
}

// ---- What went wrong

pub const NOTICE_INK: u32 = color::DESTRUCTIVE;

/// In the gap over Change account's rows, clear of both columns.
pub fn notice(layout: &Layout) -> Rect {
    let content = layout.content_right - layout.content_left;
    let left = layout.content_left + content / 4.0 + layout.gap_l;
    let header = layout.bar_top + layout.bar_height + layout.gap_l;
    let top = header + layout.page_title.line;
    [left, top, layout.content_right - left, layout.caption.line]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::XBOX;

    const WINDOW: (f32, f32) = (960.0, 540.0);

    #[test]
    fn the_start_screen_is_centred_with_its_bar_under_it() {
        assert_eq!(wordmark(WINDOW), [431.75, 261.0, 96.5, 18.0]);
        let bar = start_bar(&Layout::new(XBOX), WINDOW);
        assert_eq!(bar, [432.0, 302.0, 96.0, 2.0]);
    }

    /// Its width and height are the first two numbers of a PNG's header.
    #[test]
    fn the_wordmarks_file_has_the_size_it_is_drawn_from() {
        let file = include_bytes!("../../../src/Bale.Xbox/Assets/StartupWordmark.png");
        let number = |at: usize| u32::from_be_bytes(file[at..at + 4].try_into().unwrap());
        assert_eq!((number(16), number(20)), WORDMARK);
    }

    #[test]
    fn a_warning_of_one_line_is_as_high_as_its_button() {
        let at = warning(WINDOW, 36.0, 1);
        assert_eq!(at.ground, [0.0, 476.0, 960.0, 64.0]);
        assert_eq!(at.button, [839.0, 492.0, 73.0, 32.0]);
        assert_eq!(at.label[0], 857.5);
        assert_eq!(at.text[0], 48.0);
        assert!((at.text[1] - 495.96).abs() < 0.001);
        // The text ends 16 before the button.
        assert_eq!(at.text[0] + at.text[2], 823.0);
    }

    #[test]
    fn a_long_warning_grows_upwards_with_its_button_in_the_middle() {
        let at = warning(WINDOW, 36.0, 2);
        assert!((at.ground[3] - 80.16).abs() < 0.001);
        assert!((at.ground[1] + at.ground[3] - 540.0).abs() < 0.001);
        let middle = |rect: Rect| rect[1] + rect[3] / 2.0;
        assert!((middle(at.button) - middle(at.ground)).abs() < 0.001);
        assert!((middle(at.text) - middle(at.ground)).abs() < 0.001);
    }

    #[test]
    fn a_narrow_window_leaves_no_room_below_nothing() {
        assert_eq!(warning_room((100.0, 540.0), 36.0), 0.0);
    }
}
