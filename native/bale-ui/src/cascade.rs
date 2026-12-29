//! The shell's Library and For You menus as data: from what is in them (libraries, sections, rows), which row has focus and
//! where the menu hangs under its tab, this gives the panels and the pieces to draw, in paint order, in epx. It also keeps
//! the library list's scroll. Plain Rust, tested here; `win::pieces` draws the result.

/// `[x, y, width, height]` in epx.
pub type Rect = [f32; 4];

#[derive(Clone, Debug, PartialEq)]
pub enum Piece {
    Box {
        rect: Rect,
        radius: f32,
        fill: u32,
        stroke: u32,
        line: f32,
        /// The bottom colours of a top-to-bottom gradient fill and stroke (a panel's chrome); none when solid.
        fill_end: Option<u32>,
        stroke_end: Option<u32>,
        clip: Option<Rect>,
    },
    Text {
        text: String,
        /// The text's box; its height is its line.
        rect: Rect,
        size: f32,
        color: u32,
        weight: u16,
        /// How far right the text may run (its container's inner edge).
        right: f32,
        /// A system family (an icon font) or empty for Inter.
        family: String,
        spacing: f32,
        clip: Option<Rect>,
    },
    /// Path data on a 24-unit grid, filled, scaled to `rect`.
    Path {
        data: String,
        rect: Rect,
        color: u32,
        clip: Option<Rect>,
    },
    /// One icon-font glyph (or a letter, `family` empty for Inter) centred on `center` (a FontIcon centred in its box).
    Glyph {
        text: String,
        family: String,
        size: f32,
        weight: u16,
        center: [f32; 2],
        color: u32,
        clip: Option<Rect>,
    },
    /// A Lucide icon in a `rect` square.
    Icon {
        icon: crate::icon::Icon,
        rect: Rect,
        color: u32,
    },
}

/// A panel's chrome, for its shadows: its box and corner radius.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Panel {
    pub rect: Rect,
    pub radius: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Library {
    pub name: String,
    /// Its type's icon-font glyph, and the trailing check (current) or chevron.
    pub glyph: String,
    pub trailing: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SectionKind {
    #[default]
    Recommended,
    Browse,
    Collections,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Section {
    pub title: String,
    pub kind: SectionKind,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ForYouKind {
    #[default]
    Watchlist,
    Favorites,
    Recommendations,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ForYouRow {
    pub title: String,
    pub kind: ForYouKind,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Menu {
    #[default]
    None,
    /// One library: `libraries` is empty and `sections` sit in the first column.
    Library {
        header: String,
        libraries: Vec<Library>,
        /// The library whose sections the second column shows (the anchor).
        anchor: usize,
        /// The current library, which the list centres on when the menu opens.
        current: usize,
        section_header: String,
        sections: Vec<Section>,
    },
    ForYou {
        header: String,
        rows: Vec<ForYouRow>,
    },
}

/// The host's measurements of its fonts (a TextBlock's line at the row and header sizes, the trailing glyph's width).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metrics {
    pub row_line: f32,
    pub header_line: f32,
    pub trailing_width: f32,
}

impl Default for Metrics {
    fn default() -> Self {
        Self {
            row_line: 15.0,
            header_line: 9.0,
            trailing_width: 10.0,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Model {
    pub menu: Menu,
    /// The menu's left and top (CascadePlacement, 66 under the bar) and the scale's centre from its left.
    pub left: f32,
    pub top: f32,
    pub center_x: f32,
    /// The focused row: (column, row).
    pub focus: Option<(usize, usize)>,
    pub metrics: Metrics,
}

pub struct Laid {
    pub panels: Vec<Panel>,
    pub pieces: Vec<Piece>,
}

// The headers' look.
const HEADER_COLOR: u32 = 0xFF8A_8E96;
const HEADER_SIZE: f32 = 7.0;
const HEADER_SPACING: f32 = 260.0 / 1000.0 * HEADER_SIZE;
const ROW_SIZE: f32 = 12.04;
const WHITE: u32 = 0xFFFF_FFFF;
const BLACK: u32 = 0xFF00_0000;
const PRIMARY: u32 = 0xFFED_EDED;
const FOR_YOU_TEXT: u32 = 0xE6ED_EDED;
const FILL: (u32, u32) = (0xFF1D_1F24, 0xFF17_181B);
const STROKE: (u32, u32) = (0x38FF_FFFF, 0x0DFF_FFFF);
const HAIRLINE: f32 = 0.5;
const LIBRARY_WIDTH: f32 = 230.0;
const SECTION_WIDTH: f32 = 150.0;
const COLUMN_GAP: f32 = 9.0;
const LIST_MAX: f32 = 180.0;
/// The Xbox's icon font: Fluent first, whose type glyphs are the right ones (film with perforations).
const ICON_FONT: &str = "Segoe Fluent Icons";

/// Material glyphs on a 24-unit grid.
pub fn section_glyph(kind: SectionKind) -> &'static str {
    match kind {
        SectionKind::Recommended => {
            "M19,9 L20.25,6.25 L23,5 L20.25,3.75 L19,1 L17.75,3.75 L15,5 L17.75,6.25 Z M11,9 L8.5,3 L6,9 L0,11.5 L6,14 L8.5,20 L11,14 L17,11.5 Z M19,15 L17.75,17.75 L15,19 L17.75,20.25 L19,23 L20.25,20.25 L23,19 L20.25,17.75 Z"
        }
        SectionKind::Browse => {
            "M3,3 H11 V11 H3 Z M13,3 H21 V11 H13 Z M3,13 H11 V21 H3 Z M13,13 H21 V21 H13 Z"
        }
        SectionKind::Collections => {
            "M22,16 V4 C22,2.9 21.1,2 20,2 H8 C6.9,2 6,2.9 6,4 V16 C6,17.1 6.9,18 8,18 H20 C21.1,18 22,17.1 22,16 Z M11,12 L13.03,14.71 L16,11 L20,16 H8 Z M2,6 V20 C2,21.1 2.9,22 4,22 H18 V20 H4 V6 Z"
        }
    }
}

pub fn for_you_glyph(kind: ForYouKind) -> &'static str {
    match kind {
        ForYouKind::Watchlist => {
            "M17,3 L7,3 C5.9,3 5.01,3.9 5.01,5 L5,21 L12,18 L19,21 L19,5 C19,3.9 18.1,3 17,3 Z"
        }
        ForYouKind::Favorites => {
            "M12,21.35 L10.55,20.03 C5.4,15.36 2,12.28 2,8.5 C2,5.42 4.42,3 7.5,3 C9.24,3 10.91,3.81 12,5.09 C13.09,3.81 14.76,3 16.5,3 C19.58,3 22,5.42 22,8.5 C22,12.28 18.6,15.36 13.45,20.04 Z"
        }
        ForYouKind::Recommendations => {
            "M19,9 L20.25,6.25 L23,5 L20.25,3.75 L19,1 L17.75,3.75 L15,5 L17.75,6.25 Z M11.5,9.5 L9,4 L6.5,9.5 L1,12 L6.5,14.5 L9,20 L11.5,14.5 L17,12 Z M19,15 L17.75,17.75 L15,19 L17.75,20.25 L19,23 L20.25,20.25 L23,19 L20.25,17.75 Z"
        }
    }
}

fn chrome(rect: Rect, radius: f32) -> Piece {
    Piece::Box {
        rect,
        radius,
        fill: FILL.0,
        stroke: STROKE.0,
        line: HAIRLINE,
        fill_end: Some(FILL.1),
        stroke_end: Some(STROKE.1),
        clip: None,
    }
}

fn pill(rect: Rect, radius: f32, fill: u32, clip: Option<Rect>) -> Piece {
    Piece::Box {
        rect,
        radius,
        fill,
        stroke: 0,
        line: 0.0,
        fill_end: None,
        stroke_end: None,
        clip,
    }
}

#[allow(clippy::too_many_arguments)]
fn text(
    text: &str,
    rect: Rect,
    size: f32,
    color: u32,
    weight: u16,
    right: f32,
    spacing: f32,
    clip: Option<Rect>,
) -> Piece {
    Piece::Text {
        text: text.to_owned(),
        rect,
        size,
        color,
        weight,
        right,
        family: String::new(),
        spacing,
        clip,
    }
}

fn header(label: &str, x: f32, y: f32, right: f32, line: f32) -> Piece {
    text(
        label,
        [x, y, right - x, line],
        HEADER_SIZE,
        HEADER_COLOR,
        400,
        right,
        HEADER_SPACING,
        None,
    )
}

/// The library list's scroll, kept between sends.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Scroll {
    pub offset: f32,
    /// The menu it belongs to (its left and library count): a new menu centres on the current library again.
    key: Option<(u32, usize)>,
}

/// The library list: one row's pitch (its margins included), the viewport and the whole list.
fn list_sizes(count: usize, metrics: &Metrics) -> (f32, f32, f32) {
    let pitch = metrics.row_line + 16.0 + 2.0;
    let total = pitch * count as f32;
    (pitch, total.min(LIST_MAX), total)
}

/// Lays `model` out; `scroll` moves only as far as the focused library needs to be in view.
pub fn layout(model: &Model, scroll: &mut Scroll) -> Laid {
    match &model.menu {
        Menu::None => Laid {
            panels: Vec::new(),
            pieces: Vec::new(),
        },
        Menu::ForYou { header, rows } => for_you(model, header, rows),
        Menu::Library {
            header,
            libraries,
            anchor,
            current,
            section_header,
            sections,
        } => {
            let (pitch, view, total) = list_sizes(libraries.len(), &model.metrics);
            let key = Some((model.left.to_bits(), libraries.len()));
            let max = (total - view).max(0.0);
            if scroll.key != key {
                // OpenLibraryCascade: the current row brought into view at the middle.
                scroll.key = key;
                scroll.offset = (pitch * (*current as f32 + 0.5) - view / 2.0).clamp(0.0, max);
            }
            if let Some((0, row)) = model.focus
                && !libraries.is_empty()
            {
                let (top, bottom) = (pitch * row as f32, pitch * (row as f32 + 1.0));
                if top < scroll.offset {
                    scroll.offset = top;
                } else if bottom > scroll.offset + view {
                    scroll.offset = bottom - view;
                }
            }
            scroll.offset = scroll.offset.clamp(0.0, max);
            library(
                model,
                header,
                libraries,
                *anchor,
                section_header,
                sections,
                scroll.offset,
            )
        }
    }
}

fn library(
    model: &Model,
    title: &str,
    libraries: &[Library],
    anchor: usize,
    section_title: &str,
    sections: &[Section],
    offset: f32,
) -> Laid {
    let m = &model.metrics;
    let (left, top) = (model.left, model.top);
    let single = libraries.is_empty();
    let mut pieces = Vec::new();
    let mut rows = Vec::new();
    // Padding 7 inside a 0.5 hairline.
    let inset = 7.0 + HAIRLINE;
    let (inner_left, inner_right) = (left + inset, left + LIBRARY_WIDTH - inset);
    let mut y = top + inset;
    rows.push(header(
        title,
        inner_left + 8.0,
        y + 4.0,
        inner_right,
        m.header_line,
    ));
    y += 4.0 + m.header_line + 5.0 + 2.0;
    let focus = |column: usize, row: usize| model.focus == Some((column, row));
    let (pitch, view, _) = list_sizes(libraries.len(), m);
    let list_top = y;
    if single {
        // LibrarySectionTemplate: padding 9,8, a 15 epx glyph, 7 apart, the title at the top of the row.
        let content = m.row_line.max(15.0);
        for (i, section) in sections.iter().enumerate() {
            let height = content + 16.0;
            let (ink, icon) = if focus(0, i) {
                rows.push(pill(
                    [inner_left, y, inner_right - inner_left, height],
                    7.0,
                    WHITE,
                    None,
                ));
                (BLACK, BLACK)
            } else {
                (WHITE, PRIMARY)
            };
            let x = inner_left + 9.0;
            rows.push(Piece::Path {
                data: section_glyph(section.kind).to_owned(),
                rect: [x, y + 8.0 + (content - 15.0) / 2.0, 15.0, 15.0],
                color: icon,
                clip: None,
            });
            let right = inner_right - 9.0;
            rows.push(text(
                &section.title,
                [x + 22.0, y + 8.0, right - x - 22.0, m.row_line],
                ROW_SIZE,
                ink,
                400,
                right,
                0.0,
                None,
            ));
            y += height;
        }
    } else {
        let clip = Some([inner_left, list_top, inner_right - inner_left, view]);
        for (i, item) in libraries.iter().enumerate() {
            let row_top = list_top - offset + pitch * i as f32 + 1.0;
            let height = m.row_line + 16.0;
            if row_top + height < list_top || row_top > list_top + view {
                continue;
            }
            let (fill, ink) = if focus(0, i) {
                (Some(WHITE), BLACK)
            } else {
                (None, WHITE)
            };
            if let Some(fill) = fill {
                rows.push(pill(
                    [inner_left, row_top, inner_right - inner_left, height],
                    7.0,
                    fill,
                    clip,
                ));
            }
            // A 15 / * / Auto grid, 7 apart, inside padding 9,8.
            let (x, content_top) = (inner_left + 9.0, row_top + 8.0);
            let middle = content_top + m.row_line / 2.0;
            rows.push(Piece::Glyph {
                text: item.glyph.clone(),
                family: ICON_FONT.to_owned(),
                size: 11.0,
                weight: 400,
                center: [x + 7.5, middle],
                color: ink,
                clip,
            });
            let trailing_left = inner_right - 9.0 - m.trailing_width;
            rows.push(Piece::Glyph {
                text: item.trailing.clone(),
                family: ICON_FONT.to_owned(),
                size: 10.0,
                weight: 400,
                center: [trailing_left + m.trailing_width / 2.0, middle],
                color: ink,
                clip,
            });
            let right = trailing_left - 7.0;
            rows.push(text(
                &item.name,
                [x + 22.0, content_top, right - x - 22.0, m.row_line],
                ROW_SIZE,
                ink,
                400,
                right,
                0.0,
                clip,
            ));
        }
        y += view;
    }
    let first = [left, top, LIBRARY_WIDTH, y + inset - top];
    let mut panels = vec![Panel {
        rect: first,
        radius: 11.0,
    }];
    pieces.push(chrome(first, 11.0));
    pieces.append(&mut rows);

    if !single && !sections.is_empty() {
        // The sections column: padding 5, radius 9, header margin 7,3,7,4, rows padding 8,6.5 with a 9 epx glyph.
        let inset = 5.0 + HAIRLINE;
        let x0 = left + LIBRARY_WIDTH + COLUMN_GAP;
        let (inner_left, inner_right) = (x0 + inset, x0 + SECTION_WIDTH - inset);
        let content = m.row_line.max(9.0);
        let height = content + 13.0;
        let first_center = inset + 3.0 + m.header_line + 4.0 + 2.0 + height / 2.0;
        // AlignLibraryFlyout: the first section's centre on the anchor row's.
        let anchor_center =
            list_top - top - offset + pitch * anchor as f32 + 1.0 + (m.row_line + 16.0) / 2.0;
        let column_top = top + (anchor_center - first_center).max(0.0);
        let mut y = column_top + inset;
        let mut rows = vec![header(
            section_title,
            inner_left + 7.0,
            y + 3.0,
            inner_right,
            m.header_line,
        )];
        y += 3.0 + m.header_line + 4.0 + 2.0;
        for (i, section) in sections.iter().enumerate() {
            let (ink, icon) = if focus(1, i) {
                rows.push(pill(
                    [inner_left, y, inner_right - inner_left, height],
                    6.0,
                    WHITE,
                    None,
                ));
                (BLACK, BLACK)
            } else {
                (WHITE, PRIMARY)
            };
            let x = inner_left + 8.0;
            rows.push(Piece::Path {
                data: section_glyph(section.kind).to_owned(),
                rect: [x, y + 6.5 + (content - 9.0) / 2.0, 9.0, 9.0],
                color: icon,
                clip: None,
            });
            let right = inner_right - 8.0;
            rows.push(text(
                &section.title,
                [x + 15.0, y + 6.5, right - x - 15.0, m.row_line],
                ROW_SIZE,
                ink,
                400,
                right,
                0.0,
                None,
            ));
            y += height;
        }
        let second = [x0, column_top, SECTION_WIDTH, y + inset - column_top];
        panels.push(Panel {
            rect: second,
            radius: 9.0,
        });
        pieces.push(chrome(second, 9.0));
        pieces.append(&mut rows);
    }
    Laid { panels, pieces }
}

fn for_you(model: &Model, title: &str, items: &[ForYouRow]) -> Laid {
    let m = &model.metrics;
    let (left, top) = (model.left, model.top);
    let inset = 7.0 + HAIRLINE;
    let (inner_left, inner_right) = (left + inset, left + LIBRARY_WIDTH - inset);
    let mut y = top + inset;
    let mut rows = vec![header(
        title,
        inner_left + 8.0,
        y + 4.0,
        inner_right,
        m.header_line,
    )];
    y += 4.0 + m.header_line + 1.0;
    let content = m.row_line.max(10.0);
    for (i, item) in items.iter().enumerate() {
        // Margin 0,2, padding 9,8, a 10 epx glyph with 2.5 either side, 7 to the title.
        let row_top = y + 2.0;
        let height = content + 16.0;
        let ink = if model.focus == Some((0, i)) {
            rows.push(pill(
                [inner_left, row_top, inner_right - inner_left, height],
                7.0,
                PRIMARY,
                None,
            ));
            BLACK
        } else {
            FOR_YOU_TEXT
        };
        let x = inner_left + 9.0;
        rows.push(Piece::Path {
            data: for_you_glyph(item.kind).to_owned(),
            rect: [x + 2.5, row_top + 8.0 + (content - 10.0) / 2.0, 10.0, 10.0],
            color: ink,
            clip: None,
        });
        let right = inner_right - 9.0;
        rows.push(text(
            &item.title,
            [x + 22.0, row_top + 8.0, right - x - 22.0, m.row_line],
            ROW_SIZE,
            ink,
            600,
            right,
            0.0,
            None,
        ));
        y += height + 4.0;
    }
    let rect = [left, top, LIBRARY_WIDTH, y + inset - top];
    let mut pieces = vec![chrome(rect, 11.0)];
    pieces.append(&mut rows);
    Laid {
        panels: vec![Panel { rect, radius: 11.0 }],
        pieces,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn libraries(n: usize) -> Vec<Library> {
        (0..n)
            .map(|i| Library {
                name: format!("Library {i}"),
                glyph: "\u{E8B2}".into(),
                trailing: "\u{E76C}".into(),
            })
            .collect()
    }

    fn sections() -> Vec<Section> {
        vec![
            Section {
                title: "Recommended".into(),
                kind: SectionKind::Recommended,
            },
            Section {
                title: "Browse".into(),
                kind: SectionKind::Browse,
            },
        ]
    }

    fn model(menu: Menu, focus: Option<(usize, usize)>) -> Model {
        Model {
            menu,
            left: 100.0,
            top: 66.0,
            center_x: 115.0,
            focus,
            metrics: Metrics::default(),
        }
    }

    fn library_menu(n: usize, anchor: usize, current: usize) -> Menu {
        Menu::Library {
            header: "MOVIE LIBRARIES".into(),
            libraries: libraries(n),
            anchor,
            current,
            section_header: "MOVIES".into(),
            sections: sections(),
        }
    }

    #[test]
    fn library_panels_hang_side_by_side() {
        let laid = layout(&model(library_menu(3, 0, 0), None), &mut Scroll::default());
        assert_eq!(laid.panels.len(), 2);
        let [x0, y0, w0, h0] = laid.panels[0].rect;
        assert_eq!((x0, y0, w0), (100.0, 66.0, 230.0));
        // inset 7.5 + header 4+9+5 + spacing 2 + 3 rows of 33 + inset 7.5.
        assert_eq!(h0, 7.5 + 18.0 + 2.0 + 99.0 + 7.5);
        assert_eq!(laid.panels[1].rect[0], 100.0 + 239.0);
        assert_eq!(laid.panels[1].rect[2], 150.0);
    }

    #[test]
    fn sections_column_follows_the_anchor() {
        let at = |anchor| {
            layout(
                &model(library_menu(4, anchor, 0), None),
                &mut Scroll::default(),
            )
            .panels[1]
                .rect[1]
        };
        // Each library row is 33 epx apart; the column moves with it once below the top.
        assert_eq!(at(3) - at(2), 33.0);
        assert!(at(0) >= 66.0);
    }

    #[test]
    fn list_scrolls_to_the_focused_library() {
        let mut scroll = Scroll::default();
        let menu = library_menu(10, 0, 0);
        layout(&model(menu.clone(), Some((0, 0))), &mut scroll);
        assert_eq!(scroll.offset, 0.0);
        layout(&model(menu.clone(), Some((0, 9))), &mut scroll);
        assert_eq!(scroll.offset, 330.0 - 180.0);
        layout(&model(menu, Some((0, 2))), &mut scroll);
        assert_eq!(scroll.offset, 66.0);
    }

    #[test]
    fn opening_centres_the_current_library() {
        let mut scroll = Scroll::default();
        layout(&model(library_menu(10, 6, 6), None), &mut scroll);
        assert_eq!(scroll.offset, 33.0 * 6.5 - 90.0);
    }

    #[test]
    fn focused_rows_invert() {
        let laid = layout(
            &model(
                Menu::ForYou {
                    header: "FOR YOU".into(),
                    rows: vec![
                        ForYouRow {
                            title: "Watchlist".into(),
                            kind: ForYouKind::Watchlist,
                        },
                        ForYouRow {
                            title: "Favorites".into(),
                            kind: ForYouKind::Favorites,
                        },
                    ],
                },
                Some((0, 1)),
            ),
            &mut Scroll::default(),
        );
        let fills: Vec<u32> = laid
            .pieces
            .iter()
            .filter_map(|p| match p {
                Piece::Box { fill, .. } => Some(*fill),
                _ => None,
            })
            .collect();
        assert_eq!(fills, vec![FILL.0, PRIMARY]);
        assert!(laid.pieces.iter().any(|p| matches!(p, Piece::Text { text, color: BLACK, weight: 600, .. } if text == "Favorites")));
        assert!(laid.pieces.iter().any(
            |p| matches!(p, Piece::Text { text, color: FOR_YOU_TEXT, .. } if text == "Watchlist")
        ));
    }

    #[test]
    fn single_library_has_one_column() {
        let laid = layout(
            &model(
                Menu::Library {
                    header: "MOVIES".into(),
                    libraries: Vec::new(),
                    anchor: 0,
                    current: 0,
                    section_header: String::new(),
                    sections: sections(),
                },
                Some((0, 1)),
            ),
            &mut Scroll::default(),
        );
        assert_eq!(laid.panels.len(), 1);
        assert!(
            laid.pieces
                .iter()
                .any(|p| matches!(p, Piece::Text { text, color: BLACK, .. } if text == "Browse"))
        );
    }

    #[test]
    fn a_focused_sections_icon_is_dark_as_its_title() {
        let icons = |menu, focus| {
            let laid = layout(&model(menu, Some(focus)), &mut Scroll::default());
            let icon = |piece: &Piece| match piece {
                Piece::Path { color, .. } => Some(*color),
                _ => None,
            };
            laid.pieces.iter().filter_map(icon).collect::<Vec<u32>>()
        };
        let one_library = Menu::Library {
            header: "MOVIES".into(),
            libraries: Vec::new(),
            anchor: 0,
            current: 0,
            section_header: String::new(),
            sections: sections(),
        };
        assert_eq!(icons(one_library, (0, 1)), [PRIMARY, BLACK]);
        assert_eq!(icons(library_menu(3, 0, 0), (1, 0)), [BLACK, PRIMARY]);
    }
}
