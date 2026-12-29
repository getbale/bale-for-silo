//! What a debug build's `display-match` has the display switched to.

use bale_core::display::requires_hdr10;
use bale_core::playback_plan::{EffectiveRecipe, PlaybackPlan, PlaybackSource};

use crate::player_stats::plan_frame_rate;

/// What the display is to be switched to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DisplayWish {
    pub hdr10: bool,
    /// None: the plan doesn't say.
    pub frame_rate: Option<f64>,
    pub width: Option<i64>,
    pub height: Option<i64>,
}

impl DisplayWish {
    pub fn of(plan: &PlaybackPlan) -> Self {
        let is_original = (plan.delivery.as_deref())
            .is_some_and(|delivery| delivery.eq_ignore_ascii_case("original_http"));
        let made = plan.effective_recipe.as_ref().filter(|_| !is_original);
        let source = plan.source.as_ref();
        let of_made = |read: fn(&EffectiveRecipe) -> Option<i64>| made.and_then(read);
        let of_source = |read: fn(&PlaybackSource) -> Option<i64>| source.and_then(read);
        Self {
            hdr10: requires_hdr10(plan),
            frame_rate: plan_frame_rate(plan).filter(|rate| rate.is_finite()),
            width: of_made(|made| made.width).or_else(|| of_source(|source| source.width)),
            height: of_made(|made| made.height).or_else(|| of_source(|source| source.height)),
        }
    }
}
