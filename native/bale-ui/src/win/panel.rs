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
use crate::panel::{Content, MarkShape, Move, PanelState, mark_shape};
use windows_numerics::Vector3;

super::slot::page_slot!(PanelView);

/// Colors matching `OverlayMenuPanel.xaml.cs` and `ui-spec.md §2.2`.
const SURFACE: u32 = 0xFF1C_1E23;
const FOCUSED_TEXT: u32 = 0xFF11_1111;
const COUNT_TEXT: u32 = 0xFF8A_8E96;
const REST_DETAILS: u32 = 0xFFC8_CCD2;
const FOCUS_DETAILS: u32 = 0xFF55_5555;
const DIVIDER: u32 = 0x1AFF_FFFF;
const DISABLED: f32 = 0.4;
/// LibraryBrowseOverlay (LibraryPanelRow.RowOpacity, SkylinePanelChromeFill/Border, SkylineLibraryBrowse* styles).
const MUTED: f32 = 0.45;
const CHROME_TOP: u32 = 0xFF1D_1F24;
const CHROME_BOTTOM: u32 = 0xFF17_181B;
const CHROME_LINE: u32 = 0x38FF_FFFF;
const LIBRARY_DIVIDER: u32 = 0x1FFF_FFFF;
const EYEBROW_INK: u32 = 0xFF8A_8E96;
const EYEBROW_TRACKING: f32 = 0.26;
/// The eyebrow's margin (10, 4, 0, 6), the header's 3 spacing and the divider's 8 margins, in epx.
const EYEBROW_LEFT: f32 = 10.0;
const EYEBROW_TOP: f32 = 4.0;
const EYEBROW_BOTTOM: f32 = 6.0;
const HEADER_SPACING: f32 = 3.0;
const DIVIDER_MARGIN: f32 = 8.0;
const TRAIL_MAX: f32 = 140.0;
const TRAIL_OPACITY: f32 = 0.68;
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

    /// The open content, for the stats readout (eyebrow, first row, rows' marks and values).
    pub fn content(&self) -> &Content {
        &self.content
    }

    pub fn first_row(&self) -> usize {
        self.state.first_row()
    }

    fn sized(
        &self,
        size: Option<[f32; 2]>,
        fallback: crate::layout::TextSize,
    ) -> crate::layout::TextSize {
        match size {
            Some([size, line]) if size > 0.0 && line > 0.0 => {
                crate::layout::TextSize { size, line }
            }
            _ => fallback,
        }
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

        let (surface_top, surface_bottom) = if self.content.chrome {
            (CHROME_TOP, CHROME_BOTTOM)
        } else {
            (SURFACE, SURFACE)
        };
        let surface = if self.content.chrome {
            self.gfx.gradient(
                &[(0.0, CHROME_TOP), (1.0, CHROME_BOTTOM)],
                true,
                panel_w,
                panel_h,
            )?
        } else {
            self.gfx.fill(SURFACE, panel_w, panel_h)?
        };
        surface.SetClip(&self.gfx.rounded_clip(panel_w, panel_h, radius)?)?;
        card.Children()?.InsertAtTop(&surface)?;
        if self.content.chrome {
            let hairline = self.gfx.outline_in(
                CHROME_LINE,
                panel_w,
                panel_h,
                radius,
                (0.5 * scale).max(1.0),
            )?;
            card.Children()?.InsertAtTop(&hairline)?;
        }
        let row_size = self.sized(self.content.row_text, layout.body);

        let mut content_y = pad;
        if self.content.library_header() {
            let eyebrow_size = self.sized(self.content.eyebrow_text, layout.body);
            let eyebrow_text = Text {
                text: &self.content.eyebrow,
                spacing: EYEBROW_TRACKING * eyebrow_size.size * scale,
                ..self.style(
                    Font::Regular,
                    eyebrow_size,
                    EYEBROW_INK,
                    (inner_w - self.px(EYEBROW_LEFT)).max(1.0),
                    1,
                )
            };
            let eyebrow_d = self.gfx.text(&eyebrow_text)?;
            eyebrow_d.place(
                pad + self.px(EYEBROW_LEFT),
                content_y + self.px(EYEBROW_TOP),
            )?;
            card.Children()?.InsertAtTop(&eyebrow_d.visual)?;
            drawn.push(eyebrow_d);
            if self.content.header_divider {
                let title_size = self.sized(self.content.title_text, layout.heading);
                let title_y = content_y
                    + self.px(EYEBROW_TOP + eyebrow_size.line + EYEBROW_BOTTOM + HEADER_SPACING);
                let title_text = Text {
                    text: &self.content.title,
                    ..self.style(Font::Semibold, title_size, color::PRIMARY, inner_w, 1)
                };
                let title_d = self.gfx.text(&title_text)?;
                title_d.place(pad, title_y)?;
                card.Children()?.InsertAtTop(&title_d.visual)?;
                drawn.push(title_d);
                let line = self
                    .gfx
                    .fill(LIBRARY_DIVIDER, inner_w, self.px(1.0).max(1.0))?;
                line.SetOffset(point(
                    pad,
                    title_y + self.px(title_size.line + HEADER_SPACING + DIVIDER_MARGIN),
                ))?;
                card.Children()?.InsertAtTop(&line)?;
            }
            content_y += self.px(self.content.header_h);
        } else if self.content.show_header {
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
                let count_str = self.content.rows.len().to_string();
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
        // The library panel's capped list fills its area down to the bottom padding (as the XAML ScrollViewer does);
        // rows past the last whole one show under the bottom fade.
        let vp_h_px = if self.content.library_header() && self.content.capped {
            rows_h_px
        } else {
            self.px(vp.height)
        };
        // The menu panel centres a short list in its rows' height; the library panel's list starts under its header.
        let inset_y = if self.content.library_header() {
            0.0
        } else {
            ((rows_h_px - vp_h_px) * 0.5).round().max(0.0)
        };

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
            let slot_h = self.px(self.content.slot_height(index));
            let focused = self.active && index == focused_index && row.enabled;

            let row_visual = compositor.CreateContainerVisual()?;
            row_visual.SetOffset(point(0.0, row_y))?;
            if !row.enabled {
                row_visual.SetOpacity(DISABLED)?;
            } else if row.muted {
                row_visual.SetOpacity(MUTED)?;
            }

            if focused {
                let fill_radius = if self.content.row_radius > 0.0 {
                    self.px(self.content.row_radius).min(row_h * 0.5)
                } else {
                    row_h * 0.5
                };
                let pill = self.gfx.fill(color::PRIMARY, inner_w, row_h)?;
                pill.SetClip(&self.gfx.rounded_clip(inner_w, row_h, fill_radius)?)?;
                row_visual.Children()?.InsertAtTop(&pill)?;
            }

            let has_mark = row.selected || row.drill_in;
            let label_ink = if focused {
                FOCUSED_TEXT
            } else {
                color::PRIMARY
            };
            let label_font = if focused && self.content.focus_bold {
                Font::Semibold
            } else {
                Font::Regular
            };
            let row_pad = self.px(self.content.row_pad);
            let mark_col = if self.content.mark_w > 0.0 {
                self.px(self.content.mark_w) + gap_s
            } else {
                0.0
            };
            let label_x = row_pad + mark_col;
            let trail_right = inner_w - row_pad - if has_mark { icon_w + gap_s } else { 0.0 };
            let mut text_right = trail_right;
            if self.content.mark_w > 0.0
                && let Some(mark) = row.lead_mark()
            {
                self.lead_mark(
                    &row_visual,
                    &mut drawn,
                    mark,
                    label_ink,
                    row_pad,
                    row_h,
                    row_size,
                )?;
            }
            if let Some(trail) = row.trail_text() {
                let trail_text = Text {
                    text: trail,
                    ..self.style(
                        Font::Regular,
                        row_size,
                        color::with_alpha(label_ink, TRAIL_OPACITY),
                        self.px(TRAIL_MAX),
                        1,
                    )
                };
                let trail_d = self.gfx.text(&trail_text)?;
                let trail_w = trail_d.visual.Size()?.X - 2.0 * trail_d.inset as f32;
                let trail_h = self.px(row_size.line);
                trail_d.place(
                    trail_right - trail_w,
                    ((row_h - trail_h) * 0.5).round().max(0.0),
                )?;
                row_visual.Children()?.InsertAtTop(&trail_d.visual)?;
                drawn.push(trail_d);
                text_right = trail_right - trail_w - gap_s;
            }
            let text_w = (text_right - label_x).max(1.0);

            if let Some(details) = row.value.as_deref().filter(|v| !v.trim().is_empty()) {
                let label_text = Text {
                    text: &row.label,
                    ..self.style(label_font, row_size, label_ink, text_w, 1)
                };
                let details_ink = if focused { FOCUS_DETAILS } else { REST_DETAILS };
                let details_text = Text {
                    text: details,
                    ..self.style(Font::Regular, layout.caption, details_ink, text_w, 1)
                };
                let label_d = self.gfx.text(&label_text)?;
                let details_d = self.gfx.text(&details_text)?;
                let label_h = self.px(row_size.line);
                let details_h = self.px(layout.caption.line);
                let block_top = ((row_h - (label_h + details_h)) * 0.5).round().max(0.0);
                label_d.place(label_x, block_top)?;
                details_d.place(label_x, block_top + label_h)?;
                row_visual.Children()?.InsertAtTop(&label_d.visual)?;
                row_visual.Children()?.InsertAtTop(&details_d.visual)?;
                drawn.push(label_d);
                drawn.push(details_d);
            } else {
                let label_text = Text {
                    text: &row.label,
                    ..self.style(label_font, row_size, label_ink, text_w, 1)
                };
                let label_d = self.gfx.text(&label_text)?;
                let label_h = self.px(row_size.line);
                let label_top = ((row_h - label_h) * 0.5).round().max(0.0);
                label_d.place(label_x, label_top)?;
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
                mark_d.place(inner_w - row_pad - icon_w, mark_top)?;
                row_visual.Children()?.InsertAtTop(&mark_d.visual)?;
                drawn.push(mark_d);
            }

            rows_container.Children()?.InsertAtTop(&row_visual)?;
            row_y += slot_h;
        }

        viewport.Children()?.InsertAtTop(&rows_container)?;
        card.Children()?.InsertAtTop(&viewport)?;

        if vp.show_above && vp.hint_above > 0.0 {
            let fade_h = self.px(vp.hint_above).max(1.0);
            let top_fade = self.gfx.gradient(
                &[(0.0, surface_top), (1.0, surface_top & 0x00FF_FFFF)],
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
                &[(0.0, surface_bottom & 0x00FF_FFFF), (1.0, surface_bottom)],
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

    /// A row's leading mark in its column: text, or a drawn box for `☐`/`☑` (the fonts lack U+2610/U+2611).
    #[allow(clippy::too_many_arguments)]
    fn lead_mark(
        &self,
        row: &ContainerVisual,
        drawn: &mut Vec<Drawn>,
        mark: &str,
        ink: u32,
        x: f32,
        row_h: f32,
        size: crate::layout::TextSize,
    ) -> Result<()> {
        let line_h = self.px(size.line);
        let top = ((row_h - line_h) * 0.5).round().max(0.0);
        match mark_shape(mark) {
            MarkShape::Text => {
                let text = Text {
                    text: mark,
                    ..self.style(Font::Regular, size, ink, self.px(self.content.mark_w), 1)
                };
                let d = self.gfx.text(&text)?;
                d.place(x, top)?;
                row.Children()?.InsertAtTop(&d.visual)?;
                drawn.push(d);
            }
            shape => {
                let side = (size.size * self.scale() * 0.85).round().max(4.0);
                let box_y = ((row_h - side) * 0.5).round();
                let outline = self.gfx.outline_in(
                    ink,
                    side,
                    side,
                    (side * 0.2).round(),
                    self.px(1.0).max(1.0),
                )?;
                outline.SetOffset(point(x, box_y))?;
                row.Children()?.InsertAtTop(&outline)?;
                if shape == MarkShape::CheckedBox {
                    let check = Text {
                        text: "✓",
                        ..self.style(Font::Bold, size, ink, side, 1)
                    };
                    let d = self.gfx.text_centered(&check)?;
                    let w = d.visual.Size()?.X - 2.0 * d.inset as f32;
                    d.place(x + ((side - w) * 0.5).round(), top)?;
                    row.Children()?.InsertAtTop(&d.visual)?;
                    drawn.push(d);
                }
            }
        }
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
