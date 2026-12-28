//! Which card a return to a page's rows lands on, and which seasons a title loads (ui-spec §2.3 rule 7). Nothing here reads
//! a size: a row's place on screen is native/bale-ui's (`rail.rs`).

pub mod focus;
pub mod seasons;

/// .NET's `Math.Clamp` for an `int` whose bounds hold (`lo <= hi`), without panicking when they don't.
pub(crate) fn clamp_i64(value: i64, lo: i64, hi: i64) -> i64 {
    value.max(lo).min(hi)
}
