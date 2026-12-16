//! The shared menu panel (ui-components.md B.3 items 3–4; OverlayMenuPanel), drawn in its own slot over
//! whatever page is open, Rust or XAML: 40% scrim, floating surface (`#1C1E23`, panel radius, floating shadow),
//! optional header with "‹ " drill-in prefix and capped count, rows (24u two lines / 20u one line, `›` or `✓`),
//! pill focus (radius = height / 2), row-by-row scrolling with faded half-row hints, and 120 ms open fade/scale.

use std::sync::Arc;

use windows::UI::Composition::{Compositor, ContainerVisual, Visual};
use windows_core::{Interface, Result};

use super::gfx::{Drawn, Graphics, Shade, point};
use super::motion::Motion;
use super::system::{GpuMemory, Memory, UiThread};
use super::text::{Font, Text};
use crate::input::Action;
use crate::layout::{Layout, XBOX, color, scale_for};
use crate::log;
use crate::panel::{Content, Move, PanelState};
use windows_numerics::Vector3;

super::slot::page_slot!(PanelView);

/// Colors matching `OverlayMenuPanel.xaml.cs` and `ui-spec.md §2.2`.
const SURFACE: u32 = 0xFF1C_1E23;
const SURFACE_CLEAR: u32 = 0x001C_1E23;
const FOCUSED_TEXT: u32 = 0xFF11_1111;
const COUNT_TEXT: u32 = 0xFF8A_8E96;
const REST_DETAILS: u32 = 0xFFC8_CCD2;
const FOCUS_DETAILS: u32 = 0xFF55_5555;
const DIVIDER: u32 = 0x1AFF_FFFF;
pub(super) const DISABLED: f32 = 0.4;
/// A muted row (still focusable): LibraryPanelRow.RowOpacity's 0.45.
const MUTED: f32 = 0.45;
const OPEN_MS: u64 = 120;
const PANEL_SHADES: [Shade; 2] = [
    Shade {
        color: 0xFF00_0000,
        opacity: 0.48,
        blur: 16.0,
        y: 6.0,
    },
    Shade {
        color: 0xFF00_0000,
        opacity: 0.24,
        blur: 4.0,
        y: 1.0,
    },
];

pub use crate::panel::Row;

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Focus(usize, String),
    Choose(usize),
    Back,
}

pub struct PanelView {
    gfx: Graphics,
    ui: UiThread,
    events: Arc<dyn Fn(Event) + Send + Sync>,
    layer: ContainerVisual,
    window: (f32, f32),
    content: Content,
    state: PanelState,
    active: bool,
    animated: bool,
    rebuilding: bool,
    _drawn: Vec<Drawn>,
}

impl PanelView {
    pub fn new(
        compositor: &Compositor,
        root: &ContainerVisual,
        window: (f32, f32),
        fonts: &std::path::Path,
        ui: UiThread,
        events: Arc<dyn Fn(Event) + Send + Sync>,
    ) -> Result<Self> {
        let gfx = Graphics::new(compositor, fonts)?;
        let layer = compositor.CreateContainerVisual()?;
        root.Children()?.InsertAtTop(&layer)?;
        Ok(Self {
            gfx,
            ui,
            events,
            layer,
            window,
            content: Content::default(),
            state: PanelState::default(),
            active: true,
            animated: false,
            rebuilding: false,
            _drawn: Vec::new(),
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

    pub fn set(&mut self, content: Content) -> Result<()> {
        let focus = content.focus;
        self.state.set(&content.rows, focus);
        self.content = content;
        self.draw()?;
        self.tell();
        Ok(())
    }

    /// New row state for the open panel (a toggle chosen): focus and scroll stay where they are.
    pub fn update(&mut self, content: Content) -> Result<()> {
        let name = self.focus_name();
        let at = self.state.at();
        self.state.keep(&content.rows);
        self.content = content;
        self.draw()?;
        if self.state.at() != at || self.focus_name() != name {
            self.tell();
        }
        Ok(())
    }

    /// The open content, for the stats readout.
    pub fn content(&self) -> &Content {
        &self.content
    }

    pub fn first_row(&self) -> usize {
        self.state.first_row()
    }

    pub fn input(&mut self, action: Action) -> Result<Move> {
        let moved = self.state.apply(action, &self.content.rows);
        match moved {
            Move::Moved => {
                self.draw()?;
                self.tell();
            }
            Move::Choose(i) => self.send(Event::Choose(i)),
            Move::Back => self.send(Event::Back),
            Move::Nothing => {}
        }
        Ok(moved)
    }

    fn tell(&self) {
        self.send(Event::Focus(self.state.at(), self.focus_name()));
    }

    pub fn focus_name(&self) -> String {
        self.content
            .rows
            .get(self.state.at())
            .map(Row::accessible_name)
            .unwrap_or_default()
    }

    pub fn at(&self) -> usize {
        self.state.at()
    }

    pub fn stats(&self) -> (usize, String, [f32; 4]) {
        (
            self.content.rows.len(),
            self.content.title.clone(),
            self.content.panel,
        )
    }

    fn style(
        &self,
        font: Font,
        size: crate::layout::TextSize,
        ink: u32,
        width: f32,
        lines: u32,
    ) -> Text<'static> {
        Text {
            text: "",
            font,
            size: size.size * self.scale(),
            line: self.px(size.line),
            color: ink,
            max_width: width.max(1.0),
            max_lines: lines,
            spacing: 0.0,
        }
    }

    fn draw(&mut self) -> Result<()> {
        self.layer.Children()?.RemoveAll()?;
        let [left_epx, top_epx, width_epx, height_epx] = self.content.panel;
        if self.content.rows.is_empty() || width_epx <= 0.0 || height_epx <= 0.0 {
            self._drawn = Vec::new();
            return Ok(());
        }

        let layout = Layout::new(XBOX);
        let scale = self.scale();
        let (win_w, win_h) = self.window;
        let compositor = self.gfx.compositor.clone();
        let mut drawn = Vec::new();
        let layer = self.layer.Children()?;

        if self.content.scrim > 0.0 {
            layer.InsertAtTop(&self.gfx.fill(
                color::with_alpha(0xFF00_0000, self.content.scrim),
                win_w,
                win_h,
            )?)?;
        }

        let panel_x = self.px(left_epx);
        let panel_y = self.px(top_epx);
        let panel_w = self.px(width_epx);
        let panel_h = self.px(height_epx);
        let pad = self.px(self.content.pad);
        let gap_s = self.px(self.content.gap_s);
        let gap_m = self.px(self.content.gap_m);
        let radius = self.px(self.content.radius);
        let icon_w = self.px(self.content.icon_size);
        let inner_w = (panel_w - 2.0 * pad).max(1.0);

        let card = compositor.CreateContainerVisual()?;
        card.SetOffset(point(panel_x, panel_y))?;

        let (shadow, shadow_mask) = self.gfx.panel_shadow(
            (width_epx, height_epx),
            self.content.radius,
            scale,
            &PANEL_SHADES,
        )?;
        card.Children()?.InsertAtTop(&shadow)?;
        drawn.push(shadow_mask);

        let surface = self.gfx.fill(SURFACE, panel_w, panel_h)?;
        surface.SetClip(&self.gfx.rounded_clip(panel_w, panel_h, radius)?)?;
        card.Children()?.InsertAtTop(&surface)?;

        let mut content_y = pad;
        if self.content.show_header {
            let header_top = self.px(self.content.header_top);
            let title_str = if self.content.drill_in {
                format!("‹  {}", self.content.title)
            } else {
                self.content.title.clone()
            };
            let title_max_w = (inner_w - 2.0 * gap_m - 2.0 * self.px(layout.gap_l)).max(1.0);
            let title_text = Text {
                text: &title_str,
                ..self.style(
                    Font::Semibold,
                    layout.heading,
                    color::PRIMARY,
                    title_max_w,
                    1,
                )
            };
            let title_drawn = self.gfx.text(&title_text)?;
            let title_w = title_drawn.visual.Size()?.X - 2.0 * title_drawn.inset as f32;
            title_drawn.place(pad + gap_m, content_y + header_top)?;
            card.Children()?.InsertAtTop(&title_drawn.visual)?;
            drawn.push(title_drawn);

            if self.content.capped {
                let count_str = self
                    .content
                    .rows
                    .iter()
                    .filter(|row| !row.heading)
                    .count()
                    .to_string();
                let count_text = Text {
                    text: &count_str,
                    ..self.style(Font::Regular, layout.body, COUNT_TEXT, inner_w, 1)
                };
                let count_drawn = self.gfx.text(&count_text)?;
                let count_y =
                    content_y + header_top + self.px(layout.heading.line - layout.body.line);
                count_drawn.place(pad + gap_m + title_w + gap_s, count_y)?;
                card.Children()?.InsertAtTop(&count_drawn.visual)?;
                drawn.push(count_drawn);
            }
            content_y += self.px(self.content.header_h);
        }

        let vp = self.state.viewport(&self.content);
        let rows_h_px = self.px(self.content.rows_height);
        // Never past the panel's bottom padding: the list stays inside the panel's rounded rect.
        let vp_h_px = self.px(vp.height).min((panel_h - pad - content_y).max(1.0));
        let inset_y = ((rows_h_px - vp_h_px) * 0.5).round().max(0.0);

        let viewport = compositor.CreateContainerVisual()?;
        viewport.SetOffset(point(pad, content_y + inset_y))?;
        let clip = compositor.CreateInsetClip()?;
        clip.SetLeftInset(0.0)?;
        clip.SetTopInset(0.0)?;
        clip.SetRightInset(0.0)?;
        clip.SetBottomInset(0.0)?;
        viewport.SetSize(windows_numerics::Vector2 {
            X: inner_w,
            Y: vp_h_px.max(1.0),
        })?;
        viewport.SetClip(&clip)?;

        let rows_container = compositor.CreateContainerVisual()?;
        rows_container.SetOffset(point(0.0, -self.px(vp.offset)))?;

        let show_divider = self.content.shows_divider();
        let focused_index = self.state.at();
        let mut row_y = 0.0f32;
        for (index, row) in self.content.rows.iter().enumerate() {
            if show_divider && index == self.content.divider_before {
                let line = self.gfx.fill(
                    DIVIDER,
                    (inner_w - 2.0 * gap_s).max(1.0),
                    self.px(1.0).max(1.0),
                )?;
                line.SetOffset(point(gap_s, row_y + (gap_s * 0.5).round()))?;
                rows_container.Children()?.InsertAtTop(&line)?;
                row_y += gap_s;
            }

            let row_h_epx = self.content.row_height(index);
            let row_h = self.px(row_h_epx);
            if row.heading {
                let heading = row.label.to_uppercase();
                let text = self.gfx.text(&Text {
                    text: &heading,
                    spacing: layout.caption.size * scale * 0.06,
                    ..self.style(
                        Font::Regular,
                        layout.caption,
                        REST_DETAILS,
                        inner_w - 2.0 * gap_m,
                        1,
                    )
                })?;
                text.place(
                    gap_m,
                    row_y + ((row_h - self.px(layout.caption.line)) * 0.5).round(),
                )?;
                rows_container.Children()?.InsertAtTop(&text.visual)?;
                drawn.push(text);
                row_y += row_h;
                continue;
            }
            let focused = self.active && index == focused_index && row.focusable();

            let row_visual = compositor.CreateContainerVisual()?;
            row_visual.SetOffset(point(0.0, row_y))?;
            if !row.enabled {
                row_visual.SetOpacity(DISABLED)?;
            } else if row.muted {
                row_visual.SetOpacity(MUTED)?;
            }

            if focused {
                let pill = self.gfx.fill(color::PRIMARY, inner_w, row_h)?;
                pill.SetClip(&self.gfx.rounded_clip(inner_w, row_h, row_h * 0.5)?)?;
                row_visual.Children()?.InsertAtTop(&pill)?;
            }

            let has_mark = row.selected || row.drill_in;
            let text_w =
                (inner_w - 2.0 * gap_m - if has_mark { icon_w + gap_s } else { 0.0 }).max(1.0);
            let label_ink = match (row.destructive, focused) {
                (true, true) => 0xFFD2_2F3F,
                (true, false) => 0xFFFF_6B78,
                (false, true) => FOCUSED_TEXT,
                (false, false) => color::PRIMARY,
            };
            let label_font = if focused {
                Font::Semibold
            } else {
                Font::Regular
            };

            if let Some(details) = row.value.as_deref().filter(|v| !v.trim().is_empty()) {
                let label_text = Text {
                    text: &row.label,
                    ..self.style(label_font, layout.body, label_ink, text_w, 1)
                };
                let details_ink = if focused { FOCUS_DETAILS } else { REST_DETAILS };
                let details_text = Text {
                    text: details,
                    ..self.style(Font::Regular, layout.caption, details_ink, text_w, 1)
                };
                let label_d = self.gfx.text(&label_text)?;
                let details_d = self.gfx.text(&details_text)?;
                let label_h = self.px(layout.body.line);
                let details_h = self.px(layout.caption.line);
                let block_top = ((row_h - (label_h + details_h)) * 0.5).round().max(0.0);
                label_d.place(gap_m, block_top)?;
                details_d.place(gap_m, block_top + label_h)?;
                row_visual.Children()?.InsertAtTop(&label_d.visual)?;
                row_visual.Children()?.InsertAtTop(&details_d.visual)?;
                drawn.push(label_d);
                drawn.push(details_d);
            } else {
                let label_text = Text {
                    text: &row.label,
                    ..self.style(label_font, layout.body, label_ink, text_w, 1)
                };
                let label_d = self.gfx.text(&label_text)?;
                let label_h = self.px(layout.body.line);
                let label_top = ((row_h - label_h) * 0.5).round().max(0.0);
                label_d.place(gap_m, label_top)?;
                row_visual.Children()?.InsertAtTop(&label_d.visual)?;
                drawn.push(label_d);
            }

            if has_mark {
                let mark_str = if row.selected { "✓" } else { "›" };
                let mark_ink = if row.selected {
                    self.content.accent
                } else {
                    label_ink
                };
                let mark_font = if row.selected {
                    Font::Bold
                } else {
                    Font::Regular
                };
                let mark_text = Text {
                    text: mark_str,
                    ..self.style(mark_font, layout.body, mark_ink, icon_w, 1)
                };
                let mark_d = self.gfx.text_centered(&mark_text)?;
                let mark_h = self.px(layout.body.line);
                let mark_top = ((row_h - mark_h) * 0.5).round().max(0.0);
                mark_d.place(inner_w - gap_m - icon_w, mark_top)?;
                row_visual.Children()?.InsertAtTop(&mark_d.visual)?;
                drawn.push(mark_d);
            }

            rows_container.Children()?.InsertAtTop(&row_visual)?;
            row_y += row_h;
        }

        viewport.Children()?.InsertAtTop(&rows_container)?;
        card.Children()?.InsertAtTop(&viewport)?;

        if vp.show_above && vp.hint_above > 0.0 {
            let fade_h = self.px(vp.hint_above).max(1.0);
            let top_fade = self.gfx.gradient(
                &[(0.0, SURFACE), (1.0, SURFACE_CLEAR)],
                true,
                inner_w,
                fade_h,
            )?;
            top_fade.SetOffset(point(pad, content_y + inset_y))?;
            card.Children()?.InsertAtTop(&top_fade)?;
        }
        if vp.show_below && vp.hint_below > 0.0 {
            let fade_h = self.px(vp.hint_below).max(1.0);
            let bottom_fade = self.gfx.gradient(
                &[(0.0, SURFACE_CLEAR), (1.0, SURFACE)],
                true,
                inner_w,
                fade_h,
            )?;
            bottom_fade.SetOffset(point(pad, content_y + inset_y + vp_h_px - fade_h))?;
            card.Children()?.InsertAtTop(&bottom_fade)?;
        }

        if !self.animated {
            self.animated = true;
            card.SetCenterPoint(point(panel_w * 0.5, panel_h * 0.5))?;
            card.SetOpacity(0.0)?;
            card.SetScale(Vector3 {
                X: 0.96,
                Y: 0.96,
                Z: 1.0,
            })?;
            if let (Ok(motion), Ok(visual)) = (Motion::new(&compositor), card.cast::<Visual>()) {
                let _ = motion.fade(&visual, 1.0, OPEN_MS);
                let _ = motion.scale_to(&visual, 1.0, OPEN_MS);
            }
        }

        layer.InsertAtTop(&card)?;
        self._drawn = drawn;
        Ok(())
    }

    pub fn set_focused(&mut self, focused: bool) -> Result<()> {
        if self.active == focused {
            return Ok(());
        }
        self.active = focused;
        self.draw()
    }

    pub fn resize(&mut self, width: f32, height: f32) -> Result<()> {
        self.window = (width, height);
        self.draw()
    }

    pub fn suspend(&self) {
        self.gfx.trim();
    }

    pub fn resume(&mut self) -> Result<()> {
        if !self.gfx.is_lost() || self.rebuilding {
            return Ok(());
        }
        self.rebuilding = true;
        let result = self.gfx.recreate_device().and_then(|()| self.draw());
        self.rebuilding = false;
        if let Err(err) = &result {
            log::write(&format!("panel resume failed: {err}"));
        }
        result
    }

    fn recover(&mut self) {
        if !self.rebuilding && self.gfx.is_lost() {
            log::write("graphics device lost: rebuilding the panel");
            self.rebuilding = true;
            self.ui.post_idle(|| {
                with("rebuild", PanelView::rebuild);
            });
        }
    }

    fn rebuild(&mut self) -> Result<()> {
        self.rebuilding = false;
        self.gfx.recreate_device()?;
        self.draw()
    }

    pub fn memory(&self) -> (Memory, GpuMemory) {
        (self.gfx.memory(), self.gfx.gpu_memory().unwrap_or_default())
    }
}
