//! The shell's profile menu (ShellPage ProfilePanel, ui-spec B.4 Profile menu): the panel's surface, the header's
//! profile and server names, and the rows' icons, labels and the focused row's pill, drawn in a slot of its own inside
//! the host's panel. The host keeps every decision and measures every place: which rows show, which is focused and the
//! colours and weights of each state, focus, keys and actions, which stay on its own invisible row buttons. The
//! header's avatar and the panel's shadow stay the host's.
//!
//! Cost: nothing per frame. The rows change state at once, as the host's do (no animation), so a `set` draws again.

use windows::UI::Composition::{Compositor, ContainerVisual};
use windows_core::Result;

use super::gfx::{Graphics, point};
use super::text::{Font, Text};
use crate::icon::Icon;
use crate::log;

super::slot::page_slot!(MenuView);

/// Inter's ascent and descent (ui-tokens.yaml tokens.inter), as the text engine has them.
const ASCENT: f32 = 1984.0 / 2048.0;
const DESCENT: f32 = 494.0 / 2048.0;

/// One line of text where the host laid it out: its box (`[x, y, width, height]`, the height its line), in epx.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Label {
    pub text: String,
    pub rect: [f32; 4],
    pub size: f32,
    pub color: u32,
    pub semibold: bool,
    /// How far right the text may run, in epx (the row's pill or the surface): a focused label is semibold and wider
    /// than the box XAML measured before it repainted, so the box itself is no limit.
    pub right: f32,
}

/// One row: its pill's box (shown when `pill` has alpha), its icon's box and ink, and its label.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub icon: String,
    pub icon_rect: [f32; 4],
    pub icon_color: u32,
    pub pill_rect: [f32; 4],
    pub pill_radius: f32,
    pub pill: u32,
    pub label: Label,
    pub focused: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Content {
    pub surface: [f32; 4],
    pub radius: f32,
    pub color: u32,
    pub name: Label,
    pub server: Label,
    pub rows: Vec<Row>,
}

fn icon_named(name: &str) -> Icon {
    match name {
        "history" => Icon::History,
        "inbox" => Icon::Inbox,
        "settings" => Icon::Settings,
        "users" => Icon::Users,
        "user-plus" => Icon::UserPlus,
        "arrow-left-right" => Icon::ArrowLeftRight,
        "log-out" => Icon::LogOut,
        _ => Icon::User,
    }
}

pub struct MenuView {
    gfx: Graphics,
    root: ContainerVisual,
    window: (f32, f32),
    /// Physical pixels per epx, from the host (the slot is only the panel's size).
    scale: f32,
    content: Content,
    drawn: Vec<super::gfx::Drawn>,
}

impl MenuView {
    pub fn new(
        compositor: &Compositor,
        root: &ContainerVisual,
        window: (f32, f32),
        scale: f32,
        fonts: &std::path::Path,
    ) -> Result<Self> {
        Ok(Self {
            gfx: Graphics::new(compositor, fonts)?,
            root: root.clone(),
            window,
            scale,
            content: Content::default(),
            drawn: Vec::new(),
        })
    }

    pub fn set(&mut self, content: Content) -> Result<()> {
        if content == self.content {
            return Ok(());
        }
        self.content = content;
        self.draw()
    }

    pub fn resize(&mut self, window: (f32, f32), scale: f32) -> Result<()> {
        if window != self.window || scale != self.scale {
            self.window = window;
            self.scale = scale;
            self.draw()?;
        }
        Ok(())
    }

    pub fn recover(&mut self) {
        if self.gfx.is_lost() {
            log::write("graphics device lost: rebuilding the profile menu");
            if self.gfx.recreate_device().is_ok() {
                let _ = self.draw();
            }
        }
    }

    fn label(&self, label: &Label) -> Result<Option<super::gfx::Drawn>> {
        if label.text.is_empty() {
            return Ok(None);
        }
        let scale = self.scale;
        let px = |v: f32| (v * scale).round();
        let line = px(label.rect[3]);
        let size = label.size * scale;
        let drawn = self.gfx.text(&Text {
            text: &label.text,
            font: if label.semibold {
                Font::Semibold
            } else {
                Font::Regular
            },
            size,
            line,
            color: label.color,
            max_width: (px(label.right) - px(label.rect[0])).max(px(label.rect[2])),
            max_lines: 1,
            spacing: 0.0,
        })?;
        // XAML puts a line's baseline at the ascent's share of the line box (ascent / (ascent + descent)); the text
        // engine centres the line box on the ascent and descent. Shift so the baselines meet: a caption whose line box is
        // taller than its text sat 1.5 epx high, a body line about half an epx.
        let xaml = line * ASCENT / (ASCENT + DESCENT);
        let engine = ((line + (ASCENT - DESCENT) * size) / 2.0).round();
        drawn.place(
            px(label.rect[0]),
            (px(label.rect[1]) + xaml).round() - engine,
        )?;
        Ok(Some(drawn))
    }

    fn draw(&mut self) -> Result<()> {
        let children = self.root.Children()?;
        children.RemoveAll()?;
        self.drawn.clear();
        let scale = self.scale;
        let px = |v: f32| (v * scale).round();
        let content = self.content.clone();
        let [x, y, w, h] = content.surface;
        if w > 0.0 && h > 0.0 {
            let surface = self.gfx.fill(content.color, px(w), px(h))?;
            surface.SetOffset(point(px(x), px(y)))?;
            surface.SetClip(&self.gfx.rounded_clip(px(w), px(h), px(content.radius))?)?;
            children.InsertAtTop(&surface)?;
        }
        let mut drawn = Vec::new();
        for label in [&content.name, &content.server] {
            if let Some(text) = self.label(label)? {
                children.InsertAtTop(&text.visual)?;
                drawn.push(text);
            }
        }
        for row in &content.rows {
            let [x, y, w, h] = row.pill_rect;
            if row.pill >> 24 != 0 && w > 0.0 && h > 0.0 {
                let pill = self.gfx.fill(row.pill, px(w), px(h))?;
                pill.SetOffset(point(px(x), px(y)))?;
                pill.SetClip(&self.gfx.rounded_clip(px(w), px(h), px(row.pill_radius))?)?;
                children.InsertAtTop(&pill)?;
            }
            let [ix, iy, side, _] = row.icon_rect;
            let icon = self
                .gfx
                .icon(icon_named(&row.icon), px(side), row.icon_color)?;
            icon.place(px(ix), px(iy))?;
            children.InsertAtTop(&icon.visual)?;
            drawn.push(icon);
            if let Some(text) = self.label(&row.label)? {
                children.InsertAtTop(&text.visual)?;
                drawn.push(text);
            }
        }
        self.drawn = drawn;
        Ok(())
    }
}
