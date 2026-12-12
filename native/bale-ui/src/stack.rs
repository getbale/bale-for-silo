//! Rails swap in place (ui-pages.md B.1 "Rails swap in place", decisions #24, PROVISIONAL owner 12-12), for the
//! landings and Detail alike: the info box stays and exactly one rail shows, its top on the first-row line. Every
//! other rail rests one step away, faded out: those above one step up, those below one step down, so a move to the
//! next rail slides the current one up (or down) and out while the next slides into the same place. A rest depends
//! on the focused rail alone, so a move started before the last one ended only retargets (FR-6/FR-7: fast repeats
//! land on the right rail, no half-states).

/// Where a rail rests, from the first-row line, and how opaque it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rest {
    pub y: f32,
    pub opacity: f32,
}

/// `row`'s rest while `focused` has focus. `step`: how far a rail travels out, its own height and the gap after it.
/// `held`: a rail that stays in place and shown although it isn't focused (Detail: the rail above a large block, which
/// leaves with the page as it scrolls).
pub fn rest(row: usize, focused: usize, step: f32, held: Option<usize>) -> Rest {
    if row == focused || held == Some(row) {
        return Rest {
            y: 0.0,
            opacity: 1.0,
        };
    }
    Rest {
        y: if row < focused { -step } else { step },
        opacity: 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_rail_shows_on_the_first_row_line_and_the_others_wait_one_step_away() {
        assert_eq!(
            rest(2, 2, 200.0, None),
            Rest {
                y: 0.0,
                opacity: 1.0
            }
        );
        assert_eq!(
            rest(1, 2, 200.0, None),
            Rest {
                y: -200.0,
                opacity: 0.0
            }
        );
        assert_eq!(
            rest(0, 2, 180.0, None),
            Rest {
                y: -180.0,
                opacity: 0.0
            }
        );
        assert_eq!(
            rest(3, 2, 200.0, None),
            Rest {
                y: 200.0,
                opacity: 0.0
            }
        );
    }

    #[test]
    fn down_swaps_the_current_rail_up_and_out_and_the_next_into_its_place() {
        // Before: rail 0 shown, rail 1 waits below. After Down: rail 0 above and out, rail 1 in its place.
        assert_eq!(rest(1, 0, 200.0, None).y, 200.0);
        assert_eq!(
            rest(0, 1, 200.0, None),
            Rest {
                y: -200.0,
                opacity: 0.0
            }
        );
        assert_eq!(
            rest(1, 1, 200.0, None),
            Rest {
                y: 0.0,
                opacity: 1.0
            }
        );
    }

    #[test]
    fn fast_repeats_end_where_one_jump_ends() {
        // Each rest depends on the focused rail alone: 0 → 1 → 2 → 3 retargets to exactly the rests of 3.
        for row in 0..5 {
            let mut last = rest(row, 0, 200.0, None);
            for focused in 1..=3 {
                last = rest(row, focused, 200.0, None);
            }
            assert_eq!(last, rest(row, 3, 200.0, None));
        }
    }

    #[test]
    fn a_held_rail_stays_shown_in_place() {
        assert_eq!(
            rest(1, 2, 200.0, Some(1)),
            Rest {
                y: 0.0,
                opacity: 1.0
            }
        );
        assert_eq!(rest(0, 2, 200.0, Some(1)).opacity, 0.0);
    }
}
