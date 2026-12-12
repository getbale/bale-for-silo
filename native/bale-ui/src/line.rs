//! Parts of one line joined by separators (ui-tokens.md §2.3 rule 8): every " · " has the same gap on both sides,
//! 2 × the advance of a space in the line's font at its size, snapped down to whole pixels (rule 6), measured from a
//! text part's typeset advance end or a box's outer outline to the dot's advance box.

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

/// Lays out parts of advance `widths` from `left`, a dot `dot` wide between each two with `gap` on both its sides;
/// every position snapped down to a whole pixel.
pub fn join(left: f32, widths: &[f32], gap: f32, dot: f32) -> Joined {
    let mut parts = Vec::with_capacity(widths.len());
    let mut dots = Vec::with_capacity(widths.len().saturating_sub(1));
    let mut x = left;
    for (i, width) in widths.iter().enumerate() {
        if i > 0 {
            let at = (x + gap).floor();
            dots.push(at);
            x = at + dot + gap;
        }
        let at = x.floor();
        parts.push(at);
        x = at + width;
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
        // "Thriller" (40.5 advance), a box 22 wide, another 25 wide; dot 4, gap 6.
        let line = join(10.0, &[40.5, 22.0, 25.0], 6.0, 4.0);
        assert_eq!(line.parts, vec![10.0, 66.0, 104.0]);
        assert_eq!(line.dots, vec![56.0, 94.0]);
        // The text's advance ends at 50.5: its gap loses the half pixel to the snap, never gains one.
        assert_eq!(line.dots[0] - (10.0 + 40.5), 5.5);
        assert_eq!(line.parts[1] - (line.dots[0] + 4.0), 6.0);
        assert_eq!(line.dots[1] - (line.parts[1] + 22.0), 6.0);
        assert_eq!(line.parts[2] - (line.dots[1] + 4.0), 6.0);
        assert_eq!(line.width, 104.0 + 25.0 - 10.0);
    }

    #[test]
    fn one_part_has_no_dot_and_none_is_empty() {
        let one = join(5.0, &[30.0], 6.0, 4.0);
        assert!(one.dots.is_empty());
        assert_eq!((one.parts, one.width), (vec![5.0], 30.0));
        assert_eq!(join(5.0, &[], 6.0, 4.0).width, 0.0);
        assert_eq!(joined_width(&[10.0, 10.0], 6.0, 4.0), 36.0);
    }
}
