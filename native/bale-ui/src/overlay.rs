//! What is drawn over the film beside the controls (the pills, the Up Next card, a skip's feedback, the buffering bar,
//! the start screen), as pieces in epx from the layer's top left. `win::overlay` draws them; a part is drawn again only
//! when its pieces changed, and a countdown keeps running through a redraw of the pieces around it.

use std::path::PathBuf;

/// One piece of a part, in epx.
#[derive(Clone, Debug, PartialEq)]
pub enum Piece {
    SkipLift {
        y: f32,
        animate: bool,
    },
    ArtworkText,
    StartShade([f32; 4]),
    Fade(f32),
    LoadingBar {
        rect: [f32; 4],
        animate: bool,
        timeline: bool,
    },
    BufferShade([f32; 4]),
    SkipChip {
        rect: [f32; 4],
        change: String,
        landing: String,
    },
    TransportShade([f32; 4]),
    /// A rounded box with an optional border inside its edge (a XAML Border).
    Box {
        rect: [f32; 4],
        radius: f32,
        fill: u32,
        border: u32,
        border_width: f32,
    },
    /// Text in its XAML box: `weight` 400 to 700; `centered` lines are centred on the widest.
    Text {
        rect: [f32; 4],
        text: String,
        weight: u16,
        size: f32,
        line: f32,
        color: u32,
        lines: u32,
        centered: bool,
        right: bool,
        system_font: Option<String>,
        spacing: f32,
        /// XAML laid out this tracked line without ellipsizing.
        fits_in_xaml: bool,
    },
    Clip([f32; 4]),
    Fill(Fill),
    Picture {
        rect: [f32; 4],
        radius: f32,
        path: PathBuf,
        blur: f32,
        logo: bool,
    },
}

/// A countdown fill: from `from` to `to` (0 to 1 of the box's width) over `ms`, linear; `ms` 0 holds it at `from`.
/// `grow`: a rounded box as wide as the fill (a XAML Border whose width is the fill); else the box clipped from the
/// left to the fill's width (a capsule's fill clipped to its shape).
#[derive(Clone, Debug, PartialEq)]
pub struct Fill {
    pub rect: [f32; 4],
    pub radius: f32,
    pub color: u32,
    pub grow: bool,
    pub from: f32,
    pub to: f32,
    pub ms: f32,
}

impl Fill {
    /// The same countdown, whatever its colour.
    pub fn same_run(&self, other: &Fill) -> bool {
        Fill {
            color: 0,
            ..self.clone()
        } == Fill {
            color: 0,
            ..other.clone()
        }
    }
}
