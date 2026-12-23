//! The season tab row of the title page's episodes (ui-components B.4 Season tabs), and its pill, which the player's
//! shelf draws too.

use super::pill::{Pill, fade, slide};
use super::*;
use crate::pills::{Widths, places, season_tab};

/// The season tab row (ui-components B.4 Season tabs): the pills from the content edge, scrolled only to keep the
/// focused (else the selected) one whole inside the content edges.
pub(super) struct TabRow {
    pub(super) row: ContainerVisual,
    /// The seasons the pills show.
    tabs: Vec<SeasonTab>,
    pills: Vec<SeasonPill>,
    /// Each pill's final left and width in pixels, unscrolled.
    pub(super) boxes: Vec<(f32, f32)>,
    /// What the pills show: (focused, selected); None before the first draw.
    state: Option<(Option<usize>, usize)>,
    pub(super) scroll: f32,
}

impl TabRow {
    pub(super) fn new(gfx: &Graphics) -> Result<Self> {
        Ok(Self {
            row: gfx.compositor.CreateContainerVisual()?,
            tabs: Vec::new(),
            pills: Vec::new(),
            boxes: Vec::new(),
            state: None,
            scroll: 0.0,
        })
    }
}

/// Slides the season tabs to their places when focus or the selection changed, drawing them again in place when the
/// seasons did, and scrolls the row to keep the focused (else the selected) pill whole inside the content edges, at
/// the width it will have (PM-Series-7; TM-2 like a rail).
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
    if row.tabs != tabs {
        let pills = tabs
            .iter()
            .map(|tab| SeasonPill::new(gfx, layout, scale, tab))
            .collect::<Result<Vec<_>>>()?;
        let children = row.row.Children()?;
        children.RemoveAll()?;
        for pill in &pills {
            children.InsertAtTop(&pill.pill.visual)?;
        }
        (row.tabs, row.pills, row.state) = (tabs.to_vec(), pills, None);
    }
    if row.state == Some(state) {
        return Ok(());
    }
    let before = row.state.replace(state);
    let steps = before.map(|_| motion);
    let px = |epx: f32| (epx * scale).round();
    let (left, right) = (px(layout.content_left), px(layout.content_right));
    let (focused, selected) = state;
    let widths = row.pills.iter().map(|pill| pill.widths);
    row.boxes = places(left, px(layout.gap_s), widths, focused);
    for (k, (pill, &place)) in row.pills.iter().zip(&row.boxes).enumerate() {
        // Every pill, also one that is only on its way: the gaps between them stay right.
        pill.go(steps, place)?;
        let look =
            |(focused, selected): (Option<usize>, usize)| (focused == Some(k), selected == k);
        if before.map(look) != Some(look(state)) {
            pill.look(steps, look(state))?;
        }
    }
    let Some(&(x, width)) = row.boxes.get(focused.unwrap_or(selected)) else {
        return Ok(());
    };
    // No end to scroll back to: a last tab that shrinks leaves the row where it is.
    let (view, total) = (right - left, f32::INFINITY);
    let scroll = crate::avatars::reveal(row.scroll, view, total, Some((x - left, width)));
    if scroll == row.scroll {
        return Ok(());
    }
    row.scroll = scroll;
    if animate && before.is_some() {
        motion.slide_x(&row.row.cast()?, -scroll, timing::SCROLL)
    } else {
        row.row.SetOffset(point(-scroll, 0.0))
    }
}

/// A season tab: a B.4 pill at tab height (white 10 %, selected 20 %; its name white 60 %, bright when selected or
/// focused; focus the cursor line inside it), "<season> · <count>" while focused with the count in tertiary ink, and a
/// started season's unwatched share shaded black 45 % inside its outline.
struct SeasonPill {
    pill: Pill,
    widths: Widths,
    fill: Sprite,
    /// The shade, and the watched share it starts at.
    shade: Option<(Sprite, f32)>,
    name: Drawn,
    count: Option<Drawn>,
}

impl SeasonPill {
    fn new(gfx: &Graphics, layout: &Layout, scale: f32, tab: &SeasonTab) -> Result<Self> {
        let px = |epx: f32| (epx * scale).round();
        let height = px(tab_height(layout));
        let text = |text: &str, color: u32| {
            let size = layout.body.size * scale;
            let max_width = px(layout.content_right - layout.content_left);
            gfx.text(&one_line(
                text,
                Font::Regular,
                size,
                height,
                color,
                max_width,
            ))
        };
        let ink_width = |drawn: &Drawn| -> Result<f32> {
            Ok(drawn.visual.Size()?.X - 2.0 * drawn.inset as f32)
        };
        let name = text(&tab.name, color::PRIMARY)?;
        let count = (!tab.count.is_empty())
            .then(|| {
                text(
                    &format!(" \u{b7} {}", tab.count),
                    color::with_alpha(color::PRIMARY, color::TERTIARY_OPACITY),
                )
            })
            .transpose()?;
        let (pad, name_width) = (px(layout.gap_m), ink_width(&name)?);
        let count_width = count.as_ref().map_or(Ok(0.0), ink_width)?;
        let widths = season_tab(pad, name_width, count_width);
        let cursor = (0.0, px(layout.focus_line));
        let pill = Pill::new(gfx, (0.0, height), widths.wide, cursor)?;
        let parts = pill.body.Children()?;
        let fill = gfx.fill(color::PRIMARY, widths.wide, height)?;
        parts.InsertAtTop(&fill)?;
        let shade = if tab.watched > 0.0 && tab.watched < 1.0 {
            // To the pill's right end at any width: its edge cuts the rest.
            let shade = gfx.fill(TAB_SHADE, widths.wide, height)?;
            parts.InsertAtTop(&shade)?;
            Some((shade, tab.watched))
        } else {
            None
        };
        name.place(pad, 0.0)?;
        parts.InsertAtTop(&name.visual)?;
        if let Some(count) = &count {
            count.place(pad + name_width, 0.0)?;
            parts.InsertAtTop(&count.visual)?;
        }
        Ok(Self {
            pill,
            widths,
            fill,
            shade,
            name,
            count,
        })
    }

    /// Goes to its place in the row: its left edge and its width.
    fn go(&self, motion: Option<&Motion>, place: (f32, f32)) -> Result<()> {
        if let Some((shade, watched)) = &self.shade {
            let from = (watched * place.1).round();
            slide(motion, &shade.cast()?, (from, 0.0))?;
        }
        self.pill.go(motion, place)
    }

    fn look(&self, motion: Option<&Motion>, (focused, selected): (bool, bool)) -> Result<()> {
        let fill = if selected { TAB_SELECTED } else { TAB_REST };
        let name = if focused || selected {
            1.0
        } else {
            TAB_LABEL_REST
        };
        fade(motion, &self.fill.cast()?, fill)?;
        fade(motion, &self.name.visual.cast()?, name)?;
        if let Some(count) = &self.count {
            let shown = if focused { 1.0 } else { 0.0 };
            fade(motion, &count.visual.cast()?, shown)?;
        }
        self.pill.outline(motion, focused)
    }
}

/// A season's pill standing still, for the player's shelf, which draws its pills again on every change: the pill, its
/// width, and the texts it needs to stay drawn.
pub(in crate::win) fn season_pill(
    gfx: &Graphics,
    layout: &Layout,
    scale: f32,
    tab: &SeasonTab,
    focused: bool,
    selected: bool,
) -> Result<(ContainerVisual, f32, Vec<Drawn>)> {
    let season = SeasonPill::new(gfx, layout, scale, tab)?;
    let Widths { rest, wide } = season.widths;
    let width = if focused { wide } else { rest };
    season.go(None, (0.0, width))?;
    season.look(None, (focused, selected))?;
    let texts = [season.name].into_iter().chain(season.count).collect();
    Ok((season.pill.visual, width, texts))
}

/// B.4 pills: white 10 % at rest, 20 % selected; the label white 60 % at rest.
pub(in crate::win) const TAB_REST: f32 = 0.10;
const TAB_SELECTED: f32 = 0.20;
const TAB_LABEL_REST: f32 = 0.60;
/// B.4 Season tabs: a started season's unwatched share, black 45 %.
const TAB_SHADE: u32 = 0x7300_0000;
