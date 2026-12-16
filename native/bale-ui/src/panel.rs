//! The shared menu panel's focus, scrolling and layout model (ui-components.md B.3 items 3–4; OverlayMenuPanel):
//! a floating panel 128u wide with an optional header (title, "‹ Title" on drill-in, count when capped), rows
//! (24u two lines with details, 20u one line without; `›` or `✓` on the right), pill focus (radius = height / 2),
//! row-by-row scrolling with faded half-row hints above/below when capped, and a 40% scrim.
//!
//! Plain Rust, tested on Linux; `win::panel` draws it with Windows.UI.Composition visuals.

use crate::input::Action;

/// One row in a menu panel.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub label: String,
    pub value: Option<String>,
    pub drill_in: bool,
    pub selected: bool,
    pub enabled: bool,
    /// Dimmed but still focusable and choosable (an action with nothing to do yet, e.g. Reset filters).
    pub muted: bool,
    pub heading: bool,
    pub destructive: bool,
}

impl Row {
    pub fn focusable(&self) -> bool {
        self.enabled && !self.heading
    }

    /// Whether this row shows a second details line.
    pub fn has_details(&self) -> bool {
        self.value.as_deref().is_some_and(|v| !v.trim().is_empty())
    }

    /// Accessible name for screen readers (matches `OverlayMenuPanel.AddRow`).
    pub fn accessible_name(&self) -> String {
        let mut parts: Vec<&str> = Vec::with_capacity(3);
        if !self.label.trim().is_empty() {
            parts.push(self.label.as_str());
        }
        if let Some(v) = self.value.as_deref()
            && !v.trim().is_empty()
        {
            parts.push(v);
        }
        if self.selected {
            parts.push("Selected");
        }
        parts.join(", ")
    }
}

/// Layout tokens and placement for the menu panel, in epx (computed by `OverlayMenuLayout` on the host).
#[derive(Clone, Debug, PartialEq)]
pub struct Content {
    pub title: String,
    pub drill_in: bool,
    pub rows: Vec<Row>,
    pub focus: usize,
    pub divider_before: usize,
    pub accent: u32,
    pub scrim: f32,
    /// Panel rect `[left, top, width, height]` in epx.
    pub panel: [f32; 4],
    pub rows_height: f32,
    pub capped: bool,
    pub show_header: bool,
    pub pad: f32,
    pub gap_s: f32,
    pub gap_m: f32,
    pub radius: f32,
    pub header_h: f32,
    pub header_top: f32,
    pub icon_size: f32,
    pub one_line_h: f32,
    pub two_line_h: f32,
    pub group_h: f32,
}

impl Default for Content {
    fn default() -> Self {
        Self {
            title: String::new(),
            drill_in: false,
            rows: Vec::new(),
            focus: 0,
            divider_before: 0,
            accent: 0xFF4F_8CFF,
            scrim: 0.40,
            panel: [0.0; 4],
            rows_height: 0.0,
            capped: false,
            show_header: true,
            pad: 8.0,
            gap_s: 6.0,
            gap_m: 12.0,
            radius: 14.0,
            header_h: 28.0,
            header_top: 4.0,
            icon_size: 16.0,
            one_line_h: 40.0,
            two_line_h: 48.0,
            group_h: 24.0,
        }
    }
}

impl Content {
    /// Height of row `index` in epx.
    pub fn row_height(&self, index: usize) -> f32 {
        match self.rows.get(index) {
            Some(row) if row.heading => self.group_h,
            Some(row) if row.has_details() => self.two_line_h,
            _ => self.one_line_h,
        }
    }

    /// Whether a divider line is drawn before `divider_before` (only when uncapped).
    pub fn shows_divider(&self) -> bool {
        !self.capped && self.divider_before > 0 && self.divider_before < self.rows.len()
    }
}

/// The visible scroll window of the panel's rows, matching `OverlayMenuLayout.Viewport`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Viewport {
    pub first_row: usize,
    pub offset: f32,
    pub height: f32,
    pub hint_above: f32,
    pub hint_below: f32,
    pub show_above: bool,
    pub show_below: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    Nothing,
    Moved,
    Choose(usize),
    Back,
}

/// Focus and scroll state for a menu panel.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PanelState {
    at: usize,
    first_row: usize,
}

impl PanelState {
    /// Initializes focus to `initial` if enabled, else the first enabled row (or 0).
    pub fn set(&mut self, rows: &[Row], initial: usize) {
        self.first_row = 0;
        self.at = if rows.get(initial).is_some_and(Row::focusable) {
            initial
        } else {
            rows.iter().position(Row::focusable).unwrap_or(0)
        };
    }

    pub fn at(&self) -> usize {
        self.at
    }

    /// Keeps focus and scroll over new rows (rows updated in place): focus stays on its index, clamped to the rows,
    /// and moves to the nearest enabled row only when its own row can no longer be focused.
    pub fn keep(&mut self, rows: &[Row]) {
        if rows.is_empty() {
            self.at = 0;
            self.first_row = 0;
            return;
        }
        let at = self.at.min(rows.len() - 1);
        self.at = if rows[at].focusable() {
            at
        } else {
            (0..rows.len())
                .filter(|&i| rows[i].focusable())
                .min_by_key(|&i| i.abs_diff(at))
                .unwrap_or(at)
        };
        self.first_row = self.first_row.min(self.at);
    }

    pub fn first_row(&self) -> usize {
        self.first_row
    }

    /// Applies a remote/gamepad action: Up/Down move between enabled rows and stop at ends;
    /// Select chooses the focused enabled row; Back dismisses; Left/Right are swallowed.
    pub fn apply(&mut self, action: Action, rows: &[Row]) -> Move {
        match action {
            Action::Up => {
                if let Some(prev) = (0..self.at).rev().find(|&i| rows[i].focusable()) {
                    self.at = prev;
                    Move::Moved
                } else {
                    Move::Nothing
                }
            }
            Action::Down => {
                if let Some(next) = ((self.at + 1)..rows.len()).find(|&i| rows[i].focusable()) {
                    self.at = next;
                    Move::Moved
                } else {
                    Move::Nothing
                }
            }
            Action::Select => {
                if rows.get(self.at).is_some_and(Row::focusable) {
                    Move::Choose(self.at)
                } else {
                    Move::Nothing
                }
            }
            Action::Back => Move::Back,
            _ => Move::Nothing,
        }
    }

    /// Computes the visible scroll window for `content`, updating `first_row` to keep `at` in view.
    /// Matches `Bale.Core.Layout.OverlayMenuLayout.Viewport`.
    pub fn viewport(&mut self, content: &Content) -> Viewport {
        let count = content.rows.len();
        if count == 0 {
            return Viewport::default();
        }
        let heights: Vec<f32> = (0..count).map(|i| content.row_height(i)).collect();
        let divider = if content.shows_divider() {
            content.gap_s
        } else {
            0.0
        };
        if !content.capped {
            let total: f32 = heights.iter().sum::<f32>() + divider;
            self.first_row = 0;
            return Viewport {
                first_row: 0,
                offset: 0.0,
                height: total.min(content.rows_height).max(0.0),
                hint_above: 0.0,
                hint_below: 0.0,
                show_above: false,
                show_below: false,
            };
        }

        let focused = self.at.min(count - 1);
        let mut first = self.first_row.min(focused);

        // Advance `first` until `focused` fits inside `rows_height` (with half-row hints).
        loop {
            let hint_above = if first > 0 {
                (heights[first - 1] * 0.5).round()
            } else {
                0.0
            };
            let mut sum = hint_above;
            let mut last_fit = first;
            for (i, &h) in heights.iter().enumerate().skip(first) {
                let hint_below = if i + 1 < count {
                    (heights[i + 1] * 0.5).round()
                } else {
                    0.0
                };
                if sum + h + hint_below <= content.rows_height + 0.5 || i == first {
                    sum += h;
                    last_fit = i;
                } else {
                    break;
                }
            }
            if focused <= last_fit || first >= focused {
                let show_above = first > 0;
                let show_below = last_fit + 1 < count;
                let hint_below = if show_below {
                    (heights[last_fit + 1] * 0.5).round()
                } else {
                    0.0
                };
                let rows_before: f32 = heights[..first].iter().sum();
                let offset = (rows_before - hint_above).max(0.0);
                let visible_rows: f32 = heights[first..=last_fit].iter().sum();
                let height = (hint_above + visible_rows + hint_below)
                    .min(content.rows_height)
                    .max(0.0);
                self.first_row = first;
                return Viewport {
                    first_row: first,
                    offset,
                    height,
                    hint_above,
                    hint_below,
                    show_above,
                    show_below,
                };
            }
            first += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(label: &str, value: Option<&str>, enabled: bool) -> Row {
        Row {
            label: label.into(),
            value: value.map(Into::into),
            drill_in: false,
            selected: false,
            enabled,
            ..Row::default()
        }
    }

    #[test]
    fn keep_holds_focus_and_scroll_over_updated_rows() {
        let rows: Vec<Row> = (0..6).map(|i| row(&format!("R{i}"), None, true)).collect();
        let content = Content {
            rows: rows.clone(),
            capped: true,
            rows_height: 140.0,
            ..Content::default()
        };
        let mut state = PanelState::default();
        state.set(&rows, 0);
        for _ in 0..4 {
            state.apply(Action::Down, &rows);
        }
        let before = state.viewport(&content);
        let mut updated = rows.clone();
        updated[4].selected = true;
        updated[2].muted = true;
        state.keep(&updated);
        assert_eq!(state.at(), 4);
        let after = state.viewport(&Content {
            rows: updated,
            ..content.clone()
        });
        assert_eq!(before, after);

        // Fewer rows: clamps; a disabled row moves to the nearest enabled one.
        let mut short: Vec<Row> = rows[..3].to_vec();
        short[2].enabled = false;
        state.keep(&short);
        assert_eq!(state.at(), 1);
    }

    #[test]
    fn muted_rows_stay_focusable_and_choosable() {
        let mut rows = vec![row("Clear", None, true), row("Reset", None, true)];
        rows[1].muted = true;
        let mut state = PanelState::default();
        state.set(&rows, 0);
        assert_eq!(state.apply(Action::Down, &rows), Move::Moved);
        assert_eq!(state.apply(Action::Select, &rows), Move::Choose(1));
    }

    #[test]
    fn navigation_skips_disabled_and_stops_at_ends() {
        let rows = vec![
            row("A", None, true),
            row("B", None, false),
            row("C", None, true),
        ];
        let mut state = PanelState::default();
        state.set(&rows, 0);
        assert_eq!(state.at(), 0);
        assert_eq!(state.apply(Action::Up, &rows), Move::Nothing);
        assert_eq!(state.apply(Action::Left, &rows), Move::Nothing);
        assert_eq!(state.apply(Action::Right, &rows), Move::Nothing);
        assert_eq!(state.apply(Action::Down, &rows), Move::Moved);
        assert_eq!(state.at(), 2);
        assert_eq!(state.apply(Action::Down, &rows), Move::Nothing);
        assert_eq!(state.apply(Action::Select, &rows), Move::Choose(2));
        assert_eq!(state.apply(Action::Up, &rows), Move::Moved);
        assert_eq!(state.at(), 0);
        assert_eq!(state.apply(Action::Back, &rows), Move::Back);
    }

    #[test]
    fn headings_take_space_without_taking_focus() {
        let content = Content {
            rows: vec![
                Row {
                    heading: true,
                    ..row("Recipes", None, true)
                },
                row("Recent", None, true),
                Row {
                    heading: true,
                    ..row("Collections", None, true)
                },
                row("Favourites", None, true),
            ],
            ..Content::default()
        };
        let mut state = PanelState::default();
        state.set(&content.rows, 0);
        assert_eq!(state.at(), 1);
        assert_eq!(content.row_height(0), content.group_h);
        assert_eq!(state.apply(Action::Down, &content.rows), Move::Moved);
        assert_eq!(state.apply(Action::Select, &content.rows), Move::Choose(3));
        assert_eq!(state.apply(Action::Up, &content.rows), Move::Moved);
        assert_eq!(state.at(), 1);
    }

    #[test]
    fn initial_focus_falls_back_when_disabled() {
        let rows = vec![row("A", None, false), row("B", None, true)];
        let mut state = PanelState::default();
        state.set(&rows, 0);
        assert_eq!(state.at(), 1);
    }

    #[test]
    fn capped_viewport_scrolls_with_half_row_hints() {
        let rows: Vec<Row> = (0..6)
            .map(|i| row(&format!("Item {i}"), None, true))
            .collect();
        let content = Content {
            rows: rows.clone(),
            capped: true,
            rows_height: 140.0, // fits 3 rows (120) + 1 half-row hint (20)
            one_line_h: 40.0,
            two_line_h: 48.0,
            ..Content::default()
        };
        let mut state = PanelState::default();
        state.set(&rows, 0);
        let vp0 = state.viewport(&content);
        assert_eq!(vp0.first_row, 0);
        assert!(!vp0.show_above);
        assert!(vp0.show_below);
        assert_eq!(vp0.hint_below, 20.0);

        // Move down to row 3: should scroll so row 3 is visible and show_above becomes true.
        for _ in 0..3 {
            state.apply(Action::Down, &rows);
        }
        let vp3 = state.viewport(&content);
        assert!(vp3.first_row >= 1);
        assert!(vp3.show_above);
        assert_eq!(vp3.hint_above, 20.0);
        assert!(vp3.show_below);
    }

    #[test]
    fn accessible_name_joins_label_value_and_selected() {
        let r = Row {
            label: "English".into(),
            value: Some("Dolby Atmos · 7.1".into()),
            drill_in: false,
            selected: true,
            enabled: true,
            ..Row::default()
        };
        assert_eq!(r.accessible_name(), "English, Dolby Atmos · 7.1, Selected");
    }
}
