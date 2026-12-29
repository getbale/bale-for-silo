//! Search's People rail (ui-pages.md B.2 item 5): the heading and a row of round photos with names, Detail's cast
//! circles in the poster slots, in the grid's leading row. It scrolls up and away with the results; Left and Right
//! slide its strip by whole slots ([`crate::rail::Rail`]), under the row-end fade.

use windows::UI::Composition::{ContainerVisual, Visual};
use windows_core::{Interface, Result};
use windows_numerics::Vector2;

use super::card::Rings;
use super::gfx::{Drawn, Graphics, point};
use super::motion::Motion;
use super::row_edges::RowEdges;
use super::text::{Font, Text};
use crate::grid_content::{PEOPLE, PersonItem};
use crate::icon::Icon;
use crate::layout::{Layout, color, timing};
use crate::rail::Rail;
use crate::trueline::{CardParts, Item as Part, Rect, Screen, push_card};

/// A circle, its photo once decoded, and the name under it.
pub struct PersonCard {
    visual: ContainerVisual,
    art: ContainerVisual,
    pub picture: Option<Drawn>,
    pub request: Option<u64>,
    name: Drawn,
    _placeholder: Option<Drawn>,
}

pub struct PeopleRow {
    /// In the grid's scrolling visual, at the leading row's top.
    pub visual: ContainerVisual,
    strip: ContainerVisual,
    heading: Drawn,
    pub cards: Vec<PersonCard>,
    rings: Rings,
    focused: Option<usize>,
    _edges: RowEdges,
}

/// From the heading's top to the end of a name's second line.
fn height(layout: &Layout) -> f32 {
    layout.heading_to_art + layout.cast.height + layout.gap_s + 2.0 * layout.body.line
}

impl PeopleRow {
    /// The rail at `top` (epx, the leading row's art top) in `parent`; `width`: the window's, in pixels.
    pub fn new(
        gfx: &Graphics,
        layout: &Layout,
        scale: f32,
        people: &[PersonItem],
        (top, width): (f32, f32),
        parent: &ContainerVisual,
    ) -> Result<Self> {
        let px = |epx: f32| (epx * scale).round();
        let visual = gfx.compositor.CreateContainerVisual()?;
        visual.SetOffset(point(0.0, px(top)))?;
        let edges = RowEdges::new(gfx, layout, scale, (width, px(height(layout))), &visual)?;
        // As Detail's section headings: semibold, primary, one line on the content's left edge.
        let heading = gfx.text(&Text {
            text: PEOPLE,
            font: Font::Semibold,
            size: layout.heading.size * scale,
            line: px(layout.heading.line),
            color: color::PRIMARY,
            max_width: px(layout.content_right - layout.content_left),
            max_lines: 1,
            spacing: 0.0,
        })?;
        heading.place(px(layout.content_left), 0.0)?;
        edges.host.Children()?.InsertAtTop(&heading.visual)?;
        let strip = gfx.compositor.CreateContainerVisual()?;
        strip.SetOffset(point(0.0, px(layout.heading_to_art)))?;
        edges.host.Children()?.InsertAtTop(&strip)?;
        let cast = layout.cast;
        let mut cards = Vec::with_capacity(people.len());
        for (index, person) in people.iter().enumerate() {
            let card = person_card(gfx, layout, scale, person)?;
            card.visual
                .SetOffset(point(px(cast.left + index as f32 * cast.pitch), 0.0))?;
            strip.Children()?.InsertAtTop(&card.visual)?;
            cards.push(card);
        }
        let rings = Rings::new(gfx, &strip, layout, scale, &cast)?;
        parent.Children()?.InsertAtTop(&visual)?;
        Ok(Self {
            visual,
            strip,
            heading,
            cards,
            rings,
            focused: None,
            _edges: edges,
        })
    }

    /// The strip on the rail's first visible person, the ring and the bright name on `focused`.
    pub fn place(
        &mut self,
        motion: &Motion,
        layout: &Layout,
        scale: f32,
        rail: &Rail,
        focused: Option<usize>,
        animate: bool,
    ) -> Result<()> {
        let px = |epx: f32| (epx * scale).round();
        let cast = layout.cast;
        let x = -px(rail.first() as f32 * cast.pitch);
        if animate {
            motion.slide_x(&self.strip.cast::<Visual>()?, x, timing::SCROLL)?;
        } else {
            self.strip.SetOffset(point(x, px(layout.heading_to_art)))?;
        }
        if self.focused != focused {
            for (index, on) in [(self.focused, false), (focused, true)] {
                if let Some(card) = index.and_then(|i| self.cards.get(i)) {
                    let to = if on { 1.0 } else { color::TERTIARY_OPACITY };
                    motion.fade(&card.name.visual.cast()?, to, timing::FOCUS)?;
                }
            }
            let at = focused.map(|i| (px(cast.left + i as f32 * cast.pitch), 0.0));
            self.rings.show(motion, at)?;
            self.focused = focused;
        }
        Ok(())
    }

    /// Shows person `index`'s decoded photo.
    pub fn show_picture(&mut self, motion: &Motion, index: usize, drawn: Drawn) -> Result<()> {
        let Some(card) = self.cards.get_mut(index) else {
            return Ok(());
        };
        drawn.visual.SetOpacity(0.0)?;
        card.art.Children()?.InsertAtTop(&drawn.visual)?;
        motion.fade(&drawn.visual.cast()?, 1.0, timing::FOCUS)?;
        card.picture = Some(drawn);
        Ok(())
    }

    /// The rail's parts for Trueline at rest, `y` its top on screen (epx), `first` its first visible person.
    pub fn trueline(
        &self,
        screen: &mut Screen,
        layout: &Layout,
        scale: f32,
        (y, first): (f32, usize),
        focused: Option<usize>,
    ) {
        if let Ok(px) = self.heading.rect() {
            screen.push(
                Part::new(
                    "people-heading",
                    "text",
                    "People heading",
                    Rect::from_px(px, scale, (0.0, y)),
                )
                .with("edge", "left")
                .with("ink", true),
            );
        }
        let cast = layout.cast;
        let art_y = y + layout.heading_to_art;
        let row = "people";
        screen.push(Part::new(
            row,
            "row",
            "People",
            Rect::new(
                0.0,
                art_y,
                layout.platform.width,
                cast.height + layout.gap_s + layout.body.line + layout.caption.line,
            ),
        ));
        for (index, card) in self.cards.iter().enumerate().skip(first) {
            let column = index - first;
            if column >= cast.count {
                break;
            }
            let slot_x = layout.poster.left + column as f32 * layout.poster.pitch;
            let art = Rect::new(
                cast.left + column as f32 * cast.pitch,
                art_y,
                cast.width,
                cast.height,
            );
            let ring = (focused == Some(index)).then_some(layout.focus_reach);
            let id = format!("{row}-card{column}");
            let parts = CardParts {
                art: Rect::new(slot_x, art_y, layout.poster.width, cast.height),
                corner: 0.0,
                ring: ring
                    .map(|r| Rect::new(art.x - r, art.y - r, art.w + 2.0 * r, art.h + 2.0 * r)),
                ..CardParts::default()
            };
            push_card(screen, &id, row, &parts);
            screen.push(
                Part::new(format!("{id}-photo"), "mark", "person photo", art)
                    .with("in", id.as_str())
                    .with("centre", "x"),
            );
            if let Ok(px) = card.name.rect() {
                screen.push(
                    Part::new(
                        format!("{id}-name"),
                        "text",
                        "person name",
                        Rect::from_px(px, scale, (art.x, art_y)),
                    )
                    .with("in", id.as_str())
                    .with("centre", "x")
                    .with("ink", true),
                );
            }
        }
    }
}

/// The contact mark in the middle of the circle, `side` pixels across, of someone without a photo.
pub(super) fn person_mark(gfx: &Graphics, side: f32) -> Result<Drawn> {
    let mark = (side * 0.4).round();
    let icon = gfx.icon(Icon::User, mark, color::QUATERNARY)?;
    let inset = ((side - mark) / 2.0).round();
    icon.place(inset, inset)?;
    Ok(icon)
}

/// Detail's cast card without the role (its name may take the role's line): the circle (the panel fill, and the contact mark while there is no photo),
/// and the name centred under it in the poster slot's width.
fn person_card(
    gfx: &Graphics,
    layout: &Layout,
    scale: f32,
    person: &PersonItem,
) -> Result<PersonCard> {
    let px = |epx: f32| (epx * scale).round();
    let side = px(layout.cast.width);
    let slot = px(layout.poster.width);
    let visual = gfx.compositor.CreateContainerVisual()?;
    let art = gfx.compositor.CreateContainerVisual()?;
    art.SetSize(Vector2 { X: side, Y: side })?;
    art.SetClip(&gfx.rounded_clip(side, side, side / 2.0)?)?;
    art.Children()?
        .InsertAtBottom(&gfx.fill(color::PANEL, side, side)?)?;
    let placeholder = if person.picture.is_none() {
        let icon = person_mark(gfx, side)?;
        art.Children()?.InsertAtTop(&icon.visual)?;
        Some(icon)
    } else {
        None
    };
    visual.Children()?.InsertAtTop(&art)?;
    let text = Text {
        text: &person.name,
        font: Font::Semibold,
        size: layout.body.size * scale,
        line: px(layout.body.line),
        color: color::PRIMARY,
        max_width: slot,
        // No role line here: the name may wrap into its room, two lines then "…" (B.2 item 2, owner 12-12).
        max_lines: 2,
        spacing: 0.0,
    };
    let wraps = gfx.text_height(&text)? > text.line;
    let name = if wraps {
        gfx.text_centered(&text)?
    } else {
        gfx.text(&text)?
    };
    // Centred on the photo by its typeset advance (a cut or wrapped name by its drawn width, its lines each
    // centred), as Detail's cast names.
    let drawn_width = name.visual.Size()?.X - 2.0 * name.inset as f32;
    let advance = if wraps {
        drawn_width
    } else {
        gfx.advance(&text)?.min(drawn_width)
    };
    name.place(((side - advance) / 2.0).round(), side + px(layout.gap_s))?;
    name.visual.SetOpacity(color::TERTIARY_OPACITY)?;
    visual.Children()?.InsertAtTop(&name.visual)?;
    Ok(PersonCard {
        visual,
        art,
        picture: None,
        request: None,
        name,
        _placeholder: placeholder,
    })
}
