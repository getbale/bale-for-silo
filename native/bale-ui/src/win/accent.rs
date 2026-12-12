//! Settings › Appearance › Accent colour (ui-pages.md B.2 item 8): the chooser takes the list's place with a strip of
//! round swatches, Server, the eight presets and Custom, and one line naming the focused one; Custom opens a dialog
//! panel of 12 hues × 3 shades with the focused swatch's hex under it. The selected swatch carries the check, Server
//! its reset icon; focus is the focus line around a swatch. The host stores the colour and repaints the app with it.

use windows::UI::Composition::ContainerVisual;
use windows_core::Result;
use windows_numerics::Vector2;

use super::gfx::{Drawn, Graphics, point};
use super::pictures::Pixels;
use super::text::{Font, Text};
use crate::icon::Icon;
use crate::input::Action;
use crate::layout::{Layout, XBOX, color, scale_for};
use crate::settings::{ChoiceMove, Swatches};
use crate::trueline::{Item as Part, Rect, Screen};

/// The Server swatch's neutral gradient (SettingsPage.NeutralAccentBrushV2).
const NEUTRAL_EDGE: u32 = 0xFF4B_4F57;
const DIALOG_SCRIM: f32 = 0.62;
const DIALOG_SURFACE: u32 = 0xFF1B_1D22;
const TERTIARY: u32 = 0xFFC8_CCD2;

/// A swatch's paint.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Paint {
    /// Server: the neutral gradient and the reset icon.
    Server,
    Color(u32),
    /// Custom: the hue wheel.
    Wheel,
}

/// What the chooser shows (the host's JSON).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AccentData {
    /// The line over the strip ("Accent colour").
    pub title: String,
    /// The strip's swatches: paint, and the name the line under them shows for it.
    pub swatches: Vec<(Paint, String)>,
    pub selected: usize,
    /// The custom panel: its title, hint, the colours by hue then shade, their hex names, the stored one, where focus
    /// starts, and the shades per hue.
    pub custom_title: String,
    pub custom_hint: String,
    pub custom: Vec<(u32, String)>,
    pub custom_selected: Option<usize>,
    pub custom_focus: usize,
    pub shades: usize,
}

/// What a key did in the chooser.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Nothing,
    /// Focus moved to a swatch named so (Narrator).
    Focus(String),
    /// A strip swatch other than Custom was chosen: the chooser closed.
    Chosen(usize),
    /// A custom colour was chosen: the panel and the chooser closed.
    Custom(usize),
    /// Back closed the chooser (focus back on the row).
    Closed,
}

pub struct AccentView {
    data: AccentData,
    strip: Swatches,
    custom: Option<Swatches>,
    window: (f32, f32),
    /// The strip's area, over the list's place; the custom panel's layer over everything.
    area: ContainerVisual,
    panel: Option<ContainerVisual>,
    _drawn: Vec<Drawn>,
    _panel_drawn: Vec<Drawn>,
    /// Trueline: the strip's swatches and the panel's, pixels on the screen.
    strip_rects: Vec<[f32; 4]>,
    panel_rects: Vec<[f32; 4]>,
    panel_rect: Option<[f32; 4]>,
}

impl AccentView {
    /// Draws the chooser in `root` at `at` (pixels: the list's left and the content's top), focus on the selected
    /// swatch.
    pub fn new(
        gfx: &Graphics,
        root: &ContainerVisual,
        window: (f32, f32),
        at: (f32, f32),
        data: AccentData,
    ) -> Result<Self> {
        let area = gfx.compositor.CreateContainerVisual()?;
        area.SetOffset(point(at.0, at.1))?;
        root.Children()?.InsertAtTop(&area)?;
        let strip = Swatches::new(data.swatches.len(), 1, data.selected);
        let mut view = Self {
            data,
            strip,
            custom: None,
            window,
            area,
            panel: None,
            _drawn: Vec::new(),
            _panel_drawn: Vec::new(),
            strip_rects: Vec::new(),
            panel_rects: Vec::new(),
            panel_rect: None,
        };
        view.draw_strip(gfx, at)?;
        Ok(view)
    }

    /// The focused swatch's name.
    pub fn focused_name(&self) -> String {
        match self.custom {
            Some(grid) => self.data.custom[grid.index].1.clone(),
            None => self.data.swatches[self.strip.index].1.clone(),
        }
    }

    pub fn input(
        &mut self,
        gfx: &Graphics,
        root: &ContainerVisual,
        action: Action,
    ) -> Result<Outcome> {
        if let Some(grid) = &mut self.custom {
            return Ok(match grid.apply(action) {
                ChoiceMove::Moved => {
                    self.draw_panel(gfx, root)?;
                    Outcome::Focus(self.focused_name())
                }
                ChoiceMove::Chosen(index) => {
                    self.close_panel(root)?;
                    Outcome::Custom(index)
                }
                ChoiceMove::Closed => {
                    self.close_panel(root)?;
                    self.redraw_strip(gfx)?;
                    Outcome::Focus(self.focused_name())
                }
                ChoiceMove::Nothing => Outcome::Nothing,
            });
        }
        let offset = self.area.Offset()?;
        Ok(match self.strip.apply(action) {
            ChoiceMove::Moved => {
                self.draw_strip(gfx, (offset.X, offset.Y))?;
                Outcome::Focus(self.focused_name())
            }
            ChoiceMove::Chosen(index) if self.data.swatches[index].0 == Paint::Wheel => {
                self.custom = Some(Swatches::new(
                    self.data.custom.len() / self.data.shades.max(1),
                    self.data.shades.max(1),
                    self.data.custom_focus,
                ));
                // One focus: the strip's ring goes while the panel is open.
                self.redraw_strip(gfx)?;
                self.draw_panel(gfx, root)?;
                Outcome::Focus(self.focused_name())
            }
            ChoiceMove::Chosen(index) => Outcome::Chosen(index),
            ChoiceMove::Closed => Outcome::Closed,
            ChoiceMove::Nothing => Outcome::Nothing,
        })
    }

    /// The host's Back: closes the custom panel if it is open (true), else nothing (false: the host closes the
    /// chooser).
    pub fn back(&mut self, gfx: &Graphics, root: &ContainerVisual) -> Result<bool> {
        if self.custom.is_some() {
            self.close_panel(root)?;
            self.redraw_strip(gfx)?;
            return Ok(true);
        }
        Ok(false)
    }

    /// Takes the chooser's visuals away.
    pub fn close(&mut self, root: &ContainerVisual) -> Result<()> {
        self.close_panel(root)?;
        root.Children()?.Remove(&self.area)?;
        Ok(())
    }

    fn redraw_strip(&mut self, gfx: &Graphics) -> Result<()> {
        let offset = self.area.Offset()?;
        self.draw_strip(gfx, (offset.X, offset.Y))
    }

    /// Whether the custom panel is open.
    pub fn custom_open(&self) -> bool {
        self.custom.is_some()
    }

    fn close_panel(&mut self, root: &ContainerVisual) -> Result<()> {
        self.custom = None;
        if let Some(panel) = self.panel.take() {
            root.Children()?.Remove(&panel)?;
        }
        self._panel_drawn.clear();
        self.panel_rects.clear();
        self.panel_rect = None;
        Ok(())
    }

    /// The title (body, secondary), the strip a tab high with gap M, and the focused swatch's name (caption,
    /// tertiary), M apart (SettingsPage.ShowAccentV2).
    fn draw_strip(&mut self, gfx: &Graphics, at: (f32, f32)) -> Result<()> {
        let layout = Layout::new(XBOX);
        let scale = scale_for(self.window, &XBOX);
        let px = |epx: f32| (epx * scale).round();
        let children = self.area.Children()?;
        children.RemoveAll()?;
        let mut drawn = Vec::new();
        let title = gfx.text(&Text {
            text: &self.data.title,
            font: Font::Regular,
            size: layout.body.size * scale,
            line: px(layout.body.line),
            color: color::SECONDARY,
            max_width: px(1000.0),
            max_lines: 1,
            spacing: 0.0,
        })?;
        title.place(0.0, 0.0)?;
        children.InsertAtTop(&title.visual)?;
        drawn.push(title);
        let side = px(layout.bar_height);
        let top = px(layout.body.line) + px(layout.gap_m);
        self.strip_rects.clear();
        let focused = if self.custom.is_some() {
            None
        } else {
            Some(self.strip.index)
        };
        for (k, (paint, _)) in self.data.swatches.iter().enumerate() {
            let x = k as f32 * (side + px(layout.gap_m));
            let swatch = swatch(
                gfx,
                &layout,
                scale,
                *paint,
                k == self.data.selected,
                focused == Some(k),
                &mut drawn,
            )?;
            swatch.SetOffset(point(x, top))?;
            children.InsertAtTop(&swatch)?;
            self.strip_rects.push([at.0 + x, at.1 + top, side, side]);
        }
        let name = gfx.text(&Text {
            text: &self.data.swatches[self.strip.index].1,
            font: Font::Regular,
            size: layout.caption.size * scale,
            line: px(layout.caption.line),
            color: TERTIARY,
            max_width: px(1000.0),
            max_lines: 1,
            spacing: 0.0,
        })?;
        name.place(0.0, top + side + px(layout.gap_m))?;
        children.InsertAtTop(&name.visual)?;
        drawn.push(name);
        self._drawn = drawn;
        Ok(())
    }

    /// The custom panel over the dialog scrim: the title, the hint, the 12 × 3 swatches (tab high, gap S) and the
    /// focused one's hex M under them.
    fn draw_panel(&mut self, gfx: &Graphics, root: &ContainerVisual) -> Result<()> {
        if let Some(panel) = self.panel.take() {
            root.Children()?.Remove(&panel)?;
        }
        let Some(grid) = self.custom else {
            return Ok(());
        };
        let layout = Layout::new(XBOX);
        let scale = scale_for(self.window, &XBOX);
        let px = |epx: f32| (epx * scale).round();
        let compositor = &gfx.compositor;
        let layer = compositor.CreateContainerVisual()?;
        layer.SetSize(Vector2 {
            X: self.window.0,
            Y: self.window.1,
        })?;
        layer.Children()?.InsertAtTop(&gfx.fill(
            color::with_alpha(0xFF00_0000, DIALOG_SCRIM),
            self.window.0,
            self.window.1,
        )?)?;
        let side = px(layout.bar_height);
        let gap = px(layout.gap_s);
        let pad = px(layout.dialog_padding);
        let (columns, rows) = (grid.columns as f32, grid.rows as f32);
        let grid_w = columns * side + (columns - 1.0) * gap;
        let grid_h = rows * side + (rows - 1.0) * gap;
        let width = grid_w + 2.0 * pad;
        let hint_top = pad + px(layout.dialog_title.line) + px(layout.gap_s);
        let grid_top = hint_top + px(layout.caption.line) + px(layout.gap_m);
        let hex_top = grid_top + grid_h + px(layout.gap_m);
        let height = hex_top + px(layout.caption.line) + pad;
        let (x, y) = (
            ((self.window.0 - width) / 2.0).round(),
            ((self.window.1 - height) / 2.0).round(),
        );
        let panel = compositor.CreateContainerVisual()?;
        panel.SetOffset(point(x, y))?;
        let surface = gfx.fill(DIALOG_SURFACE, width, height)?;
        surface.SetClip(&gfx.rounded_clip(width, height, px(layout.dialog_radius))?)?;
        panel.Children()?.InsertAtTop(&surface)?;
        let mut drawn = Vec::new();
        let texts = [
            (
                &self.data.custom_title,
                Font::Bold,
                layout.dialog_title,
                color::PRIMARY,
                pad,
            ),
            (
                &self.data.custom_hint,
                Font::Regular,
                layout.caption,
                TERTIARY,
                hint_top,
            ),
            (
                &self.data.custom[grid.index].1,
                Font::Regular,
                layout.caption,
                TERTIARY,
                hex_top,
            ),
        ];
        for (text, font, size, ink, top) in texts {
            let shown = gfx.text(&Text {
                text,
                font,
                size: size.size * scale,
                line: px(size.line),
                color: ink,
                max_width: grid_w,
                max_lines: 1,
                spacing: 0.0,
            })?;
            shown.place(pad, top)?;
            panel.Children()?.InsertAtTop(&shown.visual)?;
            drawn.push(shown);
        }
        self.panel_rects.clear();
        for (k, (argb, _)) in self.data.custom.iter().enumerate() {
            let (column, row) = ((k / grid.rows) as f32, (k % grid.rows) as f32);
            let at = (pad + column * (side + gap), grid_top + row * (side + gap));
            let swatch = swatch(
                gfx,
                &layout,
                scale,
                Paint::Color(*argb),
                self.data.custom_selected == Some(k),
                grid.index == k,
                &mut drawn,
            )?;
            swatch.SetOffset(point(at.0, at.1))?;
            panel.Children()?.InsertAtTop(&swatch)?;
            self.panel_rects.push([x + at.0, y + at.1, side, side]);
        }
        layer.Children()?.InsertAtTop(&panel)?;
        root.Children()?.InsertAtTop(&layer)?;
        self.panel = Some(layer);
        self._panel_drawn = drawn;
        self.panel_rect = Some([x, y, width, height]);
        Ok(())
    }

    /// The chooser's parts for Trueline: the strip's swatches spaced alike, and the panel's.
    pub fn trueline(&self, screen: &mut Screen, scale: f32) {
        let at = |r: [f32; 4]| Rect::from_px(r, scale, (0.0, 0.0));
        for (k, r) in self.strip_rects.iter().enumerate() {
            screen.push(
                Part::new(format!("swatch{k}"), "button", "accent swatch", at(*r))
                    .with("spaced", "swatches"),
            );
        }
        if let Some(panel) = self.panel_rect {
            screen.push(
                Part::new("custom", "panel", "custom accent panel", at(panel)).with("centre", "x"),
            );
            for (k, r) in self.panel_rects.iter().enumerate() {
                screen.push(
                    Part::new(format!("custom{k}"), "button", "custom swatch", at(*r))
                        .with("in", "custom"),
                );
            }
        }
    }
}

/// A round swatch a tab high: its paint, the check when selected (Server's reset icon otherwise), and the focus line
/// around it when focused.
fn swatch(
    gfx: &Graphics,
    layout: &Layout,
    scale: f32,
    paint: Paint,
    selected: bool,
    focused: bool,
    drawn: &mut Vec<Drawn>,
) -> Result<ContainerVisual> {
    let px = |epx: f32| (epx * scale).round();
    let side = px(layout.bar_height);
    let visual = gfx.compositor.CreateContainerVisual()?;
    visual.SetSize(Vector2 { X: side, Y: side })?;
    let round = gfx.rounded_clip(side, side, side / 2.0)?;
    match paint {
        Paint::Color(argb) => {
            let fill = gfx.fill(argb, side, side)?;
            fill.SetClip(&round)?;
            visual.Children()?.InsertAtTop(&fill)?;
        }
        Paint::Server => {
            let brush = gfx.compositor.CreateLinearGradientBrush()?;
            brush.SetStartPoint(Vector2 { X: 0.0, Y: 0.0 })?;
            brush.SetEndPoint(Vector2 { X: 1.0, Y: 1.0 })?;
            for (offset, argb) in [
                (0.0, NEUTRAL_EDGE),
                (0.5, color::QUATERNARY),
                (1.0, NEUTRAL_EDGE),
            ] {
                let stop = gfx
                    .compositor
                    .CreateColorGradientStopWithOffsetAndColor(offset, color_of(argb))?;
                brush.ColorStops()?.Append(&stop)?;
            }
            let fill = gfx.compositor.CreateSpriteVisual()?;
            fill.SetBrush(&brush)?;
            fill.SetSize(Vector2 { X: side, Y: side })?;
            fill.SetClip(&round)?;
            visual.Children()?.InsertAtTop(&fill)?;
        }
        Paint::Wheel => {
            let wheel = gfx.picture(&hue_wheel(side as u32))?;
            wheel.place(0.0, 0.0)?;
            wheel.visual.SetClip(&round)?;
            visual.Children()?.InsertAtTop(&wheel.visual)?;
            drawn.push(wheel);
        }
    }
    let icon = match (selected, paint) {
        (true, _) => Some(Icon::Check),
        (false, Paint::Server) => Some(Icon::RotateCcw),
        _ => None,
    };
    if let Some(icon) = icon {
        let size = px(layout.top_bar_icon);
        let mark = gfx.icon(icon, size, color::PRIMARY)?;
        mark.place(((side - size) / 2.0).round(), ((side - size) / 2.0).round())?;
        visual.Children()?.InsertAtTop(&mark.visual)?;
        drawn.push(mark);
    }
    if focused {
        let reach = px(layout.focus_reach);
        let ring = gfx.outline(
            side + 2.0 * reach,
            side + 2.0 * reach,
            side / 2.0 + reach,
            px(layout.focus_line),
        )?;
        ring.SetOffset(point(-reach, -reach))?;
        visual.Children()?.InsertAtTop(&ring)?;
    }
    Ok(visual)
}

fn color_of(argb: u32) -> windows::UI::Color {
    windows::UI::Color {
        A: (argb >> 24) as u8,
        R: (argb >> 16) as u8,
        G: (argb >> 8) as u8,
        B: argb as u8,
    }
}

/// The Custom swatch's hue wheel, `side` pixels: the hue round the angle, white at the middle to full colour at the
/// edge, its edge antialiased (premultiplied BGRA).
pub fn hue_wheel(side: u32) -> Pixels {
    let side = side.max(1);
    let r = side as f32 / 2.0;
    let mut data = Vec::with_capacity((side * side * 4) as usize);
    for y in 0..side {
        for x in 0..side {
            let (dx, dy) = (x as f32 + 0.5 - r, y as f32 + 0.5 - r);
            let distance = (dx * dx + dy * dy).sqrt();
            let alpha = (r - distance + 0.5).clamp(0.0, 1.0);
            let hue = (dy.atan2(dx).to_degrees() + 360.0) % 360.0;
            let saturation = (distance / r).min(1.0);
            let (red, green, blue) = hsv(hue, saturation);
            let premultiplied = |c: f32| (c * alpha * 255.0).round() as u8;
            data.extend([
                premultiplied(blue),
                premultiplied(green),
                premultiplied(red),
                (alpha * 255.0).round() as u8,
            ]);
        }
    }
    Pixels {
        width: side,
        height: side,
        data,
    }
}

fn hsv(hue: f32, saturation: f32) -> (f32, f32, f32) {
    let sector = hue / 60.0;
    let f = sector - sector.floor();
    let (p, q, t) = (
        1.0 - saturation,
        1.0 - saturation * f,
        1.0 - saturation * (1.0 - f),
    );
    match sector as u32 % 6 {
        0 => (1.0, t, p),
        1 => (q, 1.0, p),
        2 => (p, 1.0, t),
        3 => (p, q, 1.0),
        4 => (t, p, 1.0),
        _ => (1.0, p, q),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_wheel_is_round_and_white_in_the_middle() {
        let wheel = super::hue_wheel(20);
        let at = |x: u32, y: u32| &wheel.data[((y * 20 + x) * 4) as usize..][..4];
        // The corner is outside the circle; the middle is (nearly) white and opaque.
        assert_eq!(at(0, 0)[3], 0);
        assert!(at(10, 10).iter().all(|&c| c > 200));
        // At the right edge, hue 0: red.
        let edge = at(19, 10);
        assert!(edge[2] > 200 && edge[1] < 80 && edge[0] < 80);
    }
}
