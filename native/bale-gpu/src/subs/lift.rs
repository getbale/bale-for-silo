//! Keeps subtitles clear of the player's controls. While the controls are up, what stands in the
//! part of the picture they cover rises above them. Everything else stays where the file put it: a
//! line at the top of the picture, or a sign over the thing it translates.

use std::time::Duration;

/// What the player's controls cover, in the panel's own units (before the composition scale).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cover {
    /// How far the controls reach up from the bottom edge.
    pub reach: f32,
    /// How far what they cover rises: their reach, less the margin a line keeps below it anyway.
    pub rise: f32,
}

impl Cover {
    pub fn is_valid(&self) -> bool {
        [self.reach, self.rise]
            .iter()
            .all(|value| value.is_finite() && *value >= 0.0)
    }

    /// In frame pixels, `share` (0..=1) of the way up.
    pub fn scaled(&self, scale: f32, share: f32) -> Raised {
        Raised {
            reach: self.reach * scale,
            rise: self.rise * scale,
            share,
        }
    }
}

/// The controls coming up or going away: where the rise stands between 0 (at rest) and 1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Motion {
    from: f32,
    to: f32,
    time: Duration,
}

impl Motion {
    /// From `share`, where the last one stands, to 1 (`up`) or 0 in `time`.
    pub fn start(share: f32, up: bool, time: Duration) -> Self {
        Motion {
            from: share,
            to: if up { 1.0 } else { 0.0 },
            time,
        }
    }

    /// At its end at once: nothing is on screen to be seen moving.
    pub fn end(&mut self) {
        self.time = Duration::ZERO;
    }

    /// Where it ends: 1 (clear of the controls) or 0.
    pub fn target(&self) -> f32 {
        self.to
    }

    fn is_over(&self, elapsed: Duration) -> bool {
        elapsed >= self.time
    }

    /// Fast at first, then settling.
    pub fn share(&self, elapsed: Duration) -> f32 {
        if self.is_over(elapsed) {
            return self.to;
        }
        let left = 1.0 - elapsed.as_secs_f32() / self.time.as_secs_f32();
        self.to + (self.from - self.to) * left.powi(3)
    }
}

/// One frame's rise, in its pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Raised {
    reach: f32,
    rise: f32,
    share: f32,
}

/// Pieces closer than this share of the height belong together: the lines of one cue.
const NEAR: f32 = 0.05;
/// What makes room for a risen line keeps this share of the height between them.
const APART: f32 = 0.015;
/// Taller than this share of the height, a piece is a backdrop: it stays, and holds nothing together.
const BACKDROP: f32 = 0.5;

impl Raised {
    pub fn is_at_rest(&self) -> bool {
        self.share <= 0.0 || self.rise <= 0.0
    }

    /// How far each of `pieces` moves in a frame `height` high, in whole pixels: 0, or less than 0 for
    /// up. A piece is the top and bottom edge of something drawn; the order does not matter.
    pub fn offsets(&self, pieces: &[(f32, f32)], height: f32) -> Vec<f32> {
        let mut offsets = vec![0.0; pieces.len()];
        if self.is_at_rest() {
            return offsets;
        }
        let mut order: Vec<usize> = (0..pieces.len())
            .filter(|&i| pieces[i].1 - pieces[i].0 <= height * BACKDROP)
            .collect();
        order.sort_by(|&a, &b| pieces[b].1.total_cmp(&pieces[a].1));
        // The block below the one at hand: its top edge at rest, and how far it moves.
        let mut below: Option<(f32, f32)> = None;
        let mut rest = &order[..];
        while let Some(&lowest) = rest.first() {
            // Pieces that overlap from top to bottom are one block.
            let (mut top, bottom) = pieces[lowest];
            let mut count = 1;
            while let Some(&next) = rest.get(count).filter(|&&next| pieces[next].1 > top) {
                top = top.min(pieces[next].0);
                count += 1;
            }
            let covered = if bottom > height - self.reach {
                -self.rise
            } else {
                0.0
            };
            let pushed = below.map_or(0.0, |(edge, moved)| {
                let gap = edge - bottom;
                let keep = if gap < height * NEAR {
                    gap
                } else {
                    height * APART
                };
                moved + gap - keep
            });
            // Up only, and never out of the picture.
            let moved = covered.min(pushed).min(0.0).max(-top.max(0.0));
            for &piece in &rest[..count] {
                offsets[piece] = (moved * self.share).round();
            }
            below = Some((top, moved));
            rest = &rest[count..];
        }
        offsets
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The player's controls over a 1080 line picture, all the way up.
    const HEIGHT: f32 = 1080.0;
    const COVER: Cover = Cover {
        reach: 216.0,
        rise: 190.0,
    };

    fn offsets(pieces: &[(f32, f32)]) -> Vec<f32> {
        COVER.scaled(2.0, 1.0).offsets(pieces, HEIGHT)
    }

    #[test]
    fn a_line_behind_the_controls_rises_and_one_at_the_top_stays() {
        let pieces = [(975.0, 1025.0), (20.0, 70.0), (520.0, 570.0)];
        assert_eq!(offsets(&pieces), [-380.0, 0.0, 0.0]);
    }

    #[test]
    fn everything_the_controls_cover_keeps_its_order() {
        // Two corners at the edge, the dialogue above them.
        let pieces = [(1020.0, 1070.0), (975.0, 1015.0), (1020.0, 1070.0)];
        assert_eq!(offsets(&pieces), [-380.0; 3]);
    }

    #[test]
    fn the_lines_of_a_tall_cue_stay_together() {
        // Large text: the controls end at 648, between the first line and the second.
        let pieces = [
            (590.0, 640.0),
            (680.0, 730.0),
            (770.0, 820.0),
            (860.0, 910.0),
            (950.0, 1000.0),
        ];
        assert_eq!(offsets(&pieces), [-380.0; 5]);
    }

    #[test]
    fn a_sign_makes_room_for_a_risen_line() {
        // The line rises to 595; the sign over its new place ends 16 above it.
        assert_eq!(offsets(&[(975.0, 1025.0), (560.0, 620.0)]), [-380.0, -41.0]);
        // One that is clear of it stays.
        assert_eq!(offsets(&[(975.0, 1025.0), (500.0, 570.0)])[1], 0.0);
    }

    #[test]
    fn nothing_leaves_the_picture() {
        // One block from the middle of the picture down to its edge: it rises as far as it can.
        let pieces = [(300.0, 700.0), (650.0, 1050.0)];
        assert_eq!(offsets(&pieces), [-300.0; 2]);
        // Partly above the picture as the file placed it: left alone.
        assert_eq!(offsets(&[(-40.0, 480.0), (470.0, 1000.0)]), [0.0; 2]);
    }

    #[test]
    fn a_backdrop_stays_and_does_not_hold_the_line_down() {
        let pieces = [(0.0, 1080.0), (975.0, 1025.0)];
        assert_eq!(offsets(&pieces), [0.0, -380.0]);
    }

    #[test]
    fn at_rest_nothing_moves() {
        let pieces = [(975.0, 1025.0)];
        let at_rest = COVER.scaled(2.0, 0.0);
        assert!(at_rest.is_at_rest());
        assert_eq!(at_rest.offsets(&pieces, HEIGHT), [0.0]);
        assert!(Cover::default().scaled(2.0, 1.0).is_at_rest());
        assert!(offsets(&[]).is_empty());
    }

    #[test]
    fn halfway_up_is_half_the_rise() {
        let half = COVER.scaled(2.0, 0.5);
        assert_eq!(half.offsets(&[(975.0, 1025.0)], HEIGHT), [-190.0]);
    }

    #[test]
    fn the_rise_starts_fast_and_ends_on_time() {
        let time = Duration::from_millis(160);
        let up = Motion::start(0.0, true, time);
        assert_eq!(up.share(Duration::ZERO), 0.0);
        assert!(up.share(time / 2) > 0.8);
        assert!(!up.is_over(time / 2));
        assert_eq!(up.share(time), 1.0);
        assert!(up.is_over(time));
        // The controls go away while the lines still rise: back from where they are.
        let down = Motion::start(up.share(time / 2), false, time);
        assert_eq!(down.share(Duration::ZERO), up.share(time / 2));
        assert_eq!(down.share(time), 0.0);
    }

    #[test]
    fn with_nothing_on_screen_the_rise_is_over_at_once() {
        let mut up = Motion::start(0.0, true, Duration::from_millis(160));
        up.end();
        assert!(up.is_over(Duration::ZERO));
        assert_eq!(up.share(Duration::ZERO), 1.0);
        assert_eq!(Motion::default().share(Duration::ZERO), 0.0);
    }

    #[test]
    fn a_cover_needs_real_sizes() {
        assert!(COVER.is_valid());
        assert!(Cover::default().is_valid());
        for bad in [-1.0, f32::NAN, f32::INFINITY] {
            assert!(
                !Cover {
                    reach: bad,
                    ..COVER
                }
                .is_valid()
            );
            assert!(!Cover { rise: bad, ..COVER }.is_valid());
        }
    }
}
