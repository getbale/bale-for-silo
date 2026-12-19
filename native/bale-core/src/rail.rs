//! Rail model (ui-spec §2.3 rule 7, docs/rust-port.md "Rail model"): the slot grid of TV card rails, which cards a
//! rail loads, and the §6.7 focus-memory store. Nothing here reads a size
//! back from a UI toolkit: every position comes from the slot layout and the item count.
//!
//! Ported from `src/Bale.Core/Browse` (`RailSlotLayout`, `ArtworkWindow`, `FocusMemory`, `BrowseFocus`); the C#
//! originals are the differential tests' reference.

pub mod artwork;
pub mod focus;
pub mod layout;
pub mod seasons;

pub use artwork::ArtworkWindow;
pub use focus::{FocusMemory, FocusMemoryItem, FocusPosition, Id, ReturnPosition, ReturnTarget};
pub use layout::SlotLayout;

/// .NET's `Math.Max` for doubles: NaN wins, unlike `f64::max`.
pub(crate) fn net_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a > b {
        a
    } else if b > a {
        b
    } else if a == 0.0 && a.is_sign_negative() {
        // Equal values: .NET returns +0 for (+0, -0) in either order.
        b
    } else {
        a
    }
}

/// .NET's `Math.Clamp` for an `int` whose bounds hold (`lo <= hi`), without panicking when they don't.
pub(crate) fn clamp_i64(value: i64, lo: i64, hi: i64) -> i64 {
    value.max(lo).min(hi)
}
