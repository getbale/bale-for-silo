//! What Home and the landing pages share: a row (heading, strip, rings, cards) and content that crossfades (the hero's
//! text, the backdrop).

use std::collections::BTreeMap;

use windows::UI::Composition::{CompositionScopedBatch, Compositor, ContainerVisual};
use windows_core::{Interface, Result};

use super::card::{CardView, Rings};
use super::gfx::{Drawn, Graphics};
use super::motion::Motion;
use super::text::{Font, Text};
use crate::layout::{Layout, Slots, color};

/// Content that crossfades: the newest layer on top, older ones until the fade has ended.
pub struct Fading {
    pub parent: ContainerVisual,
    layers: Vec<(u64, ContainerVisual, Vec<Drawn>)>,
    batch: Option<CompositionScopedBatch>,
}

pub struct RowView {
    pub visual: ContainerVisual,
    pub strip: ContainerVisual,
    pub rings: Rings,
    focused: Option<usize>,
    pub cards: BTreeMap<usize, CardView>,
    pub heading: Drawn,
}

impl Fading {
    pub fn new(compositor: &Compositor) -> Result<Self> {
        Ok(Self {
            parent: compositor.CreateContainerVisual()?,
            layers: Vec::new(),
            batch: None,
        })
    }

    /// Fades `drawn` in over what is shown; `out` fades that out as well (text, which the new layer doesn't cover).
    /// The first content appears at once. `ended` gets the new layer's id on the UI thread.
    pub fn show(
        &mut self,
        gfx: &Graphics,
        motion: &Motion,
        drawn: Vec<Drawn>,
        out: bool,
        ms: u64,
        ended: impl Fn(u64) + Send + 'static,
    ) -> Result<()> {
        if ms == 0 {
            self.clear()?;
        }
        let layer = gfx.compositor.CreateContainerVisual()?;
        for item in &drawn {
            layer.Children()?.InsertAtTop(&item.visual)?;
        }
        self.parent.Children()?.InsertAtTop(&layer)?;
        let id = self.layers.last().map_or(0, |(id, ..)| id + 1);
        if !self.layers.is_empty() {
            layer.SetOpacity(0.0)?;
            let old = &self.layers;
            self.batch = Some(motion.batch(
                || {
                    motion.fade(&layer.cast()?, 1.0, ms)?;
                    if out {
                        for (_, visual, _) in old {
                            motion.fade(&visual.cast()?, 0.0, ms)?;
                        }
                    }
                    Ok(())
                },
                move || ended(id),
            )?);
        }
        self.layers.push((id, layer, drawn));
        Ok(())
    }

    /// Takes every layer away at once.
    pub fn clear(&mut self) -> Result<()> {
        self.batch = None;
        self.parent.Children()?.RemoveAll()?;
        self.layers.clear();
        Ok(())
    }

    /// How many layers are held (two while they crossfade).
    pub fn len(&self) -> usize {
        self.layers.len()
    }

    /// Layer `id` is fully shown: the ones under it go.
    pub fn ended(&mut self, id: u64) -> Result<()> {
        // A layer whose own fade-in was replaced by a fade-out ends too; only the newest covers the others.
        if self.layers.last().is_none_or(|(newest, ..)| *newest != id) {
            return Ok(());
        }
        let parent = self.parent.Children()?;
        for (_, visual, _) in self.layers.drain(..self.layers.len() - 1) {
            parent.Remove(&visual)?;
        }
        Ok(())
    }
}

impl RowView {
    pub fn new(
        gfx: &Graphics,
        layout: &Layout,
        scale: f32,
        title: &str,
        slots: &Slots,
    ) -> Result<Self> {
        let px = |epx: f32| (epx * scale).round();
        let visual = gfx.compositor.CreateContainerVisual()?;
        let heading = gfx.text(&Text {
            text: title,
            font: Font::Semibold,
            size: layout.heading.size * scale,
            line: px(layout.heading.line),
            color: color::PRIMARY,
            max_width: px(layout.content_right - layout.content_left),
            max_lines: 1,
            spacing: 0.0,
        })?;
        heading.place(px(layout.content_left), 0.0)?;
        visual.Children()?.InsertAtTop(&heading.visual)?;
        let strip = gfx.compositor.CreateContainerVisual()?;
        visual.Children()?.InsertAtTop(&strip)?;
        let rings = Rings::new(gfx, &strip, layout, scale, slots)?;
        Ok(Self {
            rings,
            visual,
            strip,
            focused: None,
            cards: BTreeMap::new(),
            heading,
        })
    }

    /// Moves the ring and the bright caption to `focused`.
    pub fn set_focus(
        &mut self,
        gfx: &Graphics,
        motion: &Motion,
        slots: &Slots,
        scale: f32,
        focused: Option<usize>,
    ) -> Result<()> {
        if self.focused == focused {
            return Ok(());
        }
        let px = |epx: f32| (epx * scale).round();
        if let Some(card) = self.focused.and_then(|old| self.cards.get(&old)) {
            card.set_focused(gfx, motion, false)?;
        }
        let at = focused.map(|new| (px(slots.left + new as f32 * slots.pitch), 0.0));
        self.rings.show(motion, at)?;
        if let Some(card) = focused.and_then(|new| self.cards.get(&new)) {
            card.set_focused(gfx, motion, true)?;
        }
        self.focused = focused;
        Ok(())
    }
}
