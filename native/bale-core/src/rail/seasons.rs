//! The continuous episode rail's season window (PM-Series-3, PM-Series-6 / TM-11).
//! The feed supplies season order and counts. Negative counts mean the season hasn't loaded;
//! zero is a successfully loaded, empty season.

use std::ops::Range;

pub const SEASON_LIMIT: usize = 5;

pub fn wanted(count: usize, shown: usize) -> Range<usize> {
    let length = count.min(SEASON_LIMIT);
    let start = shown.saturating_sub(SEASON_LIMIT / 2).min(count - length);
    start..start + length
}

/// Only the contiguous run containing the shown season can be navigated. A late response must
/// never open a shortcut across a season whose episodes are still unknown (FR-11).
pub fn loaded(counts: &[i32], shown: usize) -> Range<usize> {
    let range = wanted(counts.len(), shown);
    if counts.get(shown).is_none_or(|count| *count < 0) {
        return shown..shown;
    }
    let first = (range.start..shown)
        .rev()
        .find(|&season| counts[season] < 0)
        .map_or(range.start, |season| season + 1);
    let end = (shown + 1..range.end)
        .find(|&season| counts[season] < 0)
        .unwrap_or(range.end);
    first..end
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pm_series_6_evicts_beyond_five_and_stops_at_unloaded_boundaries() {
        let counts = [1, 2, -1, 4, 0, 6, 7, 8];
        assert_eq!(wanted(counts.len(), 0), 0..5);
        assert_eq!(loaded(&counts, 3), 3..6);
        assert_eq!(loaded(&counts, 4), 3..7);
        assert_eq!(loaded(&counts, 5), 3..8);
        assert_eq!(loaded(&counts, 7), 3..8);
        assert_eq!(loaded(&counts, 2), 2..2);
        assert_eq!(loaded(&[], 0), 0..0);

        // Holes on both sides, which are read next.
        let counts = [5, -1, 8, 8, -1, -1];
        assert_eq!((wanted(counts.len(), 2), loaded(&counts, 2)), (0..5, 2..4));
        // An empty season is no hole.
        let counts = [3, 3, 3, 0, 3, 3, 3, -1];
        assert_eq!((wanted(counts.len(), 1), loaded(&counts, 1)), (0..5, 0..5));
        assert_eq!((wanted(counts.len(), 5), loaded(&counts, 5)), (3..8, 3..7));
    }
}
