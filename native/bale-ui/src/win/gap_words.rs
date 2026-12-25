//! The words in the middle of a card for upcoming or missing episodes (ui-components.md "Upcoming and missing episodes").

use windows_core::Result;

use super::card::CardView;
use super::gfx::Graphics;
use super::text::{Font, Text};
use crate::detail_page::GapWords;
use crate::layout::{Layout, Slots, color};

/// Two lines, one unit apart, centred on the card's art.
pub fn put_gap_words(
    gfx: &Graphics,
    layout: &Layout,
    scale: f32,
    slots: &Slots,
    card: &mut CardView,
    words: &GapWords,
) -> Result<()> {
    let px = |epx: f32| (epx * scale).round();
    let (width, height) = (px(slots.width), px(slots.height));
    let unit = layout.platform.height / 270.0;
    let (heading_line, date_line) = (px(layout.heading.line), px(layout.body.line));
    let top = ((height - heading_line - px(unit) - date_line) / 2.0).round();
    let heading = Text {
        text: &words.heading,
        font: Font::Semibold,
        size: layout.heading.size * scale,
        line: heading_line,
        color: color::PRIMARY,
        max_width: width - 2.0 * px(layout.gap_m),
        max_lines: 1,
        spacing: 0.0,
    };
    let date = Text {
        text: &words.date,
        font: Font::Regular,
        size: layout.body.size * scale,
        line: date_line,
        color: color::SECONDARY,
        ..heading
    };
    for (text, y) in [(heading, top), (date, top + heading_line + px(unit))] {
        let drawn = gfx.text(&text)?;
        let ink = drawn.visual.Size()?.X - 2.0 * drawn.inset as f32;
        drawn.place(((width - ink) / 2.0).round(), y)?;
        card.put_over(drawn)?;
    }
    Ok(())
}
