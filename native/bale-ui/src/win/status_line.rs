//! Draws the line that says what became of a card's menu (layout in `crate::status_line`), in a container that the host owns.
//! It has no focus and no keys, and is there at once.

use std::path::Path;

use windows::UI::Composition::{Compositor, ContainerVisual};
use windows_core::Result;

use super::gfx::Graphics;
use super::overlay::{Part, Piece};
use super::text::{Font, Text};
use crate::status_line::{
    BORDER, BORDER_COLOR, LINE, RADIUS, SURFACE, TEXT_COLOR, TEXT_SIZE, place, text_room,
};

/// More than its words need in the narrowest window.
const MOST_LINES: u32 = 8;

pub struct StatusLineView {
    gfx: Graphics,
    part: Part,
}

impl StatusLineView {
    pub fn new(compositor: &Compositor, root: &ContainerVisual, fonts: &Path) -> Result<Self> {
        let gfx = Graphics::new(compositor, fonts)?;
        let part = Part::new(&gfx, root)?;
        Ok(Self { gfx, part })
    }

    /// Draws `text` in a window of this size, at `scale` pixels per unit of it.
    pub fn show(&mut self, window: (f32, f32), scale: f32, text: &str) -> Result<()> {
        let room = text_room(window);
        let style = Text {
            text,
            font: Font::Regular,
            size: TEXT_SIZE * scale,
            line: (LINE * scale).round(),
            color: TEXT_COLOR,
            max_width: (room * scale).round() + 1.0,
            max_lines: MOST_LINES,
            spacing: 0.0,
        };
        let width = (self.gfx.advance(&style)? / scale).min(room);
        let lines = self.gfx.line_count(&style)?;
        let at = place(window, width, lines);
        let panel = Piece::Box {
            rect: at.panel,
            radius: RADIUS,
            fill: SURFACE,
            border: BORDER_COLOR,
            border_width: BORDER,
        };
        let words = Piece::Text {
            rect: at.text,
            text: text.to_owned(),
            weight: 400,
            size: TEXT_SIZE,
            line: LINE,
            color: TEXT_COLOR,
            lines,
            centered: false,
            right: false,
            system_font: None,
            spacing: 0.0,
            fits_in_xaml: false,
        };
        self.part.reset()?;
        self.part.set(&self.gfx, vec![panel, words], scale)
    }
}
