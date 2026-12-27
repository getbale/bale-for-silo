//! The debug build's pane of figures over the film. Its rows come from the host.

use ui::overlay::Piece;

use super::{Label, Place, Side, TEXT, TEXT_QUIET, bordered, rect, width_of};
use crate::player_face::drawing::Drawing;

const COLUMN: f64 = (760.0 - 26.0 - 26.0) / 2.0;
const TOP: f64 = 39.0;
const VIEWPORT: f64 = 254.0;
const NAME_LINE: f64 = 17.2;
const VALUE_LINE: f64 = 15.48;

#[derive(Debug, Default)]
pub struct Pane {
    is_up: bool,
    rows: Vec<(String, String)>,
    offset: f64,
    /// How far it scrolls, as it was drawn last.
    limit: f64,
    changes: u32,
}

impl Pane {
    pub fn is_up(&self) -> bool {
        self.is_up
    }

    pub fn put_up(&mut self, is_up: bool) {
        self.is_up = is_up;
        self.offset = 0.0;
        self.changes += 1;
    }

    /// Counts what it has shown; 0 while there is nothing of it.
    pub fn number(&self) -> u32 {
        if self.is_up && !self.rows.is_empty() {
            self.changes
        } else {
            0
        }
    }

    pub fn describe(&self) -> String {
        let offset = self.offset.round_ties_even();
        format!("{} rows, scroll offset {offset}", self.rows.len())
    }

    pub fn set(&mut self, rows: Vec<(String, String)>) {
        if self.rows != rows {
            self.rows = rows;
            self.changes += 1;
        }
    }

    pub fn scroll(&mut self, by: f64) {
        self.offset = (self.offset + by).clamp(0.0, self.limit);
        self.changes += 1;
    }

    pub fn pieces(&mut self, drawing: &mut dyn Drawing) -> Vec<Piece> {
        if self.number() == 0 {
            return Vec::new();
        }
        let (rows, height) = placed(&self.rows, drawing);
        let viewport = height.min(VIEWPORT);
        self.limit = height - viewport;
        self.offset = self.offset.min(self.limit);
        let frame = [48.0, 26.0, 760.0, viewport + 26.0];
        let mut pieces = vec![
            bordered(frame, 10.0, 0xF413_1417, 0x1AFF_FFFF, 1.0),
            Piece::Clip(rect([61.0, TOP, 734.0, viewport])),
        ];
        for (label, mut place) in rows {
            place[1] += TOP - self.offset;
            if place[1] + place[3] > TOP && place[1] < TOP + viewport {
                pieces.push(label.at(place));
            }
        }
        pieces
    }
}

/// Two columns of rows, before they are scrolled, and their height.
fn placed<'a>(
    rows: &'a [(String, String)],
    drawing: &mut dyn Drawing,
) -> (Vec<(Label<'a>, Place)>, f64) {
    let split = rows.len().div_ceil(2);
    let mut placed = Vec::new();
    let (mut y, mut bottom) = (0.0, 0.0_f64);
    for (index, (name, value)) in rows.iter().enumerate() {
        let is_right = index >= split;
        if index == split {
            y = 0.0;
        }
        let x = 71.0 + if is_right { COLUMN + 26.0 } else { 0.0 };
        let name_width = width_of(drawing, name, 12.9, 500).min(COLUMN - 33.0);
        let width = COLUMN - 32.0 - name_width;
        let wraps = Some((width as f32, VALUE_LINE as f32));
        let height = drawing.measure(value, 12.04, 500, wraps);
        let row = (height + 8.0).max(34.0);
        let label = Label {
            line: Some(NAME_LINE),
            ..Label::new(name, 500, 12.9, TEXT)
        };
        let place = [x, y + (row - NAME_LINE) / 2.0, name_width, NAME_LINE];
        placed.push((label, place));
        if !value.is_empty() {
            let label = Label {
                line: Some(VALUE_LINE),
                side: Side::Right,
                lines: 512,
                ..Label::new(value, 500, 12.04, TEXT_QUIET)
            };
            let place = [
                x + name_width + 12.0,
                y + (row - height) / 2.0,
                width,
                height,
            ];
            placed.push((label, place));
        }
        y += row;
        bottom = bottom.max(y);
    }
    (placed, bottom)
}
