//! Parts of one line joined by separators (ui-tokens.md §2.3 rule 8): every " · " has the same gap on both sides,
//! 2 × the advance of a space in the line's font at its size, snapped down to whole pixels (rule 6), measured from a
//! text part's typeset advance end (taken to the next whole pixel, where its drawn box ends) or a box's outer outline to
//! the dot's advance box.

/// The gap on each side of a dot, from the advance of one space (U+0020) in the line's font and size, in pixels.
pub fn separator_gap(space_advance: f32) -> f32 {
    (2.0 * space_advance).floor()
}

/// Where a line's parts and dots go.
#[derive(Clone, Debug, PartialEq)]
pub struct Joined {
    /// Each part's left edge.
    pub parts: Vec<f32>,
    /// Each dot's left edge: one between every two parts.
    pub dots: Vec<f32>,
    /// From the first part's left edge to the last one's end.
    pub width: f32,
}

/// Lays out parts of advance `widths` from `left`, a dot `dot` wide between each two with `gap` on both its sides.
/// Every part and dot ends on the whole pixel after its advance (where its drawn box ends: text is drawn on whole
/// pixels, a box is whole already), and the gap is measured from there, so a gap after text, a dot or a box is the
/// same `gap`. `left` is snapped down.
pub fn join(left: f32, widths: &[f32], gap: f32, dot: f32) -> Joined {
    let mut parts = Vec::with_capacity(widths.len());
    let mut dots = Vec::with_capacity(widths.len().saturating_sub(1));
    let mut x = left.floor();
    for (i, width) in widths.iter().enumerate() {
        if i > 0 {
            let at = x + gap;
            dots.push(at);
            x = at + dot.ceil() + gap;
        }
        parts.push(x);
        x += width.ceil();
    }
    Joined {
        parts,
        dots,
        width: x - left,
    }
}

/// The width parts of `widths` take when joined (`join`'s width from 0).
pub fn joined_width(widths: &[f32], gap: f32, dot: f32) -> f32 {
    join(0.0, widths, gap, dot).width
}

/// Whether text laid out untrimmed (`width` its advance, `lines` its line count) is cut by its box: then it ends in an
/// ellipsis; text that fits never gets one (a caption, the hero's lines).
pub fn is_cut(width: f32, lines: u32, max_width: f32, max_lines: u32) -> bool {
    lines > max_lines || width > max_width
}

/// The room a line's first part (the details line's credit) has when the parts after it (`rest`) always show whole
/// (ui-pages.md B.1 "Details line", owner decision 27): all of `first` when the line fits in `max`, else what is left
/// after the rest and the first part's dot. None when there is no room for the first part at all.
pub fn first_gives_way(first: f32, rest: &[f32], gap: f32, dot: f32, max: f32) -> Option<f32> {
    if rest.is_empty() {
        return Some(first.min(max));
    }
    let room = max - joined_width(rest, gap, dot) - 2.0 * gap - dot.ceil();
    if first.ceil() <= room {
        Some(first)
    } else if room > 0.0 {
        Some(room.floor())
    } else {
        None
    }
}

/// `text` cut to fit `room` with an ellipsis at its end: the longest start of it (trailing spaces and commas dropped)
/// whose text plus "…" `measure`s no wider than `room`; empty when not even the ellipsis fits. The cut's own advance
/// then places what follows it, so the gap after a cut part is the line's gap like any other.
pub fn cut<E>(
    text: &str,
    room: f32,
    mut measure: impl FnMut(&str) -> Result<f32, E>,
) -> Result<String, E> {
    let ends: Vec<usize> = text.char_indices().map(|(i, _)| i).skip(1).collect();
    let with = |end: usize| format!("{}…", text[..end].trim_end_matches([' ', ',']));
    // Binary search the most characters that fit.
    let (mut low, mut high) = (0usize, ends.len());
    while low < high {
        let mid = (low + high).div_ceil(2);
        if measure(&with(ends[mid - 1]))?.ceil() <= room {
            low = mid;
        } else {
            high = mid - 1;
        }
    }
    if low == 0 {
        return Ok(if measure("…")?.ceil() <= room {
            "…".to_owned()
        } else {
            String::new()
        });
    }
    Ok(with(ends[low - 1]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_gap_is_two_spaces_snapped_down() {
        assert_eq!(separator_gap(3.3), 6.0);
        assert_eq!(separator_gap(3.6), 7.0);
        assert_eq!(separator_gap(0.0), 0.0);
    }

    #[test]
    fn a_dot_has_the_same_gap_on_both_sides_text_or_box() {
        // "Thriller" (40.5 advance), a box 22 wide, another 25 wide; dot 4.3, gap 6.
        let line = join(10.0, &[40.5, 22.0, 25.0], 6.0, 4.3);
        assert_eq!(line.parts, vec![10.0, 68.0, 107.0]);
        assert_eq!(line.dots, vec![57.0, 96.0]);
        // Gaps from each drawn box's end (text and dots end on the next whole pixel): all the same.
        assert_eq!(line.dots[0] - (10.0 + 41.0), 6.0);
        assert_eq!(line.parts[1] - (line.dots[0] + 5.0), 6.0);
        assert_eq!(line.dots[1] - (line.parts[1] + 22.0), 6.0);
        assert_eq!(line.parts[2] - (line.dots[1] + 5.0), 6.0);
        assert_eq!(line.width, 107.0 + 25.0 - 10.0);
    }

    #[test]
    fn two_score_boxes_after_text_keep_every_gap_even() {
        // Text, then two rating boxes, as the hero's metadata line; fractional advances for the text and the dot.
        let (gap, dot) = (13.0, 6.4);
        let widths = [123.7, 40.0, 52.0];
        let line = join(108.3, &widths, gap, dot);
        let ends = |i: usize| line.parts[i] + widths[i].ceil();
        let mut gaps = Vec::new();
        for (i, &at) in line.dots.iter().enumerate() {
            gaps.push(at - ends(i));
            gaps.push(line.parts[i + 1] - (at + dot.ceil()));
        }
        assert_eq!(gaps, vec![gap; 4]);
        assert!(
            line.parts
                .iter()
                .chain(&line.dots)
                .all(|x| x.fract() == 0.0)
        );
    }

    #[test]
    fn a_long_caption_is_cut_and_a_short_one_is_not() {
        // "The Snail and the Whale" on a 92.5 epx poster at 1080p: one line, about 230 px against 185.
        assert!(is_cut(230.0, 1, 185.0, 1));
        assert!(!is_cut(120.0, 1, 185.0, 1));
        assert!(!is_cut(185.0, 1, 185.0, 1));
        // A synopsis that needs a third line is cut even when each line fits its width.
        assert!(is_cut(500.0, 3, 540.0, 2));
    }

    #[test]
    fn one_part_has_no_dot_and_none_is_empty() {
        let one = join(5.0, &[30.0], 6.0, 4.0);
        assert!(one.dots.is_empty());
        assert_eq!((one.parts, one.width), (vec![5.0], 30.0));
        assert_eq!(join(5.0, &[], 6.0, 4.0).width, 0.0);
        assert_eq!(joined_width(&[10.0, 10.0], 6.0, 4.0), 36.0);
    }

    #[test]
    fn a_long_credit_gives_way_and_the_playback_parts_stay_whole() {
        // "Starring …" 610 wide, then "English 5.1" 92, "Subtitles English" 140, "4K" 20, on a 540 line; gap 6, dot 4.3.
        let (gap, dot) = (6.0, 4.3);
        let rest = [92.0, 140.0, 20.0];
        let room = first_gives_way(610.0, &rest, gap, dot, 540.0).unwrap();
        // The playback parts and their dots take 92 + 140 + 20 + 2 × (6 + 5 + 6) = 286, the credit's dot 17 more.
        assert_eq!(room, 540.0 - 286.0 - 17.0);
        let line = join(0.0, &[room, 92.0, 140.0, 20.0], gap, dot);
        assert_eq!(line.width, 540.0);
        // A credit that fits keeps its width; with no room left it goes.
        assert_eq!(first_gives_way(100.5, &rest, gap, dot, 540.0), Some(100.5));
        assert_eq!(first_gives_way(610.0, &rest, gap, dot, 300.0), None);
        assert_eq!(first_gives_way(610.0, &[], gap, dot, 540.0), Some(540.0));
    }

    #[test]
    fn the_gap_after_a_cut_credit_is_the_normal_gap() {
        // Every character 7.5 wide; a credit cut to the room first_gives_way leaves, then three playback parts.
        let measure = |text: &str| Ok::<f32, ()>(text.chars().count() as f32 * 7.5);
        let (gap, dot) = (17.0, 4.3);
        let credit = "Starring Damson Idris, Isaiah John, Another Name";
        let rest = [92.0, 140.0, 20.0];
        let room = first_gives_way(measure(credit).unwrap(), &rest, gap, dot, 450.0).unwrap();
        let shown = cut(credit, room, measure).unwrap();
        assert!(shown.ends_with('…') && !shown.ends_with(" …") && !shown.ends_with(",…"));
        let width = measure(&shown).unwrap();
        assert!(width <= room);
        let line = join(0.0, &[width, 92.0, 140.0, 20.0], gap, dot);
        // From the cut credit's drawn end to its dot: the same gap as between the playback parts.
        assert_eq!(line.dots[0] - width.ceil(), gap);
        assert_eq!(line.dots[1] - (line.parts[1] + 92.0), gap);
        assert!(line.width <= 450.0);
        // Nothing fits: no text; only the ellipsis fits: the ellipsis.
        assert_eq!(cut(credit, 5.0, measure).unwrap(), "");
        assert_eq!(cut(credit, 8.0, measure).unwrap(), "…");
    }
}
