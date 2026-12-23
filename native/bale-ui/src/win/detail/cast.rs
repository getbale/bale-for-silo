//! A cast member's card on the title page (ui-pages.md B.1): the photo's circle, the name and the role.

use super::*;
use crate::card::centred_line;
use crate::win::caption::Caption;
use crate::win::people::person_mark;

/// A cast card: the circle with its photo, the name and the role centred under it in the slot's width.
pub(super) struct CastCard {
    pub(super) visual: ContainerVisual,
    art: ContainerVisual,
    pub(super) picture: Option<Drawn>,
    /// The contact mark in the circle of someone without a photo.
    person: Option<Drawn>,
    pub(super) name: Caption,
    pub(super) role: Option<Drawn>,
    pub(super) request: Option<u64>,
}

impl CastCard {
    /// Shows the contact mark: there is no photo, or it can't be read.
    pub(super) fn show_person(&mut self, gfx: &Graphics) -> Result<()> {
        if self.person.is_none() {
            let mark = person_mark(gfx, self.art.Size()?.X)?;
            self.art.Children()?.InsertAtTop(&mark.visual)?;
            self.person = Some(mark);
        }
        Ok(())
    }

    /// Shows the decoded photo, faded in with `motion`.
    pub(super) fn attach_picture(&mut self, motion: Option<&Motion>, drawn: Drawn) -> Result<()> {
        if let Some(motion) = motion {
            drawn.visual.SetOpacity(0.0)?;
            motion.fade(&drawn.visual.cast()?, 1.0, timing::FOCUS)?;
        }
        let parts = self.art.Children()?;
        if let Some(mark) = self.person.take() {
            parts.Remove(&mark.visual)?;
        }
        parts.InsertAtTop(&drawn.visual)?;
        self.picture = Some(drawn);
        Ok(())
    }
}

/// A cast card (ui-layout-gen.py `movie`): the circle, then the name (body, semibold) and the role (caption, quaternary) centred
/// on the photo, each at most the poster slot's width, one line each; with no role the name may take two lines. A cut
/// name scrolls while the card has focus.
pub(super) fn cast_card(
    gfx: &Graphics,
    layout: &Layout,
    scale: f32,
    card: &SectionCard,
) -> Result<CastCard> {
    let px = |epx: f32| (epx * scale).round();
    let cast = layout.cast;
    let side = px(cast.width);
    let slot = px(layout.poster.width);
    let visual = gfx.compositor.CreateContainerVisual()?;
    let art = gfx.compositor.CreateContainerVisual()?;
    art.SetSize(Vector2 { X: side, Y: side })?;
    art.SetClip(&gfx.rounded_clip(side, side, side / 2.0)?)?;
    art.Children()?
        .InsertAtBottom(&gfx.fill(color::PANEL, side, side)?)?;
    visual.Children()?.InsertAtTop(&art)?;
    // Centred on the photo (the text may be as wide as the slot), by its typeset advance: the drawn box ends on the
    // next whole pixel (rule 8), which would put every odd one half a pixel left.
    let centred = |drawn: &Drawn, text: &Text| -> Result<(f32, f32)> {
        // A cut line: its drawn width.
        let drawn_width = drawn.visual.Size()?.X - 2.0 * drawn.inset as f32;
        let advance = gfx.advance(text)?.min(drawn_width);
        Ok(centred_line(side, slot, advance))
    };
    // B.1 (decisions #26): the name semibold, the role regular.
    let mut name_style = one_line(
        "",
        Font::Semibold,
        layout.body.size * scale,
        px(layout.body.line),
        color::PRIMARY,
        slot,
    );
    // No role: the name may wrap into the role's line, two lines then "…", each centred (B.2 item 2, owner 12-12).
    if card.role.is_empty() {
        name_style.max_lines = 2;
    }
    let name_text = Text {
        text: &card.face.title,
        ..name_style
    };
    let wraps = card.role.is_empty() && gfx.text_height(&name_text)? > name_text.line;
    let (line, (left, width)) = if wraps {
        let line = gfx.text_centered(&name_text)?;
        let drawn_width = line.visual.Size()?.X - 2.0 * line.inset as f32;
        (line, centred_line(side, slot, drawn_width))
    } else {
        let line = gfx.text(&name_text)?;
        let at = centred(&line, &name_text)?;
        (line, at)
    };
    let name_top = side + px(layout.gap_s);
    let name = Caption::new(
        gfx,
        scale,
        (&card.face.title, name_style),
        line,
        (left, name_top),
        width,
    )?;
    visual.Children()?.InsertAtTop(&name.line.visual)?;
    let role_text = one_line(
        &card.role,
        Font::Regular,
        layout.caption.size * scale,
        px(layout.caption.line),
        color::QUATERNARY,
        slot,
    );
    let role = (!card.role.is_empty())
        .then(|| gfx.text(&role_text))
        .transpose()?;
    if let Some(role) = &role {
        let (left, _) = centred(role, &role_text)?;
        role.place(left, name_top + px(layout.body.line))?;
        visual.Children()?.InsertAtTop(&role.visual)?;
    }
    Ok(CastCard {
        visual,
        art,
        picture: None,
        person: None,
        name,
        role,
        request: None,
    })
}
