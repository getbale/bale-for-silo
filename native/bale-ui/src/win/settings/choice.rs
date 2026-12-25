//! The shared choice panel for Settings and the profile editor (PM-Settings-6).

use super::*;

/// What a choice panel shows (ui-pages.md B.2 item 8, PM-Settings-2).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChoiceData {
    pub title: String,
    pub hint: String,
    pub options: Vec<String>,
    /// The current value's option, if any: it has the check, and focus starts on it.
    pub selected: Option<usize>,
    /// Checked indices for a checklist; selecting a row leaves the panel open.
    pub checks: Option<Vec<usize>>,
    /// A subtitle look picker's preview for each option (empty: no preview), shown above the options for the focused
    /// one.
    pub previews: Vec<Look>,
    /// The preview's text.
    pub sample: String,
}

impl ChoiceData {
    pub(in crate::win) fn checked(&self, index: usize) -> bool {
        self.checks
            .as_ref()
            .map_or(self.selected == Some(index), |checks| {
                checks.contains(&index)
            })
    }
}

pub(in crate::win) enum ChoiceRows<'a> {
    All,
    Moved(&'a [usize]),
    Updated(&'a [usize]),
}

pub(in crate::win) struct ChoiceScene {
    pub(in crate::win) layer: ContainerVisual,
    _texts: Vec<Drawn>,
    /// The look picker's preview, drawn for the focused option.
    sample: ContainerVisual,
    _sample: Vec<Drawn>,
    list: ContainerVisual,
    clip: ContainerVisual,
    fades: [EdgeFade; 2],
    pub(super) rows: Vec<(ContainerVisual, Vec<Piece>)>,
    /// Pixels: the panel's top left and size, the list's top in the panel, the visible list height.
    pub(super) panel: [f32; 4],
    pub(super) title: [f32; 4],
    pub(super) hint: [f32; 4],
    pub(super) list_top: f32,
    pub(super) list_height: f32,
    /// epx: the list's scroll and its content's height.
    pub(super) offset: f32,
    extent: f32,
}

impl ChoiceScene {
    /// Draws options `which` again (focused or not) and keeps the focused one in view.
    pub(in crate::win) fn redraw(
        &mut self,
        gfx: &Graphics,
        motion: &Motion,
        window: (f32, f32),
        data: &ChoiceData,
        choice: Choice,
        rows: ChoiceRows<'_>,
    ) -> Result<()> {
        let (which, animate) = match rows {
            ChoiceRows::All => ((0..data.options.len()).collect::<Vec<_>>(), false),
            ChoiceRows::Moved(indices) => (indices.to_vec(), true),
            ChoiceRows::Updated(indices) => (indices.to_vec(), false),
        };
        let layout = Layout::new(XBOX);
        let scale = scale_for(window, &XBOX);
        let px = |epx: f32| (epx * scale).round();
        let width = px(layout.settings_choice_panel_width)
            - 2.0 * px(layout.dialog_padding)
            - 2.0 * px(layout.focus_reach);
        let accent = gfx.accent.get();
        for index in which {
            let Some((visual, drawn)) = self.rows.get_mut(index) else {
                continue;
            };
            let focused = index == choice.index;
            let (fill, ink) = if focused {
                (color::FILL_FOCUSED, color::FILL_FOCUSED_TEXT)
            } else {
                (0, color::PRIMARY)
            };
            let font = if focused {
                Font::Semibold
            } else {
                Font::Regular
            };
            let (row, mut texts) = surface(
                gfx,
                &layout,
                scale,
                width,
                fill,
                focused,
                1.0,
                // The check's column (OptionPanel: an auto column S after the label) while it shows.
                if data.checked(index) {
                    px(layout.top_bar_icon) + px(layout.gap_s)
                } else {
                    0.0
                },
                &[(data.options[index].as_str(), font, ink, false)],
            )?;
            if data.checked(index) {
                let side = px(layout.top_bar_icon);
                let check = gfx.icon(Icon::Check, side, if focused { ink } else { accent })?;
                check.place(
                    width - px(layout.gap_m) - side,
                    ((px(layout.button_height) - side) / 2.0).round(),
                )?;
                row.Children()?.InsertAtTop(&check.visual)?;
                texts.push(Piece {
                    drawn: check,
                    letters: None,
                });
            }
            let children = visual.Children()?;
            children.RemoveAll()?;
            children.InsertAtTop(&row)?;
            *drawn = texts;
        }
        if matches!(rows, ChoiceRows::Updated(_)) {
            return Ok(());
        }
        if let Some(look) = data.previews.get(choice.index) {
            let inner = px(layout.settings_choice_panel_width) - 2.0 * px(layout.dialog_padding);
            let (panel, drawn) = draw_sample(gfx, &layout, scale, inner, &data.sample, Some(look))?;
            let children = self.sample.Children()?;
            children.RemoveAll()?;
            children.InsertAtTop(&panel)?;
            self._sample = drawn;
        }
        let pitch = layout.button_height + layout.gap_s;
        let target = scroll_to(
            (
                layout.gap_s + choice.index as f32 * pitch,
                layout.button_height,
            ),
            layout.focus_reach,
            (self.list_height / scale, self.extent),
            pitch,
            self.offset,
        );
        if target != self.offset || !animate {
            self.offset = target;
            let pad = px(layout.dialog_padding);
            let y = self.list_top - px(target);
            if animate {
                motion.slide_y(&self.list.cast::<Visual>()?, y, timing::SCROLL)?;
            } else {
                self.list.SetOffset(point(pad, y))?;
            }
        }
        // Faded where there is more beyond an edge, clipped a fade's depth further there (the rows list's rule).
        let max = (self.extent - self.list_height / scale).max(0.0);
        let (top, bottom) = (max > 0.0 && self.offset > 0.0, self.offset < max - 0.01);
        let depth = self.fades[0].visual.Size()?.Y;
        let height = self.panel[3];
        let inset_top = self.list_top + if top { depth } else { 0.0 };
        let inset_bottom =
            height - self.list_top - self.list_height + if bottom { depth } else { 0.0 };
        self.clip
            .SetClip(&gfx.compositor.CreateInsetClipWithInsets(
                0.0,
                inset_top,
                0.0,
                inset_bottom.max(0.0),
            )?)?;
        self.fades[0]
            .visual
            .SetOpacity(if top { 1.0 } else { 0.0 })?;
        self.fades[1]
            .visual
            .SetOpacity(if bottom { 1.0 } else { 0.0 })?;
        Ok(())
    }
}

/// The choice panel (OptionPanel's look): the dialog scrim over the page, the dialog surface centred, its bold title, the
/// hint under it, and the options a button high, S apart, in a list at most as high as a dialog's inner height allows.
pub(in crate::win) fn draw_choice(
    gfx: &Graphics,
    window: (f32, f32),
    data: &ChoiceData,
) -> Result<ChoiceScene> {
    let layout = Layout::new(XBOX);
    let scale = scale_for(window, &XBOX);
    let px = |epx: f32| (epx * scale).round();
    let compositor = &gfx.compositor;
    let layer = compositor.CreateContainerVisual()?;
    layer.SetSize(Vector2 {
        X: window.0,
        Y: window.1,
    })?;
    layer.Children()?.InsertAtTop(&gfx.fill(
        color::with_alpha(0xFF00_0000, DIALOG_SCRIM),
        window.0,
        window.1,
    )?)?;
    let (pad, width) = (
        px(layout.dialog_padding),
        px(layout.settings_choice_panel_width),
    );
    let inner = width - 2.0 * pad;
    let count = data.options.len() as f32;
    let extent = layout.gap_s
        + count * layout.button_height
        + (count - 1.0).max(0.0) * layout.gap_s
        + layout.gap_s;
    let most = layout.dialog_inner_max_height
        - layout.dialog_title.line
        - layout.caption.line
        - layout.gap_m
        // OptionPanel: the preview and its M under it come out of the list's room.
        - if data.previews.is_empty() { 0.0 } else { 2.0 * layout.button_height + layout.gap_m };
    let list_height = px(extent.min(most));
    let hint_top = pad + px(layout.dialog_title.line) + px(layout.gap_s);
    let sample_top = hint_top + px(layout.caption.line) + px(layout.gap_m);
    let list_top = if data.previews.is_empty() {
        sample_top
    } else {
        sample_top + px(2.0 * layout.button_height) + px(layout.gap_m)
    };
    let height = list_top + list_height + pad;
    let (x, y) = (
        ((window.0 - width) / 2.0).round(),
        ((window.1 - height) / 2.0).round(),
    );
    let panel = compositor.CreateContainerVisual()?;
    panel.SetOffset(point(x, y))?;
    panel.SetSize(Vector2 {
        X: width,
        Y: height,
    })?;
    let surface = gfx.fill(DIALOG_SURFACE, width, height)?;
    surface.SetClip(&gfx.rounded_clip(width, height, px(layout.dialog_radius))?)?;
    panel.Children()?.InsertAtTop(&surface)?;
    let title = gfx.text(&Text {
        text: &data.title,
        font: Font::Bold,
        size: layout.dialog_title.size * scale,
        line: px(layout.dialog_title.line),
        color: color::PRIMARY,
        max_width: inner,
        max_lines: 1,
        spacing: 0.0,
    })?;
    title.place(pad, pad)?;
    let hint = gfx.text(&Text {
        text: &data.hint,
        font: Font::Regular,
        size: layout.caption.size * scale,
        line: px(layout.caption.line),
        color: TERTIARY,
        max_width: inner,
        max_lines: 1,
        spacing: 0.0,
    })?;
    hint.place(pad, hint_top)?;
    panel.Children()?.InsertAtTop(&title.visual)?;
    panel.Children()?.InsertAtTop(&hint.visual)?;
    let sample = compositor.CreateContainerVisual()?;
    sample.SetOffset(point(pad, sample_top))?;
    panel.Children()?.InsertAtTop(&sample)?;
    let clip = compositor.CreateContainerVisual()?;
    // As the page's list: the clip spans the panel, its insets the list's band (and a fade's depth more where one
    // shows); the fades draw the host's picture at the band's edges. The rings reach past the options, inside the band.
    clip.SetSize(Vector2 {
        X: width,
        Y: height,
    })?;
    let host = compositor.CreateContainerVisual()?;
    let list = compositor.CreateContainerVisual()?;
    list.SetOffset(point(pad, list_top))?;
    host.Children()?.InsertAtTop(&list)?;
    clip.Children()?.InsertAtTop(&host)?;
    panel.Children()?.InsertAtTop(&clip)?;
    let pitch = layout.button_height + layout.gap_s;
    let band = Vector2 {
        X: inner,
        Y: px((0.75 * pitch).min(extent.min(most) / 2.0)),
    };
    let top = gfx.edge_fade(&host.cast()?, point(pad, list_top), band, Fade::Down)?;
    let bottom = gfx.edge_fade(
        &host.cast()?,
        point(pad, list_top + list_height - band.Y),
        band,
        Fade::Up,
    )?;
    for fade in [&top, &bottom] {
        fade.visual.SetOpacity(0.0)?;
        panel.Children()?.InsertAtTop(&fade.visual)?;
    }
    let mut rows = Vec::new();
    for k in 0..data.options.len() {
        let row = compositor.CreateContainerVisual()?;
        row.SetOffset(point(
            px(layout.focus_reach),
            px(layout.gap_s) + k as f32 * px(layout.button_height + layout.gap_s),
        ))?;
        list.Children()?.InsertAtTop(&row)?;
        rows.push((row, Vec::new()));
    }
    layer.Children()?.InsertAtTop(&panel)?;
    let (title_rect, hint_rect) = (title.rect()?, hint.rect()?);
    Ok(ChoiceScene {
        layer,
        _texts: vec![title, hint],
        sample,
        _sample: Vec::new(),
        list,
        clip,
        fades: [top, bottom],
        rows,
        panel: [x, y, width, height],
        title: title_rect,
        hint: hint_rect,
        list_top,
        list_height,
        offset: 0.0,
        extent,
    })
}
