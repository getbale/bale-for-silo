//! Customize Home (ui-pages.md B.2 item 8, Home sections; HomeSectionsPage), drawn for a host that keeps the layout,
//! the editor and every action: the title, the pills Add row, Options and Done on the title line, one column of row
//! cards (grip, name over its Server/Yours tag and title count, three thumbnails, the eye), the hidden group under
//! its heading, the message and the hint line. The list scrolls as the XAML list (VerticalListFadeHost and
//! SettingsScroll.Reveal without the pivot): the focused card's ring kept clear of the fades at the list's edges.
//! The row options and Add row panels and the reset prompt stay XAML. Events: focus, a pill chosen, Select or Right
//! on a row, a grabbed row's step, the thumbnails wanted.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use windows::UI::Composition::{Compositor, ContainerVisual, Visual};
use windows_core::{Interface, Result};
use windows_numerics::Vector2;

use super::gfx::{Drawn, EdgeFade, Fade, Graphics, point};
use super::motion::Motion;
use super::pictures::{Fit, Loader, UploadBudget};
use super::system::{GpuMemory, Memory, UiThread};
use super::text::{Font, Text};
use crate::home_sections::{At, Move, Sections, ThumbnailRequests};
use crate::icon::Icon;
use crate::input::Action;
use crate::layout::{Layout, TextSize, XBOX, color, scale_for, timing};
use crate::log;
use crate::trueline::{Item as Part, Rect, Screen};

super::slot::page_slot!(HomeSectionsView);

/// LayoutColors: the rest fill of a card (FillOnDark at RestFillOpacity), the pills' fill and quiet label, the
/// focused text, the destructive ink for a failed save.
const REST_FILL: f32 = 0.06;
const PILL_FILL: f32 = 0.10;
const PILL_LABEL: f32 = 0.60;
const FOCUSED_TEXT: u32 = 0xFF11_1111;
const DESTRUCTIVE: u32 = 0xFFFF_6B78;
const TERTIARY: u32 = 0xFFC8_CCD2;
/// The group heading's letter spacing (.06 em).
const HEADING_TRACKING: f32 = 0.06;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Loading,
    Rest,
    Grabbed,
    /// Saving, resetting, the Add row list loading: keys wait.
    Busy,
    /// A XAML panel or the prompt is open.
    Panel,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub name: String,
    /// "Server" or "Yours".
    pub tag: String,
    pub count: String,
    pub hidden: bool,
    /// Up to three picture keys.
    pub thumbs: Vec<String>,
    /// What Narrator says.
    pub label: String,
}

/// HomeSectionsLayout, in epx.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Places {
    pub title_top: f32,
    pub pills_top: f32,
    pub pill: f32,
    pub list_top: f32,
    pub hint_top: f32,
    pub card: (f32, f32, f32),
    pub card_gap: f32,
    pub icon: f32,
    pub thumb: (f32, f32, f32),
    pub badge: (f32, f32),
    pub hidden_inset: f32,
    pub hidden_opacity: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Content {
    pub mode: Mode,
    pub title: String,
    pub pills: Vec<String>,
    pub rows: Vec<Row>,
    /// The rows before the hidden group.
    pub visible: usize,
    pub heading: String,
    pub message: Option<String>,
    pub hint: String,
    pub hint_error: bool,
    pub places: Places,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// Focus moved: 0 a pill, 1 a row; its index; its name.
    Focus(i32, i32, String),
    Pill(usize),
    /// A row's Select, with the row's top on the page (epx) for a panel that hangs from it.
    Select(usize, f32),
    Options(usize, f32),
    Step(i32),
    Want(String),
}

pub struct HomeSectionsView {
    gfx: Graphics,
    motion: Motion,
    ui: UiThread,
    events: Arc<dyn Fn(Event) + Send + Sync>,
    root: ContainerVisual,
    head: ContainerVisual,
    clip: ContainerVisual,
    host: ContainerVisual,
    list: ContainerVisual,
    fades: Option<[EdgeFade; 2]>,
    window: (f32, f32),
    content: Content,
    model: Sections,
    offset: f32,
    loader: Loader,
    files: HashMap<String, Option<PathBuf>>,
    requests: ThumbnailRequests,
    thumbs: HashMap<String, Drawn>,
    active: bool,
    rebuilding: bool,
    _drawn: Vec<Drawn>,
    marks: Vec<(String, String, [f32; 4])>,
}

fn new_loader(ui: &UiThread) -> Result<Loader> {
    let notify = ui.clone();
    Loader::new(move || {
        notify.post_idle(|| {
            with("pictures", HomeSectionsView::show_pictures);
        });
    })
    .map_err(|error| {
        windows_core::Error::new(windows::Win32::Foundation::E_FAIL, error.to_string())
    })
}

impl HomeSectionsView {
    pub fn new(
        compositor: &Compositor,
        root: &ContainerVisual,
        window: (f32, f32),
        fonts: &std::path::Path,
        ui: UiThread,
        events: Arc<dyn Fn(Event) + Send + Sync>,
    ) -> Result<Self> {
        let gfx = Graphics::new(compositor, fonts)?;
        let head = compositor.CreateContainerVisual()?;
        let clip = compositor.CreateContainerVisual()?;
        let host = compositor.CreateContainerVisual()?;
        let list = compositor.CreateContainerVisual()?;
        host.Children()?.InsertAtTop(&list)?;
        clip.Children()?.InsertAtTop(&host)?;
        root.Children()?.InsertAtTop(&clip)?;
        root.Children()?.InsertAtTop(&head)?;
        Ok(Self {
            gfx,
            motion: Motion::new(compositor)?,
            loader: new_loader(&ui)?,
            ui,
            events,
            root: root.clone(),
            head,
            clip,
            host,
            list,
            fades: None,
            window,
            content: Content::default(),
            model: Sections::default(),
            offset: 0.0,
            files: HashMap::new(),
            requests: ThumbnailRequests::default(),
            thumbs: HashMap::new(),
            active: true,
            rebuilding: false,
            _drawn: Vec::new(),
            marks: Vec::new(),
        })
    }

    fn send(&self, event: Event) {
        let events = self.events.clone();
        self.ui.post(move || events(event));
    }

    fn scale(&self) -> f32 {
        scale_for(self.window, &XBOX)
    }

    fn px(&self, epx: f32) -> f32 {
        (epx * self.scale()).round()
    }

    /// The page as the host has it now.
    pub fn set(&mut self, content: Content) -> Result<()> {
        if content == self.content {
            return Ok(());
        }
        let told = (self.model.at(), self.focus_name());
        let places_changed = content.places != self.content.places;
        self.content = content;
        self.model
            .set(self.content.rows.len(), self.content.mode == Mode::Grabbed);
        if places_changed {
            self.drop_fades()?;
        }
        self.draw(false)?;
        self.want();
        if told != (self.model.at(), self.focus_name()) {
            self.tell();
        }
        Ok(())
    }

    /// Focus on a pill (`row` false) or a row, at once.
    pub fn focus(&mut self, row: bool, index: usize) -> Result<()> {
        let at = if row { At::Row(index) } else { At::Pill(index) };
        self.model.focus(at);
        self.model
            .set(self.content.rows.len(), self.content.mode == Mode::Grabbed);
        self.draw(true)?;
        self.tell();
        Ok(())
    }

    pub fn input(&mut self, action: Action) -> Result<Move> {
        if matches!(self.content.mode, Mode::Busy | Mode::Panel | Mode::Loading)
            && action != Action::Back
            && !(self.content.mode == Mode::Loading && matches!(self.model.at(), At::Pill(_)))
        {
            return Ok(Move::Nothing);
        }
        let moved = self.model.apply(action);
        match moved {
            Move::Moved => {
                self.draw(true)?;
                self.tell();
            }
            Move::Pill(p) => self.send(Event::Pill(p)),
            Move::Select(i) => {
                let top = self.row_top(i).unwrap_or(self.viewport().0);
                self.send(Event::Select(i, top));
            }
            Move::Options(i) => {
                if let Some(top) = self.row_top(i) {
                    self.send(Event::Options(i, top));
                }
            }
            Move::Step(s) => self.send(Event::Step(s)),
            _ => {}
        }
        Ok(moved)
    }

    /// Row <i>'s top on the page as drawn now (the list's top plus its place, less the scroll).
    fn row_top(&self, i: usize) -> Option<f32> {
        self.rows_layout()
            .0
            .get(i)
            .map(|top| self.viewport().0 + top - self.offset)
    }

    fn tell(&self) {
        let (kind, index) = match self.model.at() {
            At::Pill(p) => (0, p),
            At::Row(i) => (1, i),
        };
        self.send(Event::Focus(
            kind,
            i32::try_from(index).unwrap_or(i32::MAX),
            self.focus_name(),
        ));
    }

    pub fn focus_name(&self) -> String {
        match self.model.at() {
            At::Pill(p) => self.content.pills.get(p).cloned().unwrap_or_default(),
            At::Row(i) => self
                .content
                .rows
                .get(i)
                .map(|r| r.label.clone())
                .unwrap_or_default(),
        }
    }

    pub fn at(&self) -> At {
        self.model.at()
    }

    pub fn grabbed(&self) -> bool {
        self.model.grabbed()
    }

    /// The mode, the rows, the visible ones, the thumbnails shown, the scroll in epx.
    pub fn stats(&self) -> (&'static str, usize, usize, usize, f32) {
        let mode = match self.content.mode {
            Mode::Loading => "loading",
            Mode::Rest => "rest",
            Mode::Grabbed => "grabbed",
            Mode::Busy => "busy",
            Mode::Panel => "panel",
        };
        (
            mode,
            self.content.rows.len(),
            self.content.visible,
            self.thumbs.len(),
            self.offset,
        )
    }

    /// Each row's top in the list's content and the list's height, in epx (the XAML StackPanel: padding S, rows S
    /// apart, the hidden heading one S under the last visible row).
    fn rows_layout(&self) -> (Vec<f32>, Option<f32>, f32) {
        let layout = Layout::new(XBOX);
        let p = &self.content.places;
        let mut y = layout.gap_s;
        let mut tops = Vec::new();
        let mut heading = None;
        for i in 0..self.content.rows.len() {
            if i == self.content.visible {
                heading = Some(y + layout.gap_s);
                y += layout.gap_s + layout.caption.line + p.card_gap;
            }
            tops.push(y);
            y += p.card.1 + p.card_gap;
        }
        let extent = if tops.is_empty() {
            2.0 * layout.gap_s
        } else {
            y - p.card_gap + layout.gap_s
        };
        (tops, heading, extent)
    }

    fn viewport(&self) -> (f32, f32) {
        let layout = Layout::new(XBOX);
        let p = &self.content.places;
        (
            p.list_top - layout.gap_s,
            (p.hint_top - p.list_top).max(0.0),
        )
    }

    fn depth(&self) -> f32 {
        let layout = Layout::new(XBOX);
        let pitch = self.content.places.card.1 + layout.gap_s;
        (0.75 * pitch).min(self.viewport().1 / 2.0)
    }

    #[allow(clippy::too_many_arguments)]
    fn text(
        &self,
        text: &str,
        font: Font,
        style: TextSize,
        ink: u32,
        width: f32,
        spacing: f32,
    ) -> Result<Drawn> {
        let scale = self.scale();
        self.gfx.text(&Text {
            text,
            font,
            size: style.size * scale,
            line: self.px(style.line),
            color: ink,
            max_width: self.px(width).max(1.0),
            max_lines: 1,
            spacing: spacing * scale,
        })
    }

    fn drop_fades(&mut self) -> Result<()> {
        if let Some(fades) = self.fades.take() {
            for fade in fades {
                self.root.Children()?.Remove(&fade.visual)?;
            }
        }
        Ok(())
    }

    fn ensure_fades(&mut self) -> Result<()> {
        if self.fades.is_some() || self.content.places.hint_top <= 0.0 {
            return Ok(());
        }
        let layout = Layout::new(XBOX);
        let (top, height) = self.viewport();
        let left = self.px(layout.content_left - layout.focus_reach);
        let band = Vector2 {
            X: self.px(layout.content_right + layout.focus_reach) - left,
            Y: self.px(self.depth()),
        };
        let upper = self.gfx.edge_fade(
            &self.host.cast()?,
            point(left, self.px(top)),
            band,
            Fade::Down,
        )?;
        let lower = self.gfx.edge_fade(
            &self.host.cast()?,
            point(left, self.px(top + height) - band.Y),
            band,
            Fade::Up,
        )?;
        for fade in [&upper, &lower] {
            fade.visual.SetOpacity(0.0)?;
            self.root.Children()?.InsertAtTop(&fade.visual)?;
        }
        self.fades = Some([upper, lower]);
        Ok(())
    }

    fn draw(&mut self, animate: bool) -> Result<()> {
        self.head.Children()?.RemoveAll()?;
        self.list.Children()?.RemoveAll()?;
        self.marks.clear();
        if self.content.places.hint_top <= 0.0 {
            self._drawn = Vec::new();
            return Ok(());
        }
        let layout = Layout::new(XBOX);
        let p = self.content.places.clone();
        let (width, height) = self.window;
        self.clip.SetSize(Vector2 {
            X: width,
            Y: height,
        })?;
        self.ensure_fades()?;
        let mut drawn = Vec::new();
        let head = self.head.Children()?;
        let focus = self.active.then(|| self.model.at());

        // The title and the pills on the title line.
        let title = self.text(
            &self.content.title,
            Font::Bold,
            layout.page_title,
            color::PRIMARY,
            layout.content_right - layout.content_left,
            0.0,
        )?;
        title.place(self.px(layout.content_left), self.px(p.title_top))?;
        head.InsertAtTop(&title.visual)?;
        self.marks
            .push(("title".into(), self.content.title.clone(), title.rect()?));
        drawn.push(title);
        let pill_h = self.px(p.pill);
        let radius = (pill_h / 2.0).round();
        let pad = self.px(layout.gap_m);
        let mut right = self.px(layout.content_right);
        for (k, label) in self.content.pills.clone().iter().enumerate().rev() {
            let focused = focus == Some(At::Pill(k));
            let ink = if focused {
                color::PRIMARY
            } else {
                color::with_alpha(color::PRIMARY, PILL_LABEL)
            };
            let text = self.gfx.text(&Text {
                text: label,
                font: Font::Regular,
                size: layout.body.size * self.scale(),
                line: pill_h,
                color: ink,
                max_width: self.px(layout.content_right - layout.content_left),
                max_lines: 1,
                spacing: 0.0,
            })?;
            let w = text.visual.Size()?.X - 2.0 * text.inset as f32 + 2.0 * pad;
            let x = right - w;
            let visual = self.gfx.compositor.CreateContainerVisual()?;
            visual.SetOffset(point(x, self.px(p.pills_top)))?;
            let fill = self
                .gfx
                .fill(color::with_alpha(color::PRIMARY, PILL_FILL), w, pill_h)?;
            fill.SetClip(&self.gfx.rounded_clip(w, pill_h, radius)?)?;
            visual.Children()?.InsertAtTop(&fill)?;
            text.place(pad, 0.0)?;
            visual.Children()?.InsertAtTop(&text.visual)?;
            if focused {
                visual.Children()?.InsertAtTop(&self.gfx.outline_in(
                    color::PRIMARY,
                    w,
                    pill_h,
                    radius,
                    self.px(layout.focus_line),
                )?)?;
            }
            head.InsertAtTop(&visual)?;
            self.marks.push((
                format!("pill{k}"),
                label.clone(),
                [x, self.px(p.pills_top), w, pill_h],
            ));
            drawn.push(text);
            right = x - self.px(layout.gap_s);
        }

        // The message (loading, failed, no rows) and the hint on the bottom line.
        if let Some(message) = &self.content.message {
            let text = self.text(
                message,
                Font::Regular,
                layout.body,
                color::SECONDARY,
                layout.content_right - layout.content_left,
                0.0,
            )?;
            text.place(self.px(layout.content_left), self.px(p.list_top))?;
            head.InsertAtTop(&text.visual)?;
            drawn.push(text);
        }
        let hint = self.text(
            &self.content.hint,
            Font::Regular,
            layout.caption,
            if self.content.hint_error {
                DESTRUCTIVE
            } else {
                color::SECONDARY
            },
            layout.content_right - layout.content_left,
            0.0,
        )?;
        hint.place(self.px(layout.content_left), self.px(p.hint_top))?;
        head.InsertAtTop(&hint.visual)?;
        drawn.push(hint);

        // The rows, in the list's content; the list scrolls inside the viewport.
        let (tops, heading, extent) = self.rows_layout();
        let (view_top, view_h) = self.viewport();
        let left = layout.content_left;
        let row_w = layout.content_right - layout.content_left;
        if let Some(y) = heading {
            let text = self.text(
                &self.content.heading,
                Font::Regular,
                layout.caption,
                TERTIARY,
                row_w,
                layout.caption.size * HEADING_TRACKING,
            )?;
            text.place(self.px(left + p.hidden_inset), self.px(y))?;
            self.list.Children()?.InsertAtTop(&text.visual)?;
            drawn.push(text);
        }
        for (i, row) in self.content.rows.clone().iter().enumerate() {
            let focused = focus == Some(At::Row(i));
            let grabbed = focused && self.model.grabbed();
            let card = self.draw_row(row, focused, grabbed, &mut drawn)?;
            card.SetOffset(point(self.px(left), self.px(tops[i])))?;
            self.list.Children()?.InsertAtTop(&card)?;
        }

        // The scroll: the focused row's ring kept clear of the fades; the list keeps its place otherwise.
        let max = (extent - view_h).max(0.0);
        let mut target = self.offset.clamp(0.0, max);
        if let At::Row(i) = self.model.at()
            && let Some(&top) = tops.get(i)
        {
            target = crate::settings::focus_offset(
                target,
                (
                    top - layout.focus_reach,
                    top + p.card.1 + layout.focus_reach,
                ),
                view_h,
                max,
                self.depth(),
            );
        }
        self.offset = target;
        let y = self.px(view_top) - self.px(target);
        if animate {
            self.motion
                .slide_y(&self.list.cast::<Visual>()?, y, timing::SCROLL)?;
        } else {
            self.list.SetOffset(point(0.0, y))?;
        }
        for (i, &top) in tops.iter().enumerate() {
            let row = &self.content.rows[i];
            self.marks.push((
                format!("row{i}"),
                row.label.clone(),
                [
                    self.px(left),
                    self.px(view_top + top - target),
                    self.px(row_w),
                    self.px(p.card.1),
                ],
            ));
        }
        // Faded where there is more beyond an edge, clipped a fade's depth further there.
        let (more_up, more_down) = (max > 0.0 && target > 0.0, target < max - 0.01);
        let depth = self.px(self.depth());
        let inset_top = self.px(view_top) + if more_up { depth } else { 0.0 };
        let inset_bottom =
            height - self.px(view_top + view_h) + if more_down { depth } else { 0.0 };
        self.clip
            .SetClip(&self.gfx.compositor.CreateInsetClipWithInsets(
                0.0,
                inset_top,
                0.0,
                inset_bottom.max(0.0),
            )?)?;
        if let Some([upper, lower]) = &self.fades {
            upper.visual.SetOpacity(if more_up { 1.0 } else { 0.0 })?;
            lower.visual.SetOpacity(if more_down { 1.0 } else { 0.0 })?;
        }
        self._drawn = drawn;
        Ok(())
    }

    /// One row card (render home_card): white when focused, the rest fill otherwise; a hidden row dimmed unless
    /// focused; the focus ring around it.
    fn draw_row(
        &self,
        row: &Row,
        focused: bool,
        grabbed: bool,
        drawn: &mut Vec<Drawn>,
    ) -> Result<ContainerVisual> {
        let layout = Layout::new(XBOX);
        let p = &self.content.places;
        let compositor = &self.gfx.compositor;
        let visual = compositor.CreateContainerVisual()?;
        let (w, h, radius) = (
            self.px(layout.content_right - layout.content_left),
            self.px(p.card.1),
            self.px(p.card.2),
        );
        let ink = if focused {
            FOCUSED_TEXT
        } else {
            color::PRIMARY
        };
        let sub = if focused {
            FOCUSED_TEXT
        } else {
            color::QUATERNARY
        };
        let fill = self.gfx.fill(
            if focused {
                color::PRIMARY
            } else {
                color::with_alpha(color::PRIMARY, REST_FILL)
            },
            w,
            h,
        )?;
        fill.SetClip(&self.gfx.rounded_clip(w, h, radius)?)?;
        visual.Children()?.InsertAtTop(&fill)?;
        if row.hidden && !focused {
            visual.SetOpacity(p.hidden_opacity)?;
        }
        let pad = self.px(p.card.0);
        let gap = self.px(layout.gap_m);
        let icon = self.px(p.icon);
        let icon_y = ((h - icon) / 2.0).round();
        let handle = if grabbed {
            Icon::ChevronsUpDown
        } else if row.hidden {
            Icon::EyeOff
        } else {
            Icon::GripVertical
        };
        let glyph = self.gfx.icon(handle, icon, sub)?;
        glyph.place(pad, icon_y)?;
        visual.Children()?.InsertAtTop(&glyph.visual)?;
        drawn.push(glyph);
        let eye = self
            .gfx
            .icon(if row.hidden { Icon::EyeOff } else { Icon::Eye }, icon, sub)?;
        let eye_x = w - pad - icon;
        eye.place(eye_x, icon_y)?;
        visual.Children()?.InsertAtTop(&eye.visual)?;
        drawn.push(eye);
        // Three thumbnails, S apart, ending one M before the eye.
        let (tw, th, tr) = (self.px(p.thumb.0), self.px(p.thumb.1), self.px(p.thumb.2));
        let gap_s = self.px(layout.gap_s);
        let thumbs_left = eye_x - gap - 3.0 * tw - 2.0 * gap_s;
        for k in 0..3 {
            let x = thumbs_left + k as f32 * (tw + gap_s);
            let y = ((h - th) / 2.0).round();
            let rest = self
                .gfx
                .fill(color::with_alpha(color::PRIMARY, REST_FILL), tw, th)?;
            rest.SetClip(&self.gfx.rounded_clip(tw, th, tr)?)?;
            rest.SetOffset(point(x, y))?;
            visual.Children()?.InsertAtTop(&rest)?;
            if let Some(picture) = row.thumbs.get(k).and_then(|key| self.thumbs.get(key)) {
                let sprite = compositor.CreateSpriteVisual()?;
                sprite.SetBrush(&picture.visual.Brush()?)?;
                sprite.SetSize(Vector2 { X: tw, Y: th })?;
                sprite.SetClip(&self.gfx.rounded_clip(tw, th, tr)?)?;
                sprite.SetOffset(point(x, y))?;
                visual.Children()?.InsertAtTop(&sprite)?;
            }
        }
        // The name over the tag and the count, centred on the card.
        let caption_x = pad + icon + gap;
        let room = ((thumbs_left - gap - caption_x) / self.scale()).max(1.0);
        let border = self.px(layout.focus_line / 2.0).max(1.0);
        let block = self.px(layout.body.line) + self.px(layout.caption.line) + 2.0 * border;
        let top = ((h - block) / 2.0).round();
        let name = self.text(
            &row.name,
            if focused {
                Font::Semibold
            } else {
                Font::Medium
            },
            layout.body,
            ink,
            room,
            0.0,
        )?;
        name.place(caption_x, top)?;
        visual.Children()?.InsertAtTop(&name.visual)?;
        drawn.push(name);
        let meta_y = top + self.px(layout.body.line);
        let tag = self.text(&row.tag, Font::Regular, layout.caption, sub, room, 0.0)?;
        let tag_w = tag.visual.Size()?.X - 2.0 * tag.inset as f32;
        let badge_pad = self.px(p.badge.0);
        let box_w = tag_w + 2.0 * badge_pad + 2.0 * border;
        let box_h = self.px(layout.caption.line) + 2.0 * border;
        visual.Children()?.InsertAtTop(&{
            let outline = self.gfx.outline_in(
                sub,
                box_w,
                box_h,
                self.px(p.badge.1).min(box_h / 2.0),
                border,
            )?;
            outline.SetOffset(point(caption_x, meta_y))?;
            outline
        })?;
        tag.place(caption_x + border + badge_pad, meta_y + border)?;
        visual.Children()?.InsertAtTop(&tag.visual)?;
        drawn.push(tag);
        if !row.count.is_empty() {
            let count = self.text(&row.count, Font::Regular, layout.caption, sub, room, 0.0)?;
            count.place(caption_x + box_w + gap_s, meta_y + border)?;
            visual.Children()?.InsertAtTop(&count.visual)?;
            drawn.push(count);
        }
        if focused {
            let reach = self.px(layout.focus_reach);
            let ring = self.gfx.outline(
                w + 2.0 * reach,
                h + 2.0 * reach,
                radius + reach,
                self.px(layout.focus_line),
            )?;
            ring.SetOffset(point(-reach, -reach))?;
            visual.Children()?.InsertAtTop(&ring)?;
        }
        Ok(visual)
    }

    fn want(&mut self) {
        let mut keys = Vec::new();
        for row in &self.content.rows {
            for key in &row.thumbs {
                if !self.files.contains_key(key) && self.requests.asked.insert(key.clone()) {
                    keys.push(key.clone());
                }
            }
        }
        if keys.is_empty() {
            return;
        }
        self.send(Event::Want(json_keys(&keys)));
    }

    /// The file of the picture `key`; none: it can't be had.
    pub fn picture(&mut self, key: &str, path: Option<PathBuf>) -> Result<()> {
        // A file requested again after resize may be delivered twice.
        if !self.requests.asked.remove(key) {
            return Ok(());
        }
        self.files.insert(key.to_owned(), path.clone());
        if let Some(path) = path {
            let p = &self.content.places;
            let size = (self.px(p.thumb.0) as u32, self.px(p.thumb.1) as u32);
            let id = self.loader.request(&path, size, Fit::Centre, 0);
            self.requests.decoding.insert(id, key.to_owned());
        }
        Ok(())
    }

    fn show_pictures(&mut self) -> Result<()> {
        let budget = UploadBudget::start();
        let mut any = false;
        while let Some((id, picture)) = self.loader.take_finished() {
            let Some(key) = self.requests.decoding.remove(&id) else {
                continue;
            };
            match picture {
                Ok(pixels) => {
                    let drawn = self.gfx.picture(&pixels)?;
                    self.thumbs.insert(key, drawn);
                    any = true;
                }
                Err(error) => log::write(&format!("home sections thumbnail: {error}")),
            }
            if budget.spent() {
                self.ui.post_idle(|| {
                    with("pictures", HomeSectionsView::show_pictures);
                });
                break;
            }
        }
        if any {
            self.draw(false)?;
        }
        Ok(())
    }

    pub fn set_active(&mut self, active: bool) -> Result<()> {
        if active != self.active {
            self.active = active;
            self.draw(false)?;
        }
        Ok(())
    }

    fn reset_thumbnails(&mut self) {
        for id in self.requests.reset() {
            self.loader.cancel(id);
        }
        self.thumbs.clear();
        self.files.clear();
    }

    pub fn resize(&mut self, window: (f32, f32)) -> Result<()> {
        if window != self.window {
            self.window = window;
            self.drop_fades()?;
            self.reset_thumbnails();
            self.draw(false)?;
            self.want();
        }
        Ok(())
    }

    pub fn set_accent(&mut self, argb: u32) -> Result<()> {
        let _ = self.gfx.accent.set(argb);
        Ok(())
    }

    pub fn check_device(&mut self) {
        self.recover();
    }

    fn recover(&mut self) {
        if !self.rebuilding && self.gfx.is_lost() {
            log::write("graphics device lost: rebuilding Customize Home");
            self.rebuilding = true;
            self.ui.post_idle(|| {
                with("rebuild", HomeSectionsView::rebuild);
            });
        }
    }

    pub fn rebuild(&mut self) -> Result<()> {
        self.rebuilding = false;
        self.gfx.recreate_device()?;
        self.reset_thumbnails();
        self.loader = new_loader(&self.ui)?;
        self.fades = None;
        self.clip.Children()?.RemoveAll()?;
        self.clip.Children()?.InsertAtTop(&self.host)?;
        self.draw(false)?;
        self.want();
        Ok(())
    }

    pub fn trim(&self) {
        self.gfx.trim();
    }

    pub fn memory(&self) -> Memory {
        self.gfx.memory()
    }

    pub fn gpu_memory(&self) -> Result<GpuMemory> {
        self.gfx.gpu_memory()
    }

    pub fn trueline(&self) -> Option<String> {
        let layout = Layout::new(XBOX);
        let scale = self.scale();
        let size = (self.window.0 / scale, self.window.1 / scale);
        let mut screen = Screen::new("Rust home sections", &layout, size, false);
        for (id, name, px) in &self.marks {
            let kind = if id == "title" { "text" } else { "button" };
            let mut part = Part::new(
                id.as_str(),
                kind,
                name.as_str(),
                Rect::from_px(*px, scale, (0.0, 0.0)),
            );
            if id.starts_with("pill") {
                part = part.with("spaced", "pills");
            }
            if id.starts_with("row") {
                part = part.with("spaced", "rows");
            }
            screen.push(part);
        }
        Some(screen.to_json())
    }
}

/// The keys as a JSON array of strings.
fn json_keys(keys: &[String]) -> String {
    let mut out = String::from("[");
    for (k, key) in keys.iter().enumerate() {
        if k > 0 {
            out.push(',');
        }
        out.push('"');
        for c in key.chars() {
            match c {
                '"' => out.push_str("\\\""),
                '\\' => out.push_str("\\\\"),
                c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
                c => out.push(c),
            }
        }
        out.push('"');
    }
    out.push(']');
    out
}
