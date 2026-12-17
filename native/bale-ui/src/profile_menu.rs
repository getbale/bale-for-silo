//! The shell's profile menu as data (rust-shell step 3, ui-spec B.4 Profile menu): the host sends the profile's name,
//! its server line, the avatar's initial, the visible rows and the focused one, with the layout tokens and colours its
//! XAML menu was built from (ShellPage.Profile.cs BuildProfileMenu/ProfileRow, gone since step 4b-2); this lays the
//! menu out in the panel's
//! epx and returns the panel and its pieces in paint order. Plain Rust, tested here; `win::profilemenu` draws it.

use crate::cascade::{Laid, Panel, Piece};
use crate::icon::Icon;

/// The tokens and colours, in epx and ARGB.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Style {
    pub width: f32,
    pub padding: f32,
    pub radius: f32,
    pub surface: u32,
    pub header_height: f32,
    /// The header's side margins and its gap to the first row.
    pub header_side: f32,
    pub header_bottom: f32,
    pub avatar: f32,
    pub avatar_fill: u32,
    pub initial_color: u32,
    pub gap: f32,
    pub row_height: f32,
    pub row_radius: f32,
    pub row_side: f32,
    pub icon: f32,
    pub body_size: f32,
    pub body_line: f32,
    pub caption_size: f32,
    pub caption_line: f32,
    /// A row label's own line (TextLineBounds Full, measured) and its bottom margin (CenterButtonLabel).
    pub label_line: f32,
    pub label_bottom: f32,
    pub name_color: u32,
    pub caption_color: u32,
    pub text: u32,
    pub focused_text: u32,
    pub destructive: u32,
    pub destructive_focused: u32,
    pub pill: u32,
    /// The floating-surface shadow: colour, opacity, blur and downward offset (epx).
    pub shadow: (u32, f32, f32, f32),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub label: String,
    pub icon: Icon,
    pub destructive: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Model {
    pub style: Style,
    pub name: String,
    pub server: String,
    pub initial: String,
    /// The avatar's picture file, drawn over the circle; empty for the initial.
    pub picture: String,
    pub rows: Vec<Row>,
    pub focus: Option<usize>,
}

impl Model {
    /// The header avatar's box.
    pub fn avatar_rect(&self) -> [f32; 4] {
        let s = &self.style;
        let x = s.padding + s.header_side;
        let y = s.padding + (s.header_height - s.avatar) / 2.0;
        [x, y, s.avatar, s.avatar]
    }

    /// The panel's height: padding, header and its gap, and the rows.
    pub fn height(&self) -> f32 {
        let s = &self.style;
        2.0 * s.padding + s.header_height + s.header_bottom + s.row_height * self.rows.len() as f32
    }
}

fn label(text: &str, rect: [f32; 4], size: f32, color: u32, weight: u16) -> Piece {
    Piece::Text {
        text: text.to_owned(),
        rect,
        size,
        color,
        weight,
        right: rect[0] + rect[2],
        family: String::new(),
        spacing: 0.0,
        clip: None,
    }
}

/// Lays the menu out with its top left at the panel's origin.
pub fn layout(model: &Model) -> Laid {
    let s = &model.style;
    let surface = [0.0, 0.0, s.width, model.height()];
    let mut pieces = vec![Piece::Box {
        rect: surface,
        radius: s.radius,
        fill: s.surface,
        stroke: 0,
        line: 0.0,
        fill_end: None,
        stroke_end: None,
        clip: None,
    }];
    let (inner, inner_width) = (s.padding, s.width - 2.0 * s.padding);

    // The header: the avatar circle, then the name over the server line, centred in its height.
    let (hx, hy) = (inner + s.header_side, s.padding);
    let header_right = inner + inner_width - s.header_side;
    let avatar_top = hy + (s.header_height - s.avatar) / 2.0;
    pieces.push(Piece::Box {
        rect: [hx, avatar_top, s.avatar, s.avatar],
        radius: s.avatar / 2.0,
        fill: s.avatar_fill,
        stroke: 0,
        line: 0.0,
        fill_end: None,
        stroke_end: None,
        clip: None,
    });
    if !model.initial.is_empty() && model.picture.is_empty() {
        pieces.push(Piece::Glyph {
            text: model.initial.clone(),
            family: String::new(),
            size: s.body_size,
            weight: 700,
            center: [hx + s.avatar / 2.0, avatar_top + s.avatar / 2.0],
            color: s.initial_color,
            clip: None,
        });
    }
    let tx = hx + s.avatar + s.gap;
    let block = s.body_line + s.caption_line;
    let ty = hy + (s.header_height - block) / 2.0;
    pieces.push(label(
        &model.name,
        [tx, ty, header_right - tx, s.body_line],
        s.body_size,
        s.name_color,
        600,
    ));
    pieces.push(label(
        &model.server,
        [tx, ty + s.body_line, header_right - tx, s.caption_line],
        s.caption_size,
        s.caption_color,
        400,
    ));

    // The rows: a white pill when focused, the icon centred in the height, the label centred above its margin.
    let top = s.padding + s.header_height + s.header_bottom;
    for (i, row) in model.rows.iter().enumerate() {
        let y = top + s.row_height * i as f32;
        let focused = model.focus == Some(i);
        if focused {
            pieces.push(Piece::Box {
                rect: [inner, y, inner_width, s.row_height],
                radius: s.row_radius,
                fill: s.pill,
                stroke: 0,
                line: 0.0,
                fill_end: None,
                stroke_end: None,
                clip: None,
            });
        }
        let ink = match (row.destructive, focused) {
            (true, true) => s.destructive_focused,
            (true, false) => s.destructive,
            (false, true) => s.focused_text,
            (false, false) => s.text,
        };
        let x = inner + s.row_side;
        pieces.push(Piece::Icon {
            icon: row.icon,
            rect: [x, y + (s.row_height - s.icon) / 2.0, s.icon, s.icon],
            color: ink,
        });
        let lx = x + s.icon + s.gap;
        let right = inner + inner_width - s.row_side;
        let ly = y + (s.row_height - s.label_line - s.label_bottom) / 2.0;
        pieces.push(label(
            &row.label,
            [lx, ly, right - lx, s.label_line],
            s.body_size,
            ink,
            if focused { 600 } else { 400 },
        ));
    }
    Laid {
        panels: vec![Panel {
            rect: surface,
            radius: s.radius,
        }],
        pieces,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn style() -> Style {
        Style {
            width: 140.0,
            padding: 4.0,
            radius: 8.0,
            surface: 0xFF20_2020,
            header_height: 24.0,
            header_side: 6.0,
            header_bottom: 4.0,
            avatar: 18.0,
            avatar_fill: 0x29FF_FFFF,
            initial_color: 0xFFFF_FFFF,
            gap: 6.0,
            row_height: 20.0,
            row_radius: 10.0,
            row_side: 6.0,
            icon: 7.0,
            body_size: 10.0,
            body_line: 13.0,
            caption_size: 8.0,
            caption_line: 10.0,
            label_line: 12.0,
            label_bottom: 1.0,
            name_color: 0xFFFF_FFFF,
            caption_color: 0xFF99_9999,
            text: 0xFFFF_FFFF,
            focused_text: 0xFF00_0000,
            destructive: 0xFFFF_5555,
            destructive_focused: 0xFFCC_0000,
            pill: 0xFFFF_FFFF,
            shadow: (0xFF00_0000, 0.5, 16.0, 4.0),
        }
    }

    fn model(focus: Option<usize>) -> Model {
        Model {
            style: style(),
            name: "Bale Test".into(),
            server: "server".into(),
            initial: "B".into(),
            picture: String::new(),
            rows: vec![
                Row {
                    label: "History".into(),
                    icon: Icon::History,
                    destructive: false,
                },
                Row {
                    label: "Sign out".into(),
                    icon: Icon::LogOut,
                    destructive: true,
                },
            ],
            focus,
        }
    }

    #[test]
    fn panel_height_counts_rows() {
        let laid = layout(&model(None));
        assert_eq!(
            laid.panels[0].rect,
            [0.0, 0.0, 140.0, 8.0 + 24.0 + 4.0 + 40.0]
        );
    }

    #[test]
    fn focused_sign_out_is_red_on_white() {
        let laid = layout(&model(Some(1)));
        let pill = laid
            .pieces
            .iter()
            .find(|p| matches!(p, Piece::Box { fill: 0xFFFF_FFFF, radius, .. } if *radius == 10.0));
        assert!(matches!(pill, Some(Piece::Box { rect, .. }) if rect[1] == 32.0 + 20.0));
        assert!(laid.pieces.iter().any(|p| matches!(p,
            Piece::Text { text, color: 0xFFCC_0000, weight: 600, .. } if text == "Sign out")));
        assert!(laid.pieces.iter().any(|p| matches!(p,
            Piece::Text { text, color: 0xFFFF_FFFF, weight: 400, .. } if text == "History")));
    }

    #[test]
    fn header_text_centres_in_its_height() {
        let laid = layout(&model(None));
        let name = laid
            .pieces
            .iter()
            .find_map(|p| match p {
                Piece::Text { text, rect, .. } if text == "Bale Test" => Some(*rect),
                _ => None,
            })
            .expect("name");
        // Header 4 + (24 - 23) / 2; text after avatar 4 + 6 + 18 + 6.
        assert_eq!((name[0], name[1]), (34.0, 4.5));
    }
}
