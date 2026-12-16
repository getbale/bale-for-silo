//! Calendar month picker (ui-pages B.2 item 6). XAML owns the buttons and every action.
use windows::UI::Composition::ContainerVisual;
use windows_core::Result;
use windows_numerics::Vector2;

use super::calendar::{CalendarView, PILL_REST, PILL_SELECTED};
pub use super::gfx::Shade;
use super::gfx::{Drawn, Graphics, point};
use super::text::Font;
use crate::calendar::{PickerFocus, PickerLevel, PickerMetrics};
use crate::layout::{Layout, XBOX, color, scale_for};

#[derive(Clone, Debug, PartialEq)]
pub struct PickerCell {
    pub label: String,
    pub opacity: f32,
    pub today: bool,
    pub origin: bool,
    pub release: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Picker {
    pub level: PickerLevel,
    pub focus: PickerFocus,
    pub titles: Vec<String>,
    pub decade: String,
    pub today: String,
    pub weekdays: Vec<String>,
    pub cells: Vec<PickerCell>,
    pub release_ink: u32,
    pub metrics: PickerMetrics,
    pub left: f32,
    pub top: f32,
    pub radius: f32,
    pub divider: f32,
    pub shadow: Shade,
    pub scrim: f32,
    pub origin_opacity: f32,
}

impl Picker {
    pub fn focused_name(&self) -> &str {
        match self.focus {
            PickerFocus::Title(i) => &self.titles[i],
            PickerFocus::Cell(i) => &self.cells[i].label,
            PickerFocus::Today => &self.today,
        }
    }
}

pub(super) struct PickerScene {
    pub root: ContainerVisual,
    pub size: (f32, f32),
    pub content: Picker,
    drawn: Vec<Drawn>,
}

impl PickerScene {
    pub fn new(root: ContainerVisual, size: (f32, f32), content: Picker) -> Self {
        Self {
            root,
            size,
            content,
            drawn: Vec::new(),
        }
    }

    pub fn draw(&mut self, gfx: &Graphics) -> Result<()> {
        let picker = &self.content;
        let frame = picker.metrics.layout(picker.level);
        let layout = Layout::new(XBOX);
        let scale = scale_for(self.size, &XBOX);
        let px = |epx: f32| (epx * scale).round();
        let root = self.root.Children()?;
        root.RemoveAll()?;
        let mut drawn = Vec::new();
        root.InsertAtTop(&gfx.fill(
            color::with_alpha(0xFF00_0000, picker.scrim),
            self.size.0,
            self.size.1,
        )?)?;
        let card = gfx.compositor.CreateContainerVisual()?;
        card.SetOffset(point(px(picker.left), px(picker.top)))?;
        let children = card.Children()?;
        let (shadow, mask) = gfx.panel_shadow(
            (frame.width, frame.height),
            picker.radius,
            scale,
            &[picker.shadow],
        )?;
        children.InsertAtTop(&shadow)?;
        drawn.push(mask);
        let surface = gfx.fill(color::PANEL, px(frame.width), px(frame.height))?;
        surface.SetClip(&gfx.rounded_clip(
            px(frame.width),
            px(frame.height),
            px(picker.radius),
        )?)?;
        children.InsertAtTop(&surface)?;

        let pad = picker.metrics.pad;
        let tab = picker.metrics.tab;
        let radius = px(tab) / 2.0;
        let line = px(layout.focus_line);
        let white = color::PRIMARY;
        let rest = color::with_alpha(white, PILL_REST);
        let selected = color::with_alpha(white, PILL_SELECTED);
        let mut label =
            |parent: &ContainerVisual, text, font, ink, bounds: [f32; 4], caption| -> Result<()> {
                let [x, y, width, height] = bounds;
                let style = if caption { layout.caption } else { layout.body };
                let line = px(style.line);
                let label = CalendarView::label(gfx, text, font, style, scale, line, ink, width)?;
                let text_w = label.rect()?[2];
                label.place(
                    x + ((width - text_w) / 2.0).round(),
                    y + ((height - line) / 2.0).round(),
                )?;
                parent.Children()?.InsertAtTop(&label.visual)?;
                drawn.push(label);
                Ok(())
            };

        let w = px(frame.inner);
        if picker.titles.is_empty() {
            label(
                &card,
                &picker.decade,
                Font::Semibold,
                white,
                [px(pad), px(pad), w, px(tab)],
                false,
            )?;
        } else {
            let split = picker.titles.len() == 2;
            let segment = if split { w / 2.0 } else { w };
            for (i, text) in picker.titles.iter().enumerate() {
                let focused = picker.focus == PickerFocus::Title(i);
                let section = if split { Some(i == 0) } else { None };
                let pill = gfx.selector_pill(
                    Vector2 {
                        X: segment,
                        Y: px(tab),
                    },
                    radius,
                    if focused { selected } else { rest },
                    line,
                    focused,
                    section,
                )?;
                pill.SetOffset(point(px(pad) + i as f32 * segment, px(pad)))?;
                label(
                    &pill,
                    text,
                    Font::Regular,
                    white,
                    [0.0, 0.0, segment, px(tab)],
                    false,
                )?;
                children.InsertAtTop(&pill)?;
            }
            if split && !matches!(picker.focus, PickerFocus::Title(_)) {
                let width = px(picker.divider);
                let divider = gfx.fill(selected, width, px(tab / 2.0))?;
                divider.SetOffset(point(px(pad) + (w - width) / 2.0, px(pad + tab / 4.0)))?;
                children.InsertAtTop(&divider)?;
            }
        }

        let (columns, _) = picker.level.shape();
        for (i, day) in picker.weekdays.iter().enumerate() {
            label(
                &card,
                day,
                Font::Regular,
                color::SECONDARY,
                [
                    px(pad + i as f32 * frame.column_pitch),
                    px(frame.weekday_top),
                    px(frame.cell_width),
                    px(layout.caption.line),
                ],
                true,
            )?;
        }
        for (i, cell) in picker.cells.iter().enumerate() {
            let focused = picker.focus == PickerFocus::Cell(i);
            let fill = if cell.origin {
                color::with_alpha(white, picker.origin_opacity)
            } else if cell.today {
                selected
            } else if focused {
                rest
            } else {
                0
            };
            let cell_width = px(frame.cell_width);
            let pill = gfx.selector_pill(
                Vector2 {
                    X: cell_width,
                    Y: px(tab),
                },
                radius,
                fill,
                line,
                focused,
                None,
            )?;
            pill.SetOffset(point(
                px(frame.cell_left + (i % columns) as f32 * frame.column_pitch),
                px(frame.cell_top + (i / columns) as f32 * frame.row_pitch),
            ))?;
            pill.SetOpacity(cell.opacity)?;
            let ink = if cell.release {
                picker.release_ink
            } else {
                white
            };
            label(
                &pill,
                &cell.label,
                Font::Semibold,
                ink,
                [0.0, 0.0, cell_width, px(tab)],
                false,
            )?;
            children.InsertAtTop(&pill)?;
        }

        let today = gfx.selector_pill(
            Vector2 { X: w, Y: px(tab) },
            radius,
            rest,
            line,
            picker.focus == PickerFocus::Today,
            None,
        )?;
        today.SetOffset(point(px(pad), px(frame.today_top)))?;
        label(
            &today,
            &picker.today,
            Font::Regular,
            white,
            [0.0, 0.0, w, px(tab)],
            false,
        )?;
        children.InsertAtTop(&today)?;
        root.InsertAtTop(&card)?;
        self.drawn = drawn;
        Ok(())
    }
}
