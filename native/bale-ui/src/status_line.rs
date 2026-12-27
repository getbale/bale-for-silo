//! The line near the bottom of the window that says what became of a card's menu (ui-pages.md B.2 item 4). Plain Rust: its
//! sizes in the window's units and its place; `win::status_line` draws it.

pub const TEXT_SIZE: f32 = 12.0;
/// Inter's own, 1.21 times the size.
pub const LINE: f32 = 14.52;
pub const TEXT_COLOR: u32 = 0xFFED_EDED;
pub const SURFACE: u32 = 0xFF17_181B;
pub const BORDER_COLOR: u32 = 0x1AFF_FFFF;
pub const BORDER: f32 = 1.0;
pub const RADIUS: f32 = 20.0;

const PAD_X: f32 = 16.0;
const PAD_Y: f32 = 10.0;
/// From the window's edges.
const MARGIN: f32 = 24.0;
const WIDEST: f32 = 560.0;

/// Left, top, width and height of the panel and of the text in it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub panel: [f32; 4],
    pub text: [f32; 4],
}

/// How wide the text can be before it wraps.
pub fn text_room(window: (f32, f32)) -> f32 {
    let panel = WIDEST.min(window.0 - 2.0 * MARGIN);
    (panel - 2.0 * (PAD_X + BORDER)).max(0.0)
}

/// As wide as its text, in the middle.
pub fn place(window: (f32, f32), text_width: f32, lines: u32) -> Place {
    let text_width = text_width.min(text_room(window));
    let text_height = lines as f32 * LINE;
    let width = text_width + 2.0 * (PAD_X + BORDER);
    let height = text_height + 2.0 * (PAD_Y + BORDER);
    let (left, top) = ((window.0 - width) / 2.0, window.1 - MARGIN - height);
    let text = [
        left + BORDER + PAD_X,
        top + BORDER + PAD_Y,
        text_width,
        text_height,
    ];
    Place {
        panel: [left, top, width, height],
        text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINDOW: (f32, f32) = (960.0, 540.0);

    #[test]
    fn a_short_line_is_centred_near_the_bottom_and_as_wide_as_its_text() {
        let Place { panel, text } = place(WINDOW, 200.0, 1);
        assert_eq!(panel, [363.0, 540.0 - 24.0 - 36.52, 234.0, 36.52]);
        assert_eq!(text, [380.0, panel[1] + 11.0, 200.0, LINE]);
    }

    #[test]
    fn a_long_line_wraps_and_grows_upwards() {
        assert_eq!(text_room(WINDOW), 526.0);
        let Place { panel, text } = place(WINDOW, 900.0, 2);
        assert_eq!((panel[0], panel[2], text[2]), (200.0, 560.0, 526.0));
        assert_eq!(panel[1] + panel[3], 516.0);
        assert_eq!(text[3], 2.0 * LINE);
    }

    #[test]
    fn a_narrow_window_keeps_its_margins() {
        assert_eq!(place((400.0, 300.0), 900.0, 1).panel[2], 352.0);
    }
}
