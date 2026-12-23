//! The season tab row of the title page's episodes (ui-components B.4 Season tabs), and its pill, which the player's
//! shelf draws too.

use super::*;

/// The season tab row (ui-components B.4 Season tabs): the pills from the content edge, scrolled only to keep the
/// focused (else the selected) one whole inside the content edges.
pub(super) struct TabRow {
    pub(super) row: ContainerVisual,
    /// Each pill's left and width in pixels, unscrolled.
    pub(super) boxes: Vec<(f32, f32)>,
    /// What the pills show: (focused, selected); None before the first draw.
    pub(super) state: Option<(Option<usize>, usize)>,
    pub(super) scroll: f32,
    pub(super) _drawn: Vec<Drawn>,
}

/// Redraws the season tabs when focus or the selection changed, and scrolls the row to keep the focused (else the
/// selected) pill whole inside the content edges (PM-Series-7; TM-2 like a rail).
#[allow(clippy::too_many_arguments)]
pub(super) fn show_tabs(
    gfx: &Graphics,
    motion: &Motion,
    layout: &Layout,
    scale: f32,
    tabs: &[SeasonTab],
    row: &mut TabRow,
    state: (Option<usize>, usize),
    animate: bool,
) -> Result<()> {
    if row.state == Some(state) {
        return Ok(());
    }
    let first = row.state.is_none();
    row.state = Some(state);
    let px = |epx: f32| (epx * scale).round();
    let children = row.row.Children()?;
    children.RemoveAll()?;
    row._drawn.clear();
    row.boxes.clear();
    let (focused, selected) = state;
    let mut x = px(layout.content_left);
    for (k, tab) in tabs.iter().enumerate() {
        let (pill, width, drawn) =
            season_pill(gfx, layout, scale, tab, focused == Some(k), selected == k)?;
        pill.SetOffset(point(x, 0.0))?;
        children.InsertAtTop(&pill)?;
        row._drawn.extend(drawn);
        row.boxes.push((x, width));
        x += width + px(layout.gap_s);
    }
    let (left, right) = (px(layout.content_left), px(layout.content_right));
    if let Some(&(x, w)) = row.boxes.get(focused.unwrap_or(selected)) {
        if x + w - row.scroll > right {
            row.scroll = x + w - right;
        }
        if x - row.scroll < left {
            row.scroll = x - left;
        }
    }
    if animate && !first {
        motion.slide_x(&row.row.cast()?, -row.scroll, timing::SCROLL)
    } else {
        row.row.SetOffset(point(-row.scroll, 0.0))
    }
}

/// A season tab: a B.4 pill at tab height (white 10 %, selected 20 %; label white 60 %, bright when selected or
/// focused; focus the cursor line inside it), "<season> · <count>" while focused with the count in tertiary ink, and a
/// started season's unwatched share shaded black 45 % inside its outline.
pub(in crate::win) fn season_pill(
    gfx: &Graphics,
    layout: &Layout,
    scale: f32,
    tab: &SeasonTab,
    focused: bool,
    selected: bool,
) -> Result<(ContainerVisual, f32, Vec<Drawn>)> {
    let px = |epx: f32| (epx * scale).round();
    let height = px(tab_height(layout));
    let radius = height / 2.0;
    let pad = px(layout.gap_m);
    let ink = if focused || selected {
        color::PRIMARY
    } else {
        color::with_alpha(color::PRIMARY, TAB_LABEL_REST)
    };
    let text = |text: &str, color: u32| {
        gfx.text(&Text {
            text,
            font: Font::Regular,
            size: layout.body.size * scale,
            line: height,
            color,
            max_width: px(layout.content_right - layout.content_left),
            max_lines: 1,
            spacing: 0.0,
        })
    };
    let ink_width =
        |drawn: &Drawn| -> Result<f32> { Ok(drawn.visual.Size()?.X - 2.0 * drawn.inset as f32) };
    let mut drawn = vec![text(&tab.name, ink)?];
    drawn[0].place(pad, 0.0)?;
    let mut x = pad + ink_width(&drawn[0])?;
    if focused && !tab.count.is_empty() {
        let count = text(
            &format!(" \u{b7} {}", tab.count),
            color::with_alpha(color::PRIMARY, color::TERTIARY_OPACITY),
        )?;
        count.place(x, 0.0)?;
        x += ink_width(&count)?;
        drawn.push(count);
    }
    let width = x + pad;
    let visual = gfx.compositor.CreateContainerVisual()?;
    visual.SetSize(Vector2 {
        X: width,
        Y: height,
    })?;
    let body = gfx.compositor.CreateContainerVisual()?;
    body.SetSize(Vector2 {
        X: width,
        Y: height,
    })?;
    body.SetClip(&gfx.rounded_clip(width, height, radius)?)?;
    let alpha = if selected { TAB_SELECTED } else { TAB_REST };
    body.Children()?.InsertAtTop(&gfx.fill(
        color::with_alpha(color::PRIMARY, alpha),
        width,
        height,
    )?)?;
    if tab.watched > 0.0 && tab.watched < 1.0 {
        let from = (tab.watched * width).round();
        let shade = gfx.fill(TAB_SHADE, width - from, height)?;
        shade.SetOffset(point(from, 0.0))?;
        body.Children()?.InsertAtTop(&shade)?;
    }
    visual.Children()?.InsertAtTop(&body)?;
    for part in &drawn {
        visual.Children()?.InsertAtTop(&part.visual)?;
    }
    if focused {
        visual.Children()?.InsertAtTop(&gfx.outline_in(
            color::PRIMARY,
            width,
            height,
            radius,
            px(layout.focus_line),
        )?)?;
    }
    Ok((visual, width, drawn))
}

/// B.4 pills: white 10 % at rest, 20 % selected; the label white 60 % at rest.
pub(in crate::win) const TAB_REST: f32 = 0.10;
const TAB_SELECTED: f32 = 0.20;
const TAB_LABEL_REST: f32 = 0.60;
/// B.4 Season tabs: a started season's unwatched share, black 45 %.
const TAB_SHADE: u32 = 0x7300_0000;
