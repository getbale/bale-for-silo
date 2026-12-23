//! A row of the title page that is drawn with other cards keeps its view ([`crate::detail_keep`]): the cards that stay
//! aren't touched, so their pictures, the focus ring and a slide on its way go on as they are.

use super::*;
use crate::detail_keep::{Carried, carry, retained_sections};
use crate::layout::Slots;

impl DetailView {
    /// Goes over to `page`'s sections: a row keeps its view, and in it the cards that are still there. The others leave
    /// their pictures to the new cards with the same art.
    pub(super) fn retain_sections(&mut self, page: &Page) -> Result<()> {
        let Some(scene) = &mut self.scene else {
            return Ok(());
        };
        let mut keep = retained_sections(&self.page.sections, &page.sections);
        if self.page.badges != page.badges {
            for (section, index) in self.page.sections.iter().zip(&mut keep) {
                if matches!(section.shape, SectionShape::Wide | SectionShape::Poster) {
                    *index = None;
                }
            }
        }
        // Where the cards that stay were, by section and column, and where they are now.
        let mut stay = HashMap::new();
        for (old, mut view) in std::mem::take(&mut scene.views) {
            let was = &self.page.sections[old];
            let gone = if let Some(new) = keep[old] {
                let is = &page.sections[new];
                let slots = slots(&scene.layout, is.shape);
                let (moved, gone) = view.carry((was, is), slots, scene.scale)?;
                if was != is {
                    let (stayed, left) = (moved.len(), gone.len());
                    log::write(&format!(
                        "detail row kept {new}: {stayed} cards, {left} gone"
                    ));
                }
                stay.extend(moved.into_iter().map(|(c, now)| ((old, c), (new, now))));
                scene.views.insert(new, view);
                gone
            } else {
                scene.sections.Children()?.Remove(&view.visual)?;
                view.cards
            };
            for (column, mut card) in gone {
                if let Some(drawn) = card.take_picture()? {
                    let art = was.cards[column].art.clone();
                    scene.left.push((was.shape, art, drawn));
                }
            }
        }
        self.requests.retain(|&id, target| {
            if let Target::Card(section, column) = target {
                let Some(&now) = stay.get(&(*section, *column)) else {
                    self.loader.cancel(id);
                    return false;
                };
                (*section, *column) = now;
            }
            true
        });
        log::write(&format!(
            "detail sections kept {} of {}",
            scene.views.len(),
            page.sections.len()
        ));
        Ok(())
    }
}

impl SectionView {
    /// Where card `column` starts in the strip, in pixels. The strip's own places count from [`Self::origin`].
    pub(super) fn card_x(&self, slots: &Slots, scale: f32, column: isize) -> f32 {
        (card_left(slots, (column - self.origin) as f32) * scale).round()
    }

    /// Where the strip stands with card `first` in the first visible slot, in pixels.
    pub(super) fn strip_x(&self, slots: &Slots, scale: f32, first: usize) -> f32 {
        -((first as isize - self.origin) as f32 * slots.pitch * scale).round()
    }

    /// Goes over from the cards of `old` to those of `new`: the columns of the ones that stay, before and now, and the
    /// others by the columns they had, taken out of the strip.
    pub(super) fn carry(
        &mut self,
        (old, new): (&Section, &Section),
        slots: &Slots,
        scale: f32,
    ) -> Result<(BTreeMap<usize, usize>, BTreeMap<usize, CardKind>)> {
        let mut gone = BTreeMap::new();
        if new.shape == SectionShape::Facts {
            return Ok((BTreeMap::new(), gone));
        }
        let drawn = self.cards.keys().copied();
        let Carried { cards: stay, shift } = carry(old, new, drawn, self.focused);
        match shift {
            Some(shift) => self.origin += shift,
            // Other cards alone: the row starts at its place, not in the slide of the ones before.
            None => (self.origin, self.strip_at) = (0, None),
        }
        let strip = self.strip.Children()?;
        for (column, card) in std::mem::take(&mut self.cards) {
            if let Some(&now) = stay.get(&column) {
                let x = self.card_x(slots, scale, now as isize);
                card.visual().SetOffset(point(x, 0.0))?;
                self.cards.insert(now, card);
            } else {
                strip.Remove(card.visual())?;
                gone.insert(column, card);
            }
        }
        let was_focused = self.focused.take();
        self.focused = was_focused.and_then(|column| stay.get(&column).copied());
        if stay.is_empty() || was_focused.is_some() && self.focused.is_none() {
            self.rings.hide()?;
        }
        Ok((stay, gone))
    }

    /// PM-Series-6: a season still loading shows skeleton cards at the rail's ends (ui-components Loading), in the card
    /// columns before the first card and after the last, under the page's light.
    pub(super) fn show_skeletons(
        &mut self,
        gfx: &Graphics,
        data: &Section,
        slots: &Slots,
        scale: f32,
        (sweep, window): (&mut Option<Sweep>, f32),
    ) -> Result<()> {
        let px = |epx: f32| (epx * scale).round();
        let (before, after) = (data.skeletons.0 as isize, data.skeletons.1 as isize);
        let cards = data.cards.len() as isize;
        let places: Vec<f32> = (-before..0)
            .chain(cards..cards + after)
            .map(|column| self.card_x(slots, scale, column))
            .collect();
        if self
            .skeletons
            .iter()
            .map(|tile| tile.0)
            .eq(places.iter().copied())
        {
            return Ok(());
        }
        let strip = self.strip.Children()?;
        for (_, tile) in self.skeletons.drain(..) {
            strip.Remove(&tile)?;
        }
        for x in places {
            let size = (px(slots.width), px(slots.height));
            let tile = light(sweep, gfx, window)?.tile(gfx, (x, 0.0), size, px(slots.radius))?;
            strip.InsertAtBottom(&tile)?;
            self.skeletons.push((x, tile));
        }
        Ok(())
    }

    /// PM-Series-9: what a season without episodes says, where its cards would start.
    pub(super) fn show_empty(
        &mut self,
        gfx: &Graphics,
        layout: &Layout,
        scale: f32,
        data: &Section,
    ) -> Result<()> {
        if self.empty.as_ref().map(|(text, _)| text) == data.empty.as_ref() {
            return Ok(());
        }
        let parts = self.visual.Children()?;
        if let Some((_, drawn)) = self.empty.take() {
            parts.Remove(&drawn.visual)?;
        }
        let Some(text) = &data.empty else {
            return Ok(());
        };
        let px = |epx: f32| (epx * scale).round();
        let (left, right) = (px(layout.content_left), px(layout.content_right));
        let drawn = gfx.text(&one_line(
            text,
            Font::Regular,
            layout.body.size * scale,
            px(layout.body.line),
            color::SECONDARY,
            right - left,
        ))?;
        drawn.place(left, px(art_top(layout, data)))?;
        parts.InsertAtTop(&drawn.visual)?;
        self.empty = Some((text.clone(), drawn));
        Ok(())
    }
}
