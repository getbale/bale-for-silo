//! The title page's action row (ui-pages.md B.1 "Action row"): Play white and labelled; the others circles, the
//! focused one a labelled pill that the buttons after it make room for; the ring on the focused button.

use super::pill::{Pill, fade};
use super::*;
use crate::pills::{ButtonSizes, Widths, button, places};

#[derive(Default)]
pub(super) struct ActionRow {
    /// What the buttons show.
    items: Vec<ActionItem>,
    pub(super) views: Vec<ActionView>,
    /// The wide button, and the one with the ring (none while focus is outside the page).
    state: (Option<usize>, Option<usize>),
}

/// One button of the action row; its parts' boxes are in pixels from its top left.
pub(super) struct ActionView {
    pill: Pill,
    widths: Widths,
    /// Its final place in the page, in pixels.
    pub(super) rect: [f32; 4],
    icon: Option<[f32; 4]>,
    label: Option<(Drawn, [f32; 4])>,
    /// The label's first capital and first plain small letter (Trueline's `capital` and `low`).
    letters: Option<([f32; 4], [f32; 4])>,
    _drawn: Vec<Drawn>,
}

impl DetailView {
    /// Changed buttons are drawn again in their places; a focus move slides the ones there are.
    pub(super) fn show_actions(&mut self) -> Result<()> {
        let Some(scene) = &mut self.scene else {
            return Ok(());
        };
        let (layout, scale) = (scene.layout, scene.scale);
        let px = |epx: f32| (epx * scale).round();
        let first = lead(&self.page.actions);
        let wide = self.model.expanded().map(|index| index + first);
        let state = (wide, wide.filter(|_| self.active));
        let row = &mut scene.action_row;
        let changed = row.items != self.page.actions;
        if changed {
            let views = self
                .page
                .actions
                .iter()
                .map(|item| ActionView::new(&self.gfx, &layout, scale, item))
                .collect::<Result<Vec<_>>>()?;
            let children = scene.actions.Children()?;
            children.RemoveAll()?;
            for view in &views {
                children.InsertAtTop(&view.pill.visual)?;
            }
            row.views = views;
            row.items.clone_from(&self.page.actions);
        } else if row.state == state {
            return Ok(());
        }
        let before = std::mem::replace(&mut row.state, state);
        let motion = (!changed).then_some(&self.motion);
        let widths = row.views.iter().map(|view| view.widths);
        let places = places(px(layout.content_left), px(layout.gap_s), widths, wide);
        for (k, (view, place)) in row.views.iter_mut().zip(places).enumerate() {
            // Every button, also one that is only on its way: the gaps between them stay right.
            view.go(motion, place)?;
            let look = |(wide, focused)| (wide == Some(k), focused == Some(k));
            if changed || look(before) != look(state) {
                view.look(motion, look(state).1)?;
            }
        }
        Ok(())
    }
}

impl ActionRow {
    /// The focused button's ring, its outer edge `reach` outside the button's final place.
    pub(super) fn ring(&self, reach: f32) -> Option<[f32; 4]> {
        let [x, y, w, h] = self.views.get(self.state.1?)?.rect;
        Some([x - reach, y - reach, w + 2.0 * reach, h + 2.0 * reach])
    }
}

impl ActionView {
    fn new(gfx: &Graphics, layout: &Layout, scale: f32, item: &ActionItem) -> Result<Self> {
        let px = |epx: f32| (epx * scale).round();
        let sizes = ButtonSizes {
            height: px(layout.button_height),
            icon: px(layout.button_icon),
            pad: px(layout.button_pad),
            gap: px(layout.gap_s),
        };
        let (height, side) = (sizes.height, sizes.icon);
        let (kind, play) = (item.kind, item.kind == ActionKind::Play);
        let ink = if kind.white() {
            color::FILL_FOCUSED_TEXT
        } else {
            color::PRIMARY
        };
        let line = |text, font, color| {
            let size = layout.body.size * scale;
            let max_width = px(layout.content_right - layout.content_left);
            one_line(text, font, size, height, color, max_width)
        };
        let label_text = line(&item.label, Font::Semibold, ink);
        let label = (kind != ActionKind::More)
            .then(|| gfx.text(&label_text))
            .transpose()?;
        let detail = item
            .detail
            .as_deref()
            .filter(|_| play)
            .map(|text| gfx.text(&line(text, Font::Regular, color::TIME_LEFT)))
            .transpose()?;
        let ink_width =
            |d: &Drawn| -> Result<f32> { Ok(d.visual.Size()?.X - 2.0 * d.inset as f32) };
        let at = button(
            kind,
            sizes,
            label.as_ref().map_or(Ok(0.0), ink_width)?,
            detail.as_ref().map(ink_width).transpose()?,
        );
        let top = px(layout.buttons.top);
        let widest = at.widths.wide;
        let ring = (px(layout.focus_reach), px(layout.focus_line));
        let pill = Pill::new(gfx, (top, height), widest, ring)?;
        let parts = pill.body.Children()?;
        let fill = if kind.white() {
            color::FILL_FOCUSED
        } else {
            color::FILL_REST
        };
        parts.InsertAtTop(&gfx.fill(fill, widest, height)?)?;
        if let Some(progress) = item.progress.filter(|_| play) {
            let tint = (widest * progress.clamp(0.0, 1.0)).round();
            if tint > 0.0 {
                parts.InsertAtTop(&gfx.fill(color::PROGRESS_TINT, tint, height)?)?;
            }
        }
        let mut drawn = Vec::new();
        // B.1 (decisions #25): Play's triangle is filled; the other actions keep their outline icons.
        let icon = if play {
            Some(gfx.glyph(crate::icon::Glyph::Play, side, ink)?)
        } else {
            kind.icon()
                .map(|icon| gfx.icon(icon, side, ink))
                .transpose()?
        };
        let icon_top = ((height - side) / 2.0).round();
        let icon_at = icon.is_some().then_some([at.icon, icon_top, side, side]);
        if let Some(icon) = icon {
            icon.place(at.icon, icon_top)?;
            parts.InsertAtTop(&icon.visual)?;
            drawn.push(icon);
        }
        let lift = px(layout.label_lift);
        if let Some(detail) = detail {
            detail.place(at.detail, -lift)?;
            parts.InsertAtTop(&detail.visual)?;
            drawn.push(detail);
        }
        let mut letters = None;
        let label = match label {
            Some(label) => {
                label.place(at.label, -lift)?;
                parts.InsertAtTop(&label.visual)?;
                let r = label.rect()?;
                if let Some((capital, low)) = crate::trueline::capital_and_low(&item.label) {
                    let letter = |index| -> Result<[f32; 4]> {
                        let b = gfx.letter_box(&label_text, index)?;
                        Ok([r[0] + b[0], r[1] + b[1], b[2], b[3]])
                    };
                    letters = Some((letter(capital)?, letter(low)?));
                }
                Some((label, r))
            }
            None => None,
        };
        Ok(Self {
            pill,
            widths: at.widths,
            rect: [0.0, top, 0.0, height],
            icon: icon_at,
            label,
            letters,
            _drawn: drawn,
        })
    }

    /// Goes to its place in the row: its left edge and its width.
    fn go(&mut self, motion: Option<&Motion>, (x, width): (f32, f32)) -> Result<()> {
        (self.rect[0], self.rect[2]) = (x, width);
        self.pill.go(motion, (x, width))
    }

    /// Its label at the width it goes to, and its ring.
    fn look(&self, motion: Option<&Motion>, focused: bool) -> Result<()> {
        if let Some((label, _)) = &self.label {
            let shown = if self.reads() { 1.0 } else { 0.0 };
            fade(motion, &label.visual.cast()?, shown)?;
        }
        self.pill.outline(motion, focused)
    }

    /// Its label shows: it is a wide pill, or labelled always, which is as wide at rest.
    fn reads(&self) -> bool {
        self.rect[2] == self.widths.wide
    }

    /// The icon in the page, the button at its final place.
    pub(super) fn icon(&self) -> Option<[f32; 4]> {
        self.icon.map(|part| self.in_page(part))
    }

    /// The label in the page; none for a circle.
    pub(super) fn label(&self) -> Option<[f32; 4]> {
        let (_, part) = self.label.as_ref().filter(|_| self.reads())?;
        Some(self.in_page(*part))
    }

    pub(super) fn letters(&self) -> Option<([f32; 4], [f32; 4])> {
        let (capital, low) = self.letters?;
        Some((self.in_page(capital), self.in_page(low)))
    }

    fn in_page(&self, [x, y, w, h]: [f32; 4]) -> [f32; 4] {
        [self.rect[0] + x, self.rect[1] + y, w, h]
    }
}
