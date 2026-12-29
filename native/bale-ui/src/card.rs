//! What a media card shows besides its picture and caption, and where its badges go: Silo's card overlays as the host
//! resolved them (ui-tokens.md §2.3 rule 5). Plain Rust: the backend measures each badge's text and draws what this
//! says.

use crate::layout::Layout;

/// A focused caption that doesn't fit scrolls: after [`CAPTION_START_DELAY`] it moves left at [`CAPTION_SPEED`]
/// until its end shows, rests [`CAPTION_END_REST`], then moves on until the copy [`CAPTION_GAP`] behind it is where
/// it started, and repeats.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CaptionScroll {
    /// How far the title's end is past the caption's box, in pixels.
    pub overflow: f32,
    /// Where the second copy starts: the title's width and the gap, in pixels.
    pub repeat: f32,
    /// Seconds into a turn: the end shows, then the rest is over.
    pub at_end: f32,
    pub after_rest: f32,
    /// Seconds of one turn.
    pub duration: f32,
}

/// Epx per second.
pub const CAPTION_SPEED: f32 = 30.0;
/// Epx between the title and its copy.
pub const CAPTION_GAP: f32 = 16.0;
/// Seconds.
pub const CAPTION_START_DELAY: f32 = 1.0;
pub const CAPTION_END_REST: f32 = 1.0;

/// How a title `title` pixels wide scrolls in a caption box `viewport` pixels wide at `scale` pixels per epx; `None`
/// when it fits.
pub fn caption_scroll(title: f32, viewport: f32, scale: f32) -> Option<CaptionScroll> {
    if !title.is_finite()
        || !viewport.is_finite()
        || viewport <= 0.0
        || scale <= 0.0
        || title <= viewport
    {
        return None;
    }
    let speed = CAPTION_SPEED * scale;
    let overflow = title - viewport;
    let repeat = title + CAPTION_GAP * scale;
    let at_end = overflow / speed;
    Some(CaptionScroll {
        overflow,
        repeat,
        at_end,
        after_rest: at_end + CAPTION_END_REST,
        duration: repeat / speed + CAPTION_END_REST,
    })
}

/// Where a line of text `drawn` wide goes when it is centred on a photo `side` wide, and its room to scroll in: from
/// there to the end of the text's box, `room` wide and centred on the photo too.
pub fn centred_line(side: f32, room: f32, drawn: f32) -> (f32, f32) {
    let left = ((side - drawn) / 2.0).round();
    (left, ((side + room) / 2.0).round() - left)
}

/// A mark in a circle on a card: on a wide one of the title page (ui-components.md B.4, decision 47), and on a poster of
/// a title to request (ui-pages.md B.2 item 5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    /// A watched episode: the posters' green check, in the top-right corner.
    Watched,
    /// The viewer's request for the title is under way: a clock, in the place of [`Self::Watched`].
    Requested,
    /// A trailer: the play sign, in the middle.
    Play,
}

impl Mark {
    /// On a card `width` x `height`: its circle's left, top and side, and its icon's side, in epx.
    pub fn place(self, layout: &Layout, (width, height): (f32, f32)) -> ([f32; 3], f32) {
        match self {
            Self::Watched | Self::Requested => {
                let side = layout.watch_badge;
                let left = width - layout.gap_m - side;
                ([left, layout.gap_m, side], layout.body.size)
            }
            Self::Play => {
                let side = layout.play_sign;
                let at = |length: f32| (length - side) / 2.0;
                ([at(width), at(height), side], layout.play_sign_icon)
            }
        }
    }
}

/// Where a badge sits on a card (the server's overlay positions).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BadgePosition {
    TopLeft,
    BottomLeft,
    BottomRight,
    LeftEdge,
    RightEdge,
}

/// One badge, resolved by the host: final text (already uppercased if the style says so) and colours (0xAARRGGBB).
#[derive(Clone, Debug, PartialEq)]
pub struct Badge {
    pub position: BadgePosition,
    pub text: String,
    pub fill: u32,
    pub ink: u32,
    pub edge: u32,
}

/// The badges' sizes on this card kind, in epx, as the host measured them from the overlay preferences
/// (bale-core's card_overlay.rs).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BadgeStyle {
    /// The Band preset: one row of marks on a scrim at the top and one at the bottom.
    pub band: bool,
    /// Edge badges touch the card's side (every preset but Minimal and Band).
    pub flush_edges: bool,
    pub font_size: f32,
    pub weight: u16,
    /// Extra space after each character, in epx.
    pub tracking: f32,
    pub height: f32,
    pub pad_x: f32,
    pub pad_y: f32,
    pub border: f32,
    pub radius: f32,
    pub gap: f32,
    pub inset: f32,
    /// Room kept free at the top right for the watch-status corner.
    pub status_reserve: f32,
    /// The overlay's scale (card width ÷ 185): a band separator's width.
    pub scale: f32,
}

/// What a card shows over and under its art.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Face {
    pub title: String,
    /// Watched share, 0 to 1.
    pub progress: Option<f32>,
    /// The watch-status corner: a check when played.
    pub watched: bool,
    /// The watch-status corner of a series with episodes left (not played).
    pub episodes_left: Option<u32>,
    /// In place of the watch-status corner.
    pub mark: Option<Mark>,
    pub badges: Vec<Badge>,
}

impl Face {
    /// The share its progress bar shows; a watched episode has no bar, also when a position is saved.
    pub fn bar(&self) -> Option<f32> {
        self.progress.filter(|_| self.mark != Some(Mark::Watched))
    }
}

/// Where the badges of a card go, in epx from the art's top left. `None`: no room left for that badge.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Placement {
    /// Each badge's left, top and width, in the order given.
    pub badges: Vec<Option<(f32, f32, f32)>>,
    /// Band separators: left and top, each `style.scale` wide and `style.font_size` tall.
    pub separators: Vec<(f32, f32)>,
    /// Band scrims: top and height, the full card width; `true` when it darkens towards the top.
    pub scrims: Vec<(f32, f32, bool)>,
}

/// The widest a badge at `position` may be on a card `width` wide.
pub fn badge_limit(style: &BadgeStyle, width: f32, position: BadgePosition) -> f32 {
    let inset = style.inset;
    let top_right = inset + style.status_reserve;
    match position {
        BadgePosition::LeftEdge | BadgePosition::RightEdge => width * 0.6,
        BadgePosition::TopLeft => width - inset - top_right,
        BadgePosition::BottomLeft | BadgePosition::BottomRight => width - 2.0 * inset,
    }
    .max(0.0)
}

/// Places badges of the given positions and widths (each at most its [`badge_limit`]) on a `width` x `height` card.
pub fn place_badges(
    style: &BadgeStyle,
    (width, height): (f32, f32),
    badges: &[(BadgePosition, f32)],
) -> Placement {
    let mut placed = Placement {
        badges: vec![None; badges.len()],
        ..Placement::default()
    };
    let of = |position| -> Vec<usize> {
        (0..badges.len())
            .filter(|&i| badges[i].0 == position)
            .collect()
    };
    let (top, left, right) = (
        of(BadgePosition::TopLeft),
        of(BadgePosition::BottomLeft),
        of(BadgePosition::BottomRight),
    );
    let inset = style.inset;
    let line = style.height;
    if style.band {
        let top_right = inset + style.status_reserve;
        band(
            style,
            badges,
            &top,
            width - inset - top_right,
            inset,
            false,
            &mut placed,
            width,
            line,
        );
        let bottom: Vec<_> = left.iter().chain(&right).copied().collect();
        let y = height - inset - line;
        band(
            style,
            badges,
            &bottom,
            width - 2.0 * inset,
            y,
            true,
            &mut placed,
            width,
            line,
        );
    } else {
        let mut y = inset;
        for &i in &top {
            placed.badges[i] = Some((inset, y, badges[i].1));
            y += line + style.gap;
        }
        // Bottom: matching levels share a line when both fit, from the bottom up.
        let levels = left.len().max(right.len());
        let mut lines: Vec<Vec<(usize, bool)>> = Vec::new();
        for level in 0..levels {
            let start = (level + left.len() >= levels).then(|| left[level + left.len() - levels]);
            let end = (level + right.len() >= levels).then(|| right[level + right.len() - levels]);
            match (start, end) {
                (Some(s), Some(e)) if badges[s].1 + badges[e].1 + inset <= width - 2.0 * inset => {
                    lines.push(vec![(s, false), (e, true)]);
                }
                _ => {
                    lines.extend(start.map(|s| vec![(s, false)]));
                    lines.extend(end.map(|e| vec![(e, true)]));
                }
            }
        }
        let count = lines.len() as f32;
        let first = height - inset - count * line - (count - 1.0).max(0.0) * style.gap;
        for (index, items) in lines.into_iter().enumerate() {
            let y = first + index as f32 * (line + style.gap);
            for (i, at_end) in items {
                let x = if at_end {
                    width - inset - badges[i].1
                } else {
                    inset
                };
                placed.badges[i] = Some((x, y, badges[i].1));
            }
        }
    }
    for (position, at_left) in [
        (BadgePosition::LeftEdge, true),
        (BadgePosition::RightEdge, false),
    ] {
        let rail = of(position);
        let flush = style.flush_edges && !style.band;
        let margin = if flush { 0.0 } else { inset };
        let count = rail.len() as f32;
        let total = count * line + (count - 1.0).max(0.0) * style.gap;
        let mut y = (height - total) / 2.0;
        for &i in &rail {
            let x = if at_left {
                margin
            } else {
                width - margin - badges[i].1
            };
            placed.badges[i] = Some((x, y, badges[i].1));
            y += line + style.gap;
        }
    }
    placed
}

/// One band of marks with separators between them, left-aligned at the top or centred at the bottom, on its scrim.
#[allow(clippy::too_many_arguments)]
fn band(
    style: &BadgeStyle,
    badges: &[(BadgePosition, f32)],
    items: &[usize],
    available: f32,
    y: f32,
    centred: bool,
    placed: &mut Placement,
    width: f32,
    line: f32,
) {
    let separator = 2.0 * style.gap + style.scale;
    let mut shown = Vec::new();
    let mut occupied = 0.0;
    for &i in items {
        let extra = badges[i].1 + if shown.is_empty() { 0.0 } else { separator };
        if !shown.is_empty() && occupied + extra > available {
            break;
        }
        shown.push(i);
        occupied += extra;
    }
    if shown.is_empty() {
        return;
    }
    let inset = style.inset;
    let mut x = if centred {
        (width - occupied) / 2.0
    } else {
        inset
    };
    for (n, &i) in shown.iter().enumerate() {
        if n > 0 {
            let separator_x = x + style.gap;
            placed
                .separators
                .push((separator_x, y + (line - style.font_size) / 2.0));
            x += separator;
        }
        placed.badges[i] = Some((x, y, badges[i].1));
        x += badges[i].1;
    }
    // The scrim reaches three insets past the marks, away from the edge.
    let reach = line + 4.0 * inset;
    if centred {
        placed.scrims.push((y + line + inset - reach, reach, false));
    } else {
        placed.scrims.push((0.0, reach, true));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::XBOX;
    use BadgePosition::*;

    /// Decision 47, on the episode rail's 201 x 113 epx card.
    #[test]
    fn a_wide_cards_mark_has_its_place_and_size_from_the_tokens() {
        let layout = Layout::new(XBOX);
        let card = (layout.wide.width, layout.wide.height);
        // 20 across, one gap M (16) from the top and the right, the check at the body size.
        assert_eq!(
            Mark::Watched.place(&layout, card),
            ([165.0, 16.0, 20.0], 12.0)
        );
        // A requested title's on a poster, 92.5 wide.
        let poster = (layout.poster.width, layout.poster.height);
        assert_eq!(
            Mark::Requested.place(&layout, poster),
            ([56.5, 16.0, 20.0], 12.0)
        );
        // 30 across in the middle, the triangle 14.
        assert_eq!(Mark::Play.place(&layout, card), ([85.5, 41.5, 30.0], 14.0));
    }

    #[test]
    fn a_watched_episode_has_no_progress_bar_even_with_a_saved_position() {
        let face = |mark| Face {
            progress: Some(0.4),
            watched: true,
            mark,
            ..Face::default()
        };
        assert_eq!(face(Some(Mark::Watched)).bar(), None);
        // The progress rows on Home and the libraries keep theirs, and so does a trailer.
        assert_eq!(face(None).bar(), Some(0.4));
        assert_eq!(face(Some(Mark::Play)).bar(), Some(0.4));
    }

    #[test]
    fn a_cut_centred_name_scrolls_from_its_own_left_to_the_end_of_the_texts_width() {
        // The photo is 184 px wide, its text's box 185: a name cut at 181 px starts 2 px in.
        let (left, room) = centred_line(184.0, 185.0, 181.0);
        assert_eq!((left, left + room), (2.0, 185.0));
        // At the end of the scroll the name's end is the box's end.
        let scroll = caption_scroll(300.0, room, 2.0).unwrap();
        assert_eq!(left + 300.0 - scroll.overflow, 185.0);
        assert_eq!(centred_line(184.0, 185.0, 60.0).0, 62.0);
    }

    // The server default on Bale's poster (ui-tokens §2.3 rule 5): Classic.
    const CLASSIC: BadgeStyle = BadgeStyle {
        band: false,
        flush_edges: true,
        font_size: 5.0,
        weight: 600,
        tracking: 0.125,
        height: 8.0,
        pad_x: 4.0,
        pad_y: 1.0,
        border: 0.5,
        radius: 4.0,
        gap: 2.0,
        inset: 4.0,
        status_reserve: 10.0,
        scale: 0.5,
    };
    const CARD: (f32, f32) = (92.5, 138.5);

    #[test]
    fn limits_keep_the_status_corner_free() {
        assert_eq!(badge_limit(&CLASSIC, 92.5, TopLeft), 74.5);
        assert_eq!(badge_limit(&CLASSIC, 92.5, BottomLeft), 84.5);
        assert!((badge_limit(&CLASSIC, 92.5, LeftEdge) - 55.5).abs() < 1e-4);
    }

    #[test]
    fn top_badges_stack_down_from_the_corner() {
        let placed = place_badges(&CLASSIC, CARD, &[(TopLeft, 20.0), (TopLeft, 30.0)]);
        assert_eq!(
            placed.badges,
            [Some((4.0, 4.0, 20.0)), Some((4.0, 14.0, 30.0))]
        );
    }

    #[test]
    fn bottom_corners_share_a_line_when_they_fit() {
        let placed = place_badges(&CLASSIC, CARD, &[(BottomLeft, 20.0), (BottomRight, 30.0)]);
        assert_eq!(
            placed.badges,
            [Some((4.0, 126.5, 20.0)), Some((58.5, 126.5, 30.0))]
        );
        // Too wide together: the right one goes under the left one.
        let placed = place_badges(&CLASSIC, CARD, &[(BottomLeft, 50.0), (BottomRight, 40.0)]);
        assert_eq!(
            placed.badges,
            [Some((4.0, 116.5, 50.0)), Some((48.5, 126.5, 40.0))]
        );
    }

    #[test]
    fn edge_badges_are_centred_and_flush() {
        let placed = place_badges(&CLASSIC, CARD, &[(RightEdge, 20.0)]);
        assert_eq!(placed.badges, [Some((72.5, 65.25, 20.0))]);
        let minimal = BadgeStyle {
            flush_edges: false,
            ..CLASSIC
        };
        let placed = place_badges(&minimal, CARD, &[(LeftEdge, 20.0)]);
        assert_eq!(placed.badges, [Some((4.0, 65.25, 20.0))]);
    }

    #[test]
    fn a_band_drops_what_does_not_fit_and_separates_the_rest() {
        let band = BadgeStyle {
            band: true,
            ..CLASSIC
        };
        let placed = place_badges(
            &band,
            CARD,
            &[(TopLeft, 30.0), (TopLeft, 30.0), (TopLeft, 30.0)],
        );
        assert_eq!(placed.badges[0], Some((4.0, 4.0, 30.0)));
        assert_eq!(placed.badges[1], Some((38.5, 4.0, 30.0)));
        assert_eq!(placed.badges[2], None);
        assert_eq!(placed.separators, [(36.0, 5.5)]);
        assert_eq!(placed.scrims, [(0.0, 24.0, true)]);
        let placed = place_badges(&band, CARD, &[(BottomRight, 20.0)]);
        assert_eq!(placed.badges, [Some((36.25, 126.5, 20.0))]);
    }

    #[test]
    fn a_caption_that_fits_stays_put() {
        assert_eq!(caption_scroll(100.0, 100.0, 2.0), None);
        assert_eq!(caption_scroll(50.0, 0.0, 2.0), None);
    }

    #[test]
    fn a_long_caption_scrolls_as_the_xaml_card() {
        // 2 px per epx: 60 px a second, a 32 px gap.
        let scroll = caption_scroll(300.0, 180.0, 2.0).unwrap();
        assert_eq!(scroll.overflow, 120.0);
        assert_eq!(scroll.repeat, 332.0);
        assert!((scroll.at_end - 2.0).abs() < 1e-6);
        assert!((scroll.after_rest - 3.0).abs() < 1e-6);
        assert!((scroll.duration - (332.0 / 60.0 + 1.0)).abs() < 1e-6);
    }
}
