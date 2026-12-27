//! The Search page: a text field, a password field, and a made-up list filtered by what is typed.

use windows::Foundation::Rect;
use windows::UI::Composition::ContainerVisual;
use windows_core::{Interface, Result};

use super::entry::{self, Shown};
use super::field::{FieldView, Kind, Look};
use super::gfx::{Drawn, Graphics, point};
use super::motion::Motion;
use super::text::{Font, Text};
use crate::icon::Icon;
use crate::layout::{Layout, color, timing};

/// The test page's two fields.
pub const SEARCH: &str = "search";
pub const PASSWORD: &str = "password";
pub const FIELDS: [&str; 2] = [SEARCH, PASSWORD];

pub struct SearchView {
    pub root: ContainerVisual,
    /// Everything on the page, moved up when the keyboard would cover the active field.
    page: ContainerVisual,
    fields: Vec<FieldView>,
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

/// The fields' places, in physical pixels.
struct Places {
    left: f32,
    width: f32,
    height: f32,
    icon: f32,
    icon_left: f32,
    text_left: f32,
    line: f32,
    caret: f32,
    scale: f32,
}

impl Places {
    fn look(&self, layout: &Layout, top: f32, icon: Icon, placeholder: &str) -> Look {
        let scale = self.scale;
        let px = |epx: f32| (epx * scale).round();
        Look {
            kind: Kind::Pill,
            rect: [self.left, top, self.width, self.height],
            radius: self.height / 2.0,
            icon: Some((icon, self.icon, self.icon_left)),
            text_left: self.text_left,
            text_right: self.icon_left,
            text_size: layout.body.size * scale,
            hint_size: layout.body.size * scale,
            line: self.line,
            placeholder: placeholder.to_owned(),
            ring: (px(layout.focus_reach), px(layout.focus_line)),
            caret: self.caret,
            edges: (0.0, 0.0),
            free_below: 0.0,
        }
    }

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
            line,
            caret: px(layout.focus_line / 2.0).max(1.0),
            scale,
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
        let mut fields = Vec::new();
        for (index, (icon, placeholder)) in [(Icon::Search, "Search"), (Icon::Lock, "Password")]
            .into_iter()
            .enumerate()
        {
            let look = places.look(layout, px(top + index as f32 * pitch), icon, placeholder);
            fields.push(FieldView::new(gfx, &page, look)?);
        }
        let list = compositor.CreateContainerVisual()?;
        let list_at = (
            places.left,
            px(top + FIELDS.len() as f32 * pitch + layout.gap_m),
        );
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
        state: &[Shown],
        titles: &[String],
    ) -> Result<()> {
        let places = Places::new(layout, scale);
        // Keep the active field clear of the keyboard.
        let mut lift = 0.0;
        let (_, occluded) = entry::keyboard();
        if let Some(active) = state.iter().position(|field| field.focused)
            && occluded.Height > 0.0
        {
            let top = self.fields[active].look().rect[1];
            let bottom = top + places.height + (layout.gap_m * scale).round();
            let safe = (layout.safe_top() * scale).round();
            lift = (bottom - occluded.Y).clamp(0.0, (top - safe).max(0.0));
        }
        self.lift = lift;
        motion.slide_y(&self.page.cast()?, -lift, timing::SCROLL)?;
        for (field, shown) in self.fields.iter_mut().zip(state) {
            field.show(gfx, motion, shown)?;
            entry::set_placed(&shown.id, field.placed((0.0, -lift)));
        }
        let text = state.first().map_or("", |field| field.text.as_str());
        self.show_list(gfx, layout, scale, text, titles)
    }

    /// A field's box, where the keyboard left it.
    pub fn field_box(&self, field: usize) -> Rect {
        let [x, y, width, height] = self.fields[field].look().rect;
        Rect {
            X: x,
            Y: y - self.lift,
            Width: width,
            Height: height,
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
