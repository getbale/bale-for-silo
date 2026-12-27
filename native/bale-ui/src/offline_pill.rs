//! The pill over the page while the server doesn't answer (TvMainShell.kt, TvServerOfflinePill), in epx of the window.
//! `win::shell` draws it.

pub const TEXT: &str = "Offline mode - select to retry";
/// In semibold.
pub const SIZE: f32 = 15.48;
pub const LINE: f32 = 18.92;
pub const INK: u32 = 0xFFFF_FFFF;
pub const FILL: u32 = 0xF03A_1F22;
pub const BORDER: u32 = 0x29FF_FFFF;
pub const BORDER_WIDTH: f32 = 1.0;
pub const HEIGHT: f32 = 38.92;
pub const RADIUS: f32 = HEIGHT / 2.0;
const TOP: f32 = 92.0;
const PADDING: [f32; 2] = [22.0, 10.0];
const WIDEST: f32 = 460.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub pill: [f32; 4],
    pub text: [f32; 4],
}

/// In the middle of a window this wide. `text`: how wide its words are.
pub fn place(window: f32, text: f32) -> Place {
    let [side, above] = PADDING;
    let text = text.min(WIDEST - 2.0 * side);
    let width = text + 2.0 * side;
    let left = (window - width) / 2.0;
    Place {
        pill: [left, TOP, width, HEIGHT],
        text: [left + side, TOP + above, text, LINE],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_as_wide_as_its_words_in_the_middle_of_the_window() {
        let place = place(960.0, 216.0);
        assert_eq!(place.pill, [350.0, 92.0, 260.0, 38.92]);
        assert_eq!(place.text, [372.0, 102.0, 216.0, 18.92]);
    }

    #[test]
    fn it_never_grows_past_its_widest() {
        let place = place(960.0, 800.0);
        assert_eq!(place.pill[2], 460.0);
        assert_eq!(place.text[2], 416.0);
    }
}
