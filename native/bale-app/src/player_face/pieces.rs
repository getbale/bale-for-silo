//! What lies over the film, as pieces for the drawing: each of these makes one part from how it stands. The places are in
//! epx from the layer's top left (docs/ui/ui-components.md §B.3 and §B.4).

mod loading;
mod notices;

use std::path::Path;

use ui::overlay::Piece;

pub use loading::{FADE_MS, WaitBar, start_layers, wait_bar};
pub use notices::{CardLook, FillRun, PillLook, SkipLook, card, feedback, quality_pill, skip_pill};

use super::drawing::Drawing;

pub const TEXT: u32 = 0xFFED_EDED;
const TEXT_QUIET: u32 = 0x99ED_EDED;
const WHITE: u32 = 0xFFFF_FFFF;
/// Inter's own line, its ascent and descent.
const INTER_LINE: f64 = 1.21;

/// x, y, width, height.
type Place = [f64; 4];

/// To the hundredth, as the host's drawing always had its places: half a hundredth goes to the even one.
fn hundredth(value: f64) -> f32 {
    ((value * 100.0).round_ties_even() / 100.0) as f32
}

/// The host kept its places as f32 before it rounded them.
fn rect(place: Place) -> [f32; 4] {
    place.map(|value| hundredth(f64::from(value as f32)))
}

fn plain(place: Place, radius: f64, fill: u32) -> Piece {
    bordered(place, radius, fill, 0, 0.0)
}

fn bordered(place: Place, radius: f64, fill: u32, border: u32, border_width: f64) -> Piece {
    Piece::Box {
        rect: rect(place),
        radius: hundredth(radius),
        fill,
        border,
        border_width: hundredth(border_width),
    }
}

fn picture(place: Place, radius: f64, path: &Path) -> Piece {
    Piece::Picture {
        rect: rect(place),
        radius: hundredth(radius),
        path: path.to_owned(),
        blur: 0.0,
        logo: false,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    Left,
    Centre,
    Right,
}

struct Label<'a> {
    text: &'a str,
    weight: u16,
    size: f64,
    /// None: the font's own line.
    line: Option<f64>,
    color: u32,
    side: Side,
    lines: u32,
    spacing: f64,
}

impl<'a> Label<'a> {
    fn new(text: &'a str, weight: u16, size: f64, color: u32) -> Self {
        Self {
            text,
            weight,
            size,
            line: None,
            color,
            side: Side::Left,
            lines: 1,
            spacing: 0.0,
        }
    }

    fn at(self, place: Place) -> Piece {
        Piece::Text {
            rect: rect(place),
            text: self.text.to_owned(),
            weight: self.weight,
            size: hundredth(self.size),
            line: hundredth(self.line.unwrap_or(self.size * INTER_LINE)),
            color: self.color,
            lines: self.lines,
            centered: self.side == Side::Centre,
            right: self.side == Side::Right,
            system_font: None,
            spacing: self.spacing as f32,
            fits_in_xaml: false,
        }
    }
}

fn width_of(drawing: &mut dyn Drawing, text: &str, size: f64, weight: u32) -> f64 {
    drawing.measure(text, size as f32, weight, None)
}

#[cfg(any(test, feature = "debug-probes"))]
pub mod stats;
