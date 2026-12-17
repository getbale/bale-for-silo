//! The handle ABI for the per-mount start budget (`start_budget.rs`). The page updates it on every UI
//! tick, so it takes the clock and a bit set and returns a byte, no JSON. The handle owns a `Mutex`; a
//! panic is caught and the call does nothing (an update reports no expiry).

use std::sync::Mutex;

use crate::abi_meters::{NONE, create, destroy, with};
use crate::start_budget::{Facts, StartBudget};

/// A budget of `budget_ms` (the default, [`crate::start_budget::BUDGET_MS`], unless a debug override
/// asks for less) for a mount that begins at `now`.
#[unsafe(no_mangle)]
pub extern "C" fn bale_core_start_budget_create(
    budget_ms: i64,
    now: i64,
) -> *mut Mutex<StartBudget> {
    create(StartBudget::new(budget_ms, now))
}

/// # Safety
/// A handle from `bale_core_start_budget_create`, released once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_start_budget_destroy(handle: *mut Mutex<StartBudget>) {
    // SAFETY: the caller passes a handle from the matching create call and releases it exactly once (# Safety above);
    // destroy() ignores null.
    unsafe { destroy(handle) }
}

/// Records the facts (bits as [`Facts::from_bits`]) at `now`: 1 on the update that runs the budget
/// out, else 0.
///
/// # Safety
/// A live handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_start_budget_update(
    handle: *mut Mutex<StartBudget>,
    now: i64,
    bits: u32,
) -> u8 {
    // SAFETY: `handle` is null or a live handle from the matching create call, per this function's # Safety contract;
    // with() turns null into the fallback and locks the handle's Mutex.
    unsafe {
        with(handle, 0, |budget| {
            u8::from(budget.update(now, Facts::from_bits(bits)))
        })
    }
}

/// What is left of the budget at `now`, or `i64::MIN` for a null handle.
///
/// # Safety
/// A live handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_start_budget_remaining(
    handle: *mut Mutex<StartBudget>,
    now: i64,
) -> i64 {
    // SAFETY: `handle` is null or a live handle from the matching create call, per this function's # Safety contract;
    // with() turns null into the fallback and locks the handle's Mutex.
    unsafe { with(handle, NONE, |budget| budget.remaining_ms(now)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_handle_runs_out_once() {
        let handle = bale_core_start_budget_create(1_000, 0);
        // SAFETY: test: every handle comes from the matching create call above and is destroyed once at the end;
        // pointer arguments point to locals that outlive each call.
        unsafe {
            assert_eq!(bale_core_start_budget_update(handle, 999, 0), 0);
            assert_eq!(bale_core_start_budget_remaining(handle, 999), 1);
            assert_eq!(bale_core_start_budget_update(handle, 1_000, 0), 1);
            assert_eq!(bale_core_start_budget_update(handle, 2_000, 0), 0);
            bale_core_start_budget_destroy(handle);
            assert_eq!(bale_core_start_budget_update(std::ptr::null_mut(), 0, 0), 0);
            assert_eq!(
                bale_core_start_budget_remaining(std::ptr::null_mut(), 0),
                NONE
            );
        }
    }
}
