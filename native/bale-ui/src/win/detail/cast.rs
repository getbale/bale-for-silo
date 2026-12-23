//! A cast member's card on the title page (ui-pages.md B.1): the photo's circle, the name and the role.

use super::*;

/// A cast card: the circle with its photo, the name and the role centred under it in the slot's width.
pub(super) struct CastCard {
    pub(super) visual: ContainerVisual,
    pub(super) art: ContainerVisual,
    pub(super) picture: Option<Drawn>,
    pub(super) name: Drawn,
    pub(super) role: Option<Drawn>,
    pub(super) request: Option<u64>,
}

/// A cast card (ui-layout-gen.py `movie`): the circle, then the name (body, semibold) and the role (caption, quaternary) centred
/// on the photo, each at most the poster slot's width, one line each; with no role the name may take two lines.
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
    let line = |text, font, size: f32, height: f32, ink| {
        one_line(text, font, size * scale, px(height), ink, slot)
    };
    // Centred on the photo (the text may be as wide as the slot), by its typeset advance: the drawn box ends on the
    // next whole pixel (rule 8), which would put every odd one half a pixel left.
    let centred = |drawn: &Drawn, text: &Text, top: f32| -> Result<()> {
        // A cut line: its drawn width.
        let drawn_width = drawn.visual.Size()?.X - 2.0 * drawn.inset as f32;
        let advance = gfx.advance(text)?.min(drawn_width);
        drawn.place(((side - advance) / 2.0).round(), top)
    };
    // B.1 (decisions #26): the name semibold, the role regular.
    let mut name_text = line(
        &card.face.title,
        Font::Semibold,
        layout.body.size,
        layout.body.line,
        color::PRIMARY,
    );
    // No role: the name may wrap into the role's line, two lines then "…", each centred (B.2 item 2, owner 12-12).
    if card.role.is_empty() {
        name_text.max_lines = 2;
    }
    let wraps = card.role.is_empty() && gfx.text_height(&name_text)? > name_text.line;
    let name = if wraps {
        gfx.text_centered(&name_text)?
    } else {
        gfx.text(&name_text)?
    };
    let name_top = side + px(layout.gap_s);
    if wraps {
        let drawn_width = name.visual.Size()?.X - 2.0 * name.inset as f32;
        name.place(((side - drawn_width) / 2.0).round(), name_top)?;
    } else {
        centred(&name, &name_text, name_top)?;
    }
    name.visual.SetOpacity(color::TERTIARY_OPACITY)?;
    visual.Children()?.InsertAtTop(&name.visual)?;
    let role_text = line(
        &card.role,
        Font::Regular,
        layout.caption.size,
        layout.caption.line,
        color::QUATERNARY,
    );
    let role = (!card.role.is_empty())
        .then(|| gfx.text(&role_text))
        .transpose()?;
    if let Some(role) = &role {
        centred(role, &role_text, name_top + px(layout.body.line))?;
        visual.Children()?.InsertAtTop(&role.visual)?;
    }
    Ok(CastCard {
        visual,
        art,
        picture: None,
        name,
        role,
        request: None,
    })
}
