//! The Search page: a text field, a password field, and a made-up list filtered by what is typed.

use std::ops::Range;

use windows::Foundation::Rect;
use windows::UI::Composition::{
    CompositionClip, Compositor, ContainerVisual, InsetClip, ShapeVisual, SpriteVisual, Visual,
};
use windows_core::{Interface, Result};
use windows_numerics::Vector2;

use super::entry::{self, FIELDS, Fields, PASSWORD, Placed, SEARCH};
use super::gfx::{Drawn, FieldText, Graphics, point};
use super::motion::Motion;
use super::text::{Font, Text};
use crate::edit::scroll;
use crate::icon::Icon;
use crate::layout::{Layout, color, timing};

pub struct SearchView {
    pub root: ContainerVisual,
    /// Everything on the page, moved up when the keyboard would cover the active field.
    page: ContainerVisual,
    fields: [FieldView; FIELDS],
    list: ContainerVisual,
    lines: Vec<Drawn>,
    shown: Option<String>,
    /// How far the keyboard pushes the page up.
    lift: f32,
    /// The titles listed and their tops in the list, whose place and line size follow.
    found: Vec<(String, f32)>,
    list_at: (f32, f32),
    list_size: (f32, f32),
}

struct FieldView {
    top: f32,
    white: SpriteVisual,
    ring: ShapeVisual,
    icons: [Drawn; 2],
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
    selection: Range<usize>,
    composition: Option<Range<usize>>,
    target: Option<Range<usize>>,
}

/// The fields' places, in physical pixels.
struct Places {
    left: f32,
    width: f32,
    height: f32,
    icon: f32,
    icon_left: f32,
    text_left: f32,
    room: f32,
    text_top: f32,
    line: f32,
    caret: f32,
}

impl Places {
    fn new(layout: &Layout, scale: f32) -> Self {
        let px = |epx: f32| (epx * scale).round();
        let pad = px(layout.gap_m);
        let icon = px(layout.field_icon);
        let (width, height) = (px(layout.synopsis_width), px(layout.button_height));
        let text_left = pad + icon + px(layout.gap_s);
        let line = px(layout.body.line);
        Self {
            left: px(layout.content_left),
            width,
            height,
            icon,
            icon_left: pad,
            text_left,
            room: width - text_left - pad,
            text_top: ((height - line) / 2.0).round(),
            line,
            caret: px(layout.focus_line / 2.0).max(1.0),
        }
    }
}

impl SearchView {
    pub fn new(gfx: &Graphics, layout: &Layout, scale: f32) -> Result<Self> {
        let px = |epx: f32| (epx * scale).round();
        let compositor = &gfx.compositor;
        let root = compositor.CreateContainerVisual()?;
        let page = compositor.CreateContainerVisual()?;
        root.Children()?.InsertAtTop(&page)?;
        let places = Places::new(layout, scale);
        let top = layout.bar_top + layout.bar_height + layout.gap_l;
        let pitch = layout.button_height + layout.gap_s;
        let field = |index: usize, icon| {
            FieldView::new(
                gfx,
                &page,
                layout,
                scale,
                &places,
                px(top + index as f32 * pitch),
                icon,
            )
        };
        let fields = [field(SEARCH, Icon::Search)?, field(PASSWORD, Icon::Lock)?];
        let list = compositor.CreateContainerVisual()?;
        let list_at = (places.left, px(top + FIELDS as f32 * pitch + layout.gap_m));
        list.SetOffset(point(list_at.0, list_at.1))?;
        page.Children()?.InsertAtTop(&list)?;
        Ok(Self {
            root,
            page,
            fields,
            list,
            lines: Vec::new(),
            shown: None,
            lift: 0.0,
            found: Vec::new(),
            list_at,
            list_size: (
                px(layout.content_right - layout.content_left),
                px(layout.body.line),
            ),
        })
    }

    /// Shows the fields as they are, and the part of `titles` the search text picks.
    pub fn show(
        &mut self,
        gfx: &Graphics,
        motion: &Motion,
        layout: &Layout,
        scale: f32,
        state: &Fields,
        titles: &[String],
    ) -> Result<()> {
        let places = Places::new(layout, scale);
        // Keep the active field clear of the keyboard.
        let mut lift = 0.0;
        if let Some(active) = state.active
            && state.occluded.Height > 0.0
        {
            let bottom = self.fields[active].top + places.height + (layout.gap_m * scale).round();
            let safe = (layout.safe_top() * scale).round();
            lift =
                (bottom - state.occluded.Y).clamp(0.0, (self.fields[active].top - safe).max(0.0));
        }
        self.lift = lift;
        motion.slide_y(&self.page.cast()?, -lift, timing::SCROLL)?;
        for (index, field) in self.fields.iter_mut().enumerate() {
            field.show(gfx, motion, layout, scale, &places, state, index)?;
            entry::set_placed(index, field.placed(&places, lift));
        }
        self.show_list(gfx, layout, scale, &state.text, titles)
    }

    /// A field's box, where the keyboard left it.
    pub fn field_box(&self, field: usize, layout: &Layout, scale: f32) -> Rect {
        let field = self.fields[field].field_box(&Places::new(layout, scale));
        Rect {
            Y: field.Y - self.lift,
            ..field
        }
    }

    /// The titles listed, each with its box.
    pub fn results(&self) -> impl Iterator<Item = (&str, Rect)> {
        self.found.iter().map(|(title, top)| {
            let rect = Rect {
                X: self.list_at.0,
                Y: self.list_at.1 + top - self.lift,
                Width: self.list_size.0,
                Height: self.list_size.1,
            };
            (title.as_str(), rect)
        })
    }

    fn show_list(
        &mut self,
        gfx: &Graphics,
        layout: &Layout,
        scale: f32,
        text: &str,
        titles: &[String],
    ) -> Result<()> {
        if self.shown.as_deref() == Some(text) {
            return Ok(());
        }
        let px = |epx: f32| (epx * scale).round();
        self.list.Children()?.RemoveAll()?;
        self.lines.clear();
        let wanted = text.trim().to_lowercase();
        let found: Vec<_> = titles
            .iter()
            .filter(|title| title.to_lowercase().contains(&wanted))
            .collect();
        let echo = if text.is_empty() {
            "Type to filter the list".to_owned()
        } else {
            format!("“{text}”: {} of {}", found.len(), titles.len())
        };
        let lines = std::iter::once((echo.as_str(), color::QUATERNARY))
            .chain(found.iter().map(|title| (title.as_str(), color::PRIMARY)));
        for (index, (text, color)) in lines.enumerate() {
            let line = gfx.text(&Text {
                text,
                font: Font::Regular,
                size: layout.body.size * scale,
                line: px(layout.body.line),
                color,
                max_width: px(layout.content_right - layout.content_left),
                max_lines: 1,
                spacing: 0.0,
            })?;
            line.place(0.0, px(index as f32 * (layout.body.line + layout.gap_s)))?;
            self.list.Children()?.InsertAtTop(&line.visual)?;
            self.lines.push(line);
        }
        let step = layout.body.line + layout.gap_s;
        self.found = (1..)
            .zip(found)
            .map(|(line, title)| (title.clone(), px(line as f32 * step)))
            .collect();
        self.shown = Some(text.to_owned());
        Ok(())
    }
}

impl FieldView {
    fn new(
        gfx: &Graphics,
        page: &ContainerVisual,
        layout: &Layout,
        scale: f32,
        places: &Places,
        top: f32,
        icon: Icon,
    ) -> Result<Self> {
        let px = |epx: f32| (epx * scale).round();
        let compositor: &Compositor = &gfx.compositor;
        let field = compositor.CreateContainerVisual()?;
        field.SetOffset(point(places.left, top))?;
        page.Children()?.InsertAtTop(&field)?;
        let children = field.Children()?;
        let (width, height) = (places.width, places.height);
        let pill: CompositionClip = gfx.rounded_clip(width, height, height / 2.0)?;
        let rest = gfx.fill(color::FIELD, width, height)?;
        let white = gfx.fill(color::PRIMARY, width, height)?;
        white.SetOpacity(0.0)?;
        for fill in [&rest, &white] {
            fill.SetClip(&pill)?;
            children.InsertAtTop(fill)?;
        }
        let reach = px(layout.focus_reach);
        let ring = gfx.outline(
            width + 2.0 * reach,
            height + 2.0 * reach,
            height / 2.0 + reach,
            px(layout.focus_line),
        )?;
        ring.SetOffset(point(-reach, -reach))?;
        ring.SetOpacity(0.0)?;
        children.InsertAtTop(&ring)?;
        let icons =
            [color::QUATERNARY, color::FIELD_HINT].map(|color| gfx.icon(icon, places.icon, color));
        let [quiet, dark] = icons;
        let icons = [quiet?, dark?];
        for icon in &icons {
            icon.place(places.icon_left, (height - places.icon) / 2.0)?;
            children.InsertAtTop(&icon.visual)?;
        }
        icons[1].visual.SetOpacity(0.0)?;

        // The text shows through a window the caret also fits in.
        let room = compositor.CreateContainerVisual()?;
        room.SetSize(Vector2 {
            X: places.room + places.caret,
            Y: height,
        })?;
        room.SetOffset(point(places.text_left, 0.0))?;
        let clip: InsetClip = compositor.CreateInsetClip()?;
        room.SetClip(&clip)?;
        children.InsertAtTop(&room)?;
        let caret = gfx.fill(color::FIELD_INK, places.caret, places.line)?;
        caret.SetOpacity(0.0)?;
        room.Children()?.InsertAtTop(&caret)?;
        Ok(Self {
            top,
            white,
            ring,
            icons,
            room,
            text: None,
            drawn_for: None,
            caret,
            scroll: 0.0,
        })
    }

    #[expect(clippy::too_many_arguments, reason = "the page's, passed down")]
    fn show(
        &mut self,
        gfx: &Graphics,
        motion: &Motion,
        layout: &Layout,
        scale: f32,
        places: &Places,
        state: &Fields,
        index: usize,
    ) -> Result<()> {
        let focused = state.active == Some(index);
        let wanted = DrawnFor {
            text: state.shown(index),
            focused,
            selection: if focused {
                state.selections[index].clone()
            } else {
                0..0
            },
            composition: state.composition.clone().filter(|_| focused),
            target: state.target.clone().filter(|_| focused),
        };
        if self.drawn_for.as_ref() == Some(&wanted) {
            return Ok(());
        }
        let refocused = self.drawn_for.as_ref().map(|d| d.focused) != Some(focused);
        if refocused {
            let on = f32::from(u8::from(focused));
            for (visual, to) in [
                (self.white.cast::<Visual>()?, on),
                (self.ring.cast()?, on),
                (self.icons[0].visual.cast()?, 1.0 - on),
                (self.icons[1].visual.cast()?, on),
            ] {
                motion.fade(&visual, to, timing::FOCUS)?;
            }
        }
        let ink = if focused {
            color::FIELD_INK
        } else {
            color::PRIMARY
        };
        let hint = if focused {
            color::FIELD_HINT
        } else {
            color::QUATERNARY
        };
        let empty = wanted.text.is_empty();
        let placeholder = if index == PASSWORD {
            "Password"
        } else {
            "Search"
        };
        let text = gfx.field_text(
            &Text {
                text: if empty { placeholder } else { &wanted.text },
                font: Font::Regular,
                size: layout.body.size * scale,
                line: places.line,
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
            super::gfx::text_x(&text.layout, state.carets[index])
        };
        let width = if empty { 0.0 } else { text.width };
        self.scroll = scroll(self.scroll, caret, width, places.room);
        // Text read from the right sits against the right side while it is short.
        let left = if text.right_to_left {
            (places.room - width).max(0.0) - self.scroll
        } else {
            -self.scroll
        };
        text.drawn.place(left, places.text_top)?;
        self.caret
            .SetOffset(point((left + caret).round(), places.text_top))?;
        if focused {
            motion.blink(&self.caret.cast()?)?;
        } else {
            motion.stop_blink(&self.caret.cast()?)?;
        }
        self.text = Some(FieldText { left, ..text });
        self.drawn_for = Some(wanted);
        Ok(())
    }

    fn field_box(&self, places: &Places) -> Rect {
        Rect {
            X: places.left,
            Y: self.top,
            Width: places.width,
            Height: places.height,
        }
    }

    fn placed(&self, places: &Places, lift: f32) -> Placed {
        let field = self.field_box(places);
        let empty = self
            .drawn_for
            .as_ref()
            .is_none_or(|drawn| drawn.text.is_empty());
        Placed {
            field: Rect {
                Y: field.Y - lift,
                ..field
            },
            text: self
                .text
                .as_ref()
                .filter(|_| !empty)
                .map(|text| text.layout.clone()),
            left: places.left + places.text_left + self.text.as_ref().map_or(0.0, |t| t.left),
            top: self.top - lift + places.text_top,
            line: places.line,
        }
    }
}
