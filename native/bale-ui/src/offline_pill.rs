//! The pill in the top bar's row while the server doesn't answer (ui-components.md B.3 item 8), in epx of the window.
//! `win::shell` draws it.

use crate::bar_content::{self, LINE};
use crate::icon::Icon;
use crate::layout::Layout;
use crate::overlay::Piece;

pub const TEXT: &str = "Offline mode";
/// Semibold.
pub const WEIGHT: u16 = 600;
pub const INK: u32 = 0xFFFF_FFFF;
const FILL: u32 = 0xF03A_1F22;
const BORDER: u32 = 0x29FF_FFFF;
const BORDER_WIDTH: f32 = 1.0;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Place {
    pill: [f32; 4],
    icon: [f32; 4],
    text: [f32; 4],
}

/// Beside the profile button. `text`: how wide the words are. `limit`: where the last tab ends at its widest, if there are
/// tabs.
fn place(l: &Layout, text: f32, limit: Option<f32>) -> Place {
    let [left, top, width, height] = bar_content::place(l);
    let right = left + width - height - l.gap_m;
    let before = l.units(5.0) + l.top_bar_icon + l.units(3.0);
    let after = l.units(6.0);
    let room = right - limit.map_or(left, |limit| limit + l.gap_m) - before - after;
    let text = text.min(room).max(0.0);
    let start = right - after - text;
    let pill = start - before;
    let centred = |inner: f32| top + (height - inner) / 2.0;
    Place {
        pill: [pill, top, right - pill, height],
        icon: [
            pill + l.units(5.0),
            centred(l.top_bar_icon),
            l.top_bar_icon,
            l.top_bar_icon,
        ],
        text: [start, centred(LINE) - l.label_lift, text, LINE],
    }
}

/// The pill's box, its icon and its words.
pub fn pieces(l: &Layout, text: f32, limit: Option<f32>) -> Vec<Piece> {
    let place = place(l, text, limit);
    let ground = Piece::Box {
        rect: place.pill,
        radius: place.pill[3] / 2.0,
        fill: FILL,
        border: BORDER,
        border_width: BORDER_WIDTH,
    };
    let icon = Piece::Icon {
        icon: Icon::CloudOff,
        rect: place.icon,
        color: INK,
    };
    let words = Piece::Text {
        rect: place.text,
        text: TEXT.to_owned(),
        weight: WEIGHT,
        size: l.body.size,
        line: LINE,
        color: INK,
        lines: 1,
        centered: false,
        right: false,
        spacing: 0.0,
    };
    vec![ground, icon, words]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::XBOX;

    #[test]
    fn it_is_as_high_as_a_tab_and_ends_beside_the_profile_button() {
        let l = Layout::new(XBOX);
        let place = place(&l, 80.0, Some(620.0));
        let [left, top, width, height] = bar_content::place(&l);
        // 5u, the icon, 3u, the words, 6u.
        assert_eq!(place.pill[2..], [10.0 + 16.0 + 6.0 + 80.0 + 12.0, 28.0]);
        assert_eq!(place.pill[1], top);
        let avatar = left + width - height;
        assert_eq!(place.pill[0] + place.pill[2], avatar - 16.0);
        assert_eq!(place.icon, [place.pill[0] + 10.0, top + 6.0, 16.0, 16.0]);
        // The words sit as a tab's label does.
        assert_eq!(place.text, [place.pill[0] + 32.0, top + 6.0, 80.0, 15.0]);
    }

    #[test]
    fn long_words_stop_a_gap_from_the_last_tab() {
        let l = Layout::new(XBOX);
        let cut = place(&l, 300.0, Some(675.0));
        assert_eq!(cut.pill[0], 675.0 + 16.0);
        assert!(cut.text[2] < 300.0);
        // Without tabs there is room.
        assert_eq!(place(&l, 300.0, None).text[2], 300.0);
    }

    #[test]
    fn it_says_that_bale_is_offline_and_offers_nothing() {
        let l = Layout::new(XBOX);
        let pieces = pieces(&l, 80.0, None);
        assert!(matches!(
            &pieces[1],
            Piece::Icon {
                icon: Icon::CloudOff,
                ..
            }
        ));
        assert!(matches!(&pieces[2], Piece::Text { text, lines: 1, .. } if text == "Offline mode"));
    }
}
