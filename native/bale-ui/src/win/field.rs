//! One text field as XAML drew it over the Rust pages: the pill of the sign-in and profile pages (ui-pages.md B.2
//! item 9, `SkylineAuthFieldStyle` and `PillChrome.Field`) or Search's field (`SkylineSearchTextBoxStyle`), with its
//! icon, placeholder, text, selection, input-method marks and caret. What it holds comes from [`super::entry`].

use std::ops::Range;

use windows::Foundation::Rect;
use windows::UI::Composition::{ContainerVisual, InsetClip, ShapeVisual, SpriteVisual};
use windows_core::{Interface, Result};
use windows_numerics::Vector2;

use super::entry::{Placed, Shown};
use super::gfx::{Drawn, FieldText, Graphics, point, text_x};
use super::motion::Motion;
use super::text::{Font, Text};
use crate::edit::scroll;
use crate::icon::Icon;
use crate::layout::color;

/// `SkylineSearchTextBoxStyle`: white 5.5 % with a white 12 % hairline at rest; focused, #15171C at 80 % with a
/// white 94 % line of two.
const SEARCH_REST: u32 = 0x0EFF_FFFF;
const SEARCH_REST_EDGE: u32 = 0x1FFF_FFFF;
const SEARCH_FOCUSED: u32 = 0xCC15_171C;
const SEARCH_FOCUSED_EDGE: u32 = 0xF0FF_FFFF;
/// Its text, placeholder and icon.
const SEARCH_INK: u32 = 0xFFFF_FFFF;
const SEARCH_HINT: u32 = 0x8FFF_FFFF;
const SEARCH_ICON: u32 = 0xB8FF_FFFF;
/// XAML's Disabled state.
const DISABLED: f32 = 0.4;

/// Which field look.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Sign-in and profile pages: rest fill, white when focused with the focus ring.
    Pill,
    /// Search: a hairline at rest, dark with a bright line when focused.
    Search,
}

/// A field's look and place, in physical pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub kind: Kind,
    pub rect: [f32; 4],
    pub radius: f32,
    /// The icon, its size and its left edge.
    pub icon: Option<(Icon, f32, f32)>,
    /// Where the text starts, and the room kept after it.
    pub text_left: f32,
    pub text_right: f32,
    pub text_size: f32,
    pub hint_size: f32,
    pub line: f32,
    pub placeholder: String,
    /// The focus ring's reach outside the field and its line (the pill only).
    pub ring: (f32, f32),
    pub caret: f32,
    /// Hairlines of the search look at rest and focused.
    pub edges: (f32, f32),
}

impl Look {
    fn room(&self) -> f32 {
        (self.rect[2] - self.text_left - self.text_right).max(1.0)
    }

    fn text_top(&self) -> f32 {
        ((self.rect[3] - self.line) / 2.0).round()
    }

    /// Everything but the place.
    fn same_shape(&self, other: &Self) -> bool {
        let mut moved = other.clone();
        moved.rect[0] = self.rect[0];
        moved.rect[1] = self.rect[1];
        moved == *self
    }
}

pub struct FieldView {
    pub root: ContainerVisual,
    look: Look,
    /// At rest and focused: the fills, the edges or ring, the icons.
    rest: Vec<SpriteVisual>,
    focused: Vec<SpriteVisual>,
    rest_edge: Option<ShapeVisual>,
    focused_edge: Option<ShapeVisual>,
    icons: Vec<Drawn>,
    room: ContainerVisual,
    text: Option<FieldText>,
    drawn_for: Option<DrawnFor>,
    caret: SpriteVisual,
    scroll: f32,
}

#[derive(Clone, PartialEq)]
struct DrawnFor {
    text: String,
    focused: bool,
    enabled: bool,
    selection: Range<usize>,
    caret: usize,
    composition: Option<Range<usize>>,
    target: Option<Range<usize>>,
}

impl FieldView {
    pub fn new(gfx: &Graphics, parent: &ContainerVisual, look: Look) -> Result<Self> {
        let compositor = &gfx.compositor;
        let root = compositor.CreateContainerVisual()?;
        root.SetOffset(point(look.rect[0], look.rect[1]))?;
        parent.Children()?.InsertAtTop(&root)?;
        let children = root.Children()?;
        let (width, height) = (look.rect[2], look.rect[3]);
        let clip = gfx.rounded_clip(width, height, look.radius)?;
        let (rest_fill, focused_fill) = match look.kind {
            Kind::Pill => (color::FIELD, color::PRIMARY),
            Kind::Search => (SEARCH_REST, SEARCH_FOCUSED),
        };
        let rest = gfx.fill(rest_fill, width, height)?;
        let focused = gfx.fill(focused_fill, width, height)?;
        for fill in [&rest, &focused] {
            fill.SetClip(&clip)?;
            children.InsertAtTop(fill)?;
        }
        let (rest_edge, focused_edge) = match look.kind {
            Kind::Pill => {
                let (reach, line) = look.ring;
                let ring = gfx.outline(
                    width + 2.0 * reach,
                    height + 2.0 * reach,
                    look.radius + reach,
                    line,
                )?;
                ring.SetOffset(point(-reach, -reach))?;
                children.InsertAtTop(&ring)?;
                (None, Some(ring))
            }
            Kind::Search => {
                let (thin, thick) = look.edges;
                let quiet = gfx.outline_in(SEARCH_REST_EDGE, width, height, look.radius, thin)?;
                let bright =
                    gfx.outline_in(SEARCH_FOCUSED_EDGE, width, height, look.radius, thick)?;
                children.InsertAtTop(&quiet)?;
                children.InsertAtTop(&bright)?;
                (Some(quiet), Some(bright))
            }
        };
        let mut icons = Vec::new();
        if let Some((icon, size, left)) = look.icon {
            let inks: &[u32] = match look.kind {
                Kind::Pill => &[color::QUATERNARY, color::FIELD_HINT],
                Kind::Search => &[SEARCH_ICON],
            };
            for &ink in inks {
                let drawn = gfx.icon(icon, size, ink)?;
                drawn.place(left, ((height - size) / 2.0).round())?;
                children.InsertAtTop(&drawn.visual)?;
                icons.push(drawn);
            }
        }
        // The text shows through a window the caret also fits in.
        let room = compositor.CreateContainerVisual()?;
        room.SetSize(Vector2 {
            X: look.room() + look.caret,
            Y: height,
        })?;
        room.SetOffset(point(look.text_left, 0.0))?;
        let inset: InsetClip = compositor.CreateInsetClip()?;
        room.SetClip(&inset)?;
        children.InsertAtTop(&room)?;
        let caret_ink = match look.kind {
            Kind::Pill => color::FIELD_INK,
            Kind::Search => SEARCH_INK,
        };
        let caret = gfx.fill(caret_ink, look.caret, look.line)?;
        caret.SetOpacity(0.0)?;
        room.Children()?.InsertAtTop(&caret)?;
        Ok(Self {
            root,
            look,
            rest: vec![rest],
            focused: vec![focused],
            rest_edge,
            focused_edge,
            icons,
            room,
            text: None,
            drawn_for: None,
            caret,
            scroll: 0.0,
        })
    }

    pub fn look(&self) -> &Look {
        &self.look
    }

    /// Whether `look` can be had by moving this view rather than drawing it again.
    pub fn fits(&self, look: &Look) -> bool {
        self.look.same_shape(look)
    }

    pub fn move_to(&mut self, look: Look) -> Result<()> {
        self.root.SetOffset(point(look.rect[0], look.rect[1]))?;
        self.look = look;
        Ok(())
    }

    /// Draws the field as `state` holds it.
    pub fn show(&mut self, gfx: &Graphics, motion: &Motion, state: &Shown) -> Result<()> {
        let focused = state.focused;
        let wanted = DrawnFor {
            text: state.text.clone(),
            focused,
            enabled: state.enabled,
            selection: if focused {
                state.selection.clone()
            } else {
                0..0
            },
            caret: state.caret,
            composition: state.composition.clone().filter(|_| focused),
            target: state.target.clone().filter(|_| focused),
        };
        if self.drawn_for.as_ref() == Some(&wanted) {
            return Ok(());
        }
        let look = &self.look;
        // XAML's visual states switch at once: no fades.
        let on = f32::from(u8::from(focused));
        for fill in &self.focused {
            fill.SetOpacity(on)?;
        }
        for fill in &self.rest {
            fill.SetOpacity(if look.kind == Kind::Search {
                1.0 - on
            } else {
                1.0
            })?;
        }
        if let Some(edge) = &self.rest_edge {
            edge.SetOpacity(1.0 - on)?;
        }
        if let Some(edge) = &self.focused_edge {
            edge.SetOpacity(on)?;
        }
        if self.icons.len() == 2 {
            self.icons[0].visual.SetOpacity(1.0 - on)?;
            self.icons[1].visual.SetOpacity(on)?;
        }
        self.root
            .SetOpacity(if state.enabled { 1.0 } else { DISABLED })?;
        let (ink, hint) = match (look.kind, focused) {
            (Kind::Pill, true) => (color::FIELD_INK, color::FIELD_HINT),
            (Kind::Pill, false) => (color::PRIMARY, color::QUATERNARY),
            (Kind::Search, _) => (SEARCH_INK, SEARCH_HINT),
        };
        let empty = wanted.text.is_empty();
        let text = gfx.field_text(
            &Text {
                text: if empty {
                    &look.placeholder
                } else {
                    &wanted.text
                },
                font: Font::Regular,
                size: if empty {
                    look.hint_size
                } else {
                    look.text_size
                },
                line: look.line,
                color: if empty { hint } else { ink },
                max_width: f32::MAX,
                max_lines: 1,
                spacing: 0.0,
            },
            &wanted.selection,
            wanted.composition.as_ref().filter(|_| !empty),
            wanted.target.as_ref().filter(|_| !empty),
        )?;
        // The new text goes in before the old comes out: no frame without any.
        self.room.Children()?.InsertAtBottom(&text.drawn.visual)?;
        if let Some(old) = self.text.take() {
            self.room.Children()?.Remove(&old.drawn.visual)?;
        }
        let caret = if empty {
            0.0
        } else {
            text_x(&text.layout, wanted.caret)
        };
        let width = if empty { 0.0 } else { text.width };
        let room = look.room();
        self.scroll = scroll(self.scroll, caret, width, room);
        // Text read from the right sits against the right side while it is short.
        let left = if text.right_to_left && !empty {
            (room - width).max(0.0) - self.scroll
        } else {
            -self.scroll
        };
        let top = look.text_top();
        text.drawn.place(left, top)?;
        self.caret.SetOffset(point((left + caret).round(), top))?;
        if focused && state.enabled {
            motion.blink(&self.caret.cast()?)?;
        } else {
            motion.stop_blink(&self.caret.cast()?)?;
        }
        self.text = Some(FieldText { left, ..text });
        self.drawn_for = Some(wanted);
        Ok(())
    }

    /// Where the field and its text are in the window, for the text services; `origin` is the layer's top left.
    pub fn placed(&self, origin: (f32, f32)) -> Placed {
        let look = &self.look;
        let empty = self
            .drawn_for
            .as_ref()
            .is_none_or(|drawn| drawn.text.is_empty());
        let (x, y) = (origin.0 + look.rect[0], origin.1 + look.rect[1]);
        Placed {
            field: Rect {
                X: x,
                Y: y,
                Width: look.rect[2],
                Height: look.rect[3],
            },
            text: self
                .text
                .as_ref()
                .filter(|_| !empty)
                .map(|text| text.layout.clone()),
            left: x + look.text_left + self.text.as_ref().map_or(0.0, |t| t.left),
            top: y + look.text_top(),
            line: look.line,
        }
    }
}
