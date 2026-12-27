//! What Customize Home shows and tells its host, without a call of Windows: `win/home_sections.rs` draws it.

use crate::grid::GridLines;
use crate::layout::Layout;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Loading,
    Rest,
    Grabbed,
    /// Saving, resetting, the Add row list loading: keys wait.
    Busy,
    /// A panel or a question is open.
    Panel,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub name: String,
    /// "Server" or "Yours".
    pub tag: String,
    pub count: String,
    pub hidden: bool,
    /// Up to three picture keys.
    pub thumbs: Vec<String>,
    /// What Narrator says.
    pub label: String,
}

/// Where everything is, in epx (ui-pages.md B.2 item 8, Home sections; ui-layout-pages.py home_editor and home_card). The
/// title and the pills are on a grid page's title line and the first card is on its first art line; the hint is on the
/// bottom line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Places {
    pub title_top: f32,
    pub pills_top: f32,
    /// The pills' height.
    pub pill: f32,
    pub list_top: f32,
    pub hint_top: f32,
    /// Its padding, height and radius.
    pub card: (f32, f32, f32),
    pub card_gap: f32,
    pub icon: f32,
    /// Its width, height and radius.
    pub thumb: (f32, f32, f32),
    /// Its padding and radius.
    pub badge: (f32, f32),
    pub hidden_inset: f32,
    pub hidden_opacity: f32,
}

impl Places {
    pub fn new(layout: &Layout) -> Self {
        let step = layout.platform.step;
        let snap = |x: f32| (x / step + 0.001).floor() * step;
        let units = |n: f32| snap(n * layout.platform.height / 270.0);
        let lines = GridLines::new(layout);
        let pill = layout.bar_height;
        let card = snap(1.5 * layout.button_height);
        // A small gap inside the card's height.
        let thumb = card - 2.0 * layout.gap_s;
        Self {
            title_top: lines.title_top,
            pills_top: lines.title_top + (lines.title_line - pill) / 2.0,
            pill,
            list_top: lines.first_art,
            hint_top: layout.safe_bottom - layout.caption.line,
            card: (units(8.0), card, layout.button_height / 2.0),
            card_gap: layout.gap_s,
            icon: layout.top_bar_icon,
            thumb: (snap(thumb * 16.0 / 9.0), thumb, layout.wide.radius / 2.0),
            badge: (units(3.0), units(3.0)),
            hidden_inset: units(8.0),
            hidden_opacity: 0.42,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Content {
    pub mode: Mode,
    pub title: String,
    pub pills: Vec<String>,
    pub rows: Vec<Row>,
    /// The rows before the hidden group.
    pub visible: usize,
    pub heading: String,
    pub message: Option<String>,
    pub hint: String,
    pub hint_error: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// Focus moved: 0 a pill, 1 a row; its index; its name.
    Focus(i32, i32, String),
    Pill(usize),
    /// A row's Select, with the row's top on the page (epx) for a panel that hangs from it.
    Select(usize, f32),
    Options(usize, f32),
    Step(i32),
    Want(String),
    Back,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::XBOX;

    /// As the generator draws x-home-edit.
    #[test]
    fn the_places_are_those_of_the_renders() {
        let places = Places::new(&Layout::new(XBOX));
        assert_eq!((places.title_top, places.pills_top), (110.5, 110.5));
        assert_eq!((places.pill, places.icon), (28.0, 16.0));
        assert_eq!((places.list_top, places.hint_top), (162.5, 497.0));
        assert_eq!((places.card, places.card_gap), ((16.0, 60.0, 20.0), 8.0));
        assert_eq!(places.thumb, (78.0, 44.0, 6.0));
        assert_eq!((places.badge, places.hidden_inset), ((6.0, 6.0), 16.0));
    }
}
