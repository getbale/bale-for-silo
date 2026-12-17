//! Allocation-free C ABI for playback progress/stop receipt and journal rules.
//! Mirrors `BaleCorePlaybackProgress.cs`.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::slice;

pub use crate::playback_progress::JournalSaveEntry;
use crate::playback_progress::{
    self as progress, Position, ProgressOutcome, ProgressReceiptInput, StopErrorKind, StopOutcome,
};

#[derive(Clone, Copy, Default)]
#[repr(C)]
pub struct ProgressPosition {
    pub position: f64,
    pub is_paused: u8,
    pub has_value: u8,
    pub _pad: [u8; 6],
}

impl From<ProgressPosition> for Option<Position> {
    fn from(value: ProgressPosition) -> Self {
        (value.has_value != 0).then_some(Position {
            position: value.position,
            is_paused: value.is_paused != 0,
        })
    }
}

#[derive(Clone, Copy, Default)]
#[repr(C)]
pub struct NextSequenceResult {
    pub sequence: i64,
    pub ok: u8,
    pub _pad: [u8; 7],
}

impl From<Option<i64>> for NextSequenceResult {
    fn from(value: Option<i64>) -> Self {
        Self {
            sequence: value.unwrap_or(0),
            ok: u8::from(value.is_some()),
            _pad: [0; 7],
        }
    }
}

#[derive(Clone, Copy, Default)]
#[repr(C)]
pub struct ProgressReceiptArgs {
    pub sent_sequence: i64,
    pub sent_position: f64,
    pub entry_sequence: i64,
    pub accepted_sequence: i64,
    pub accepted_position: f64,
    pub outcome: u8,
    pub sent_is_paused: u8,
    pub has_accepted_sequence: u8,
    pub has_accepted_position: u8,
    pub has_accepted_is_paused: u8,
    pub accepted_is_paused: u8,
    pub _pad: [u8; 2],
}

impl From<ProgressReceiptArgs> for ProgressReceiptInput {
    fn from(args: ProgressReceiptArgs) -> Self {
        Self {
            outcome: ProgressOutcome::from_u8(args.outcome),
            sent_sequence: args.sent_sequence,
            sent_position: args.sent_position,
            sent_is_paused: args.sent_is_paused != 0,
            entry_sequence: args.entry_sequence,
            accepted_sequence: (args.has_accepted_sequence != 0).then_some(args.accepted_sequence),
            accepted_position: (args.has_accepted_position != 0).then_some(args.accepted_position),
            accepted_is_paused: (args.has_accepted_is_paused != 0)
                .then_some(args.accepted_is_paused != 0),
        }
    }
}

#[derive(Clone, Copy, Default)]
#[repr(C)]
pub struct StopPlanResult {
    pub entry_sequence: i64,
    pub stop_sequence: i64,
    pub status: u8,
    pub has_stop_sequence: u8,
    pub _pad: [u8; 6],
}

#[derive(Clone, Copy, Default)]
#[repr(C)]
pub struct StopErrorResult {
    pub delay_ms: i32,
    pub action: u8,
    pub _pad: [u8; 3],
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_progress_abi_version() -> u32 {
    1
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_progress_is_valid_position(position: f64) -> u8 {
    catch_unwind(|| u8::from(progress::is_valid_position(position))).unwrap_or(0)
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_progress_next_sequence(sequence: i64) -> NextSequenceResult {
    catch_unwind(|| progress::next_sequence(sequence).into()).unwrap_or_default()
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_progress_should_record_position(
    saved: ProgressPosition,
    position: f64,
    is_paused: u8,
) -> u8 {
    catch_unwind(|| {
        u8::from(progress::should_record_position(
            saved.into(),
            Position {
                position,
                is_paused: is_paused != 0,
            },
        ))
    })
    .unwrap_or(0)
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_progress_should_save_last_position(
    saved: ProgressPosition,
    position: f64,
    is_paused: u8,
) -> u8 {
    catch_unwind(|| {
        u8::from(progress::should_save_last_position(
            saved.into(),
            Position {
                position,
                is_paused: is_paused != 0,
            },
        ))
    })
    .unwrap_or(0)
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_progress_is_report_due(elapsed_ticks: i64) -> u8 {
    catch_unwind(|| u8::from(progress::is_report_due(elapsed_ticks))).unwrap_or(0)
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_progress_is_active_entry(
    is_live: u8,
    is_terminal: u8,
    has_stop: u8,
) -> u8 {
    catch_unwind(|| {
        u8::from(progress::is_active_entry(
            is_live != 0,
            is_terminal != 0,
            has_stop != 0,
        ))
    })
    .unwrap_or(0)
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_progress_is_replayable_entry(
    same_owner: u8,
    is_terminal: u8,
    is_live: u8,
    has_stop: u8,
) -> u8 {
    catch_unwind(|| {
        u8::from(progress::is_replayable_entry(
            same_owner != 0,
            is_terminal != 0,
            is_live != 0,
            has_stop != 0,
        ))
    })
    .unwrap_or(0)
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_progress_apply_progress_receipt(
    args: ProgressReceiptArgs,
) -> NextSequenceResult {
    catch_unwind(|| progress::apply_progress_receipt(args.into()).into()).unwrap_or_default()
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_progress_plan_stop(
    is_terminal: u8,
    has_stop: u8,
    entry_sequence: i64,
    has_position: u8,
    position: f64,
) -> StopPlanResult {
    catch_unwind(|| {
        let plan = progress::plan_stop(
            is_terminal != 0,
            has_stop != 0,
            entry_sequence,
            (has_position != 0).then_some(position),
        );
        StopPlanResult {
            entry_sequence: plan.entry_sequence,
            stop_sequence: plan.stop_sequence.unwrap_or(0),
            status: plan.status as u8,
            has_stop_sequence: u8::from(plan.stop_sequence.is_some()),
            _pad: [0; 6],
        }
    })
    .unwrap_or_default()
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_progress_validate_stop_receipt(outcome: u8, stop_id_matches: u8) -> u8 {
    catch_unwind(|| {
        u8::from(progress::validate_stop_receipt(
            StopOutcome::from_u8(outcome),
            stop_id_matches != 0,
        ))
    })
    .unwrap_or(0)
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_progress_stop_attempts(is_replay: u8) -> i32 {
    catch_unwind(|| progress::stop_attempts(is_replay != 0)).unwrap_or(0)
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_progress_stop_error_decision(
    kind: u8,
    status_code: i32,
    attempt: i32,
    max_attempts: i32,
) -> StopErrorResult {
    catch_unwind(|| {
        let decision = progress::stop_error_decision(
            StopErrorKind::from_u8(kind),
            status_code,
            attempt,
            max_attempts,
        );
        StopErrorResult {
            delay_ms: decision.delay_ms,
            action: decision.action as u8,
            _pad: [0; 3],
        }
    })
    .unwrap_or_default()
}

/// # Safety
/// If `count > 0`, `entries` must be valid for reads of `count` elements and `keep_out` must be
/// valid for writes of `count` elements without overlapping.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_progress_plan_save(
    entries: *const JournalSaveEntry,
    count: usize,
    new_is_current_owner: u8,
    new_is_terminal: u8,
    keep_out: *mut u8,
) -> usize {
    catch_unwind(AssertUnwindSafe(|| {
        if count == 0 || entries.is_null() || keep_out.is_null() {
            return 0;
        }
        // SAFETY: `entries` is non-null and `count` is non-zero (checked above); the caller guarantees `count` elements
        // at `entries` for this call (# Safety).
        let existing = unsafe { slice::from_raw_parts(entries, count) };
        // SAFETY: `keep_out` is non-null and `count` is non-zero (checked above); the caller guarantees `count`
        // elements at `keep_out` for this call (# Safety).
        let out = unsafe { slice::from_raw_parts_mut(keep_out, count) };
        progress::plan_journal_save(
            existing,
            new_is_current_owner != 0,
            new_is_terminal != 0,
            out,
        )
    }))
    .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::{align_of, offset_of, size_of};

    #[test]
    fn layouts_match_csharp() {
        assert_eq!(size_of::<ProgressPosition>(), 16);
        assert_eq!(align_of::<ProgressPosition>(), 8);
        assert_eq!(offset_of!(ProgressPosition, is_paused), 8);
        assert_eq!(offset_of!(ProgressPosition, has_value), 9);

        assert_eq!(size_of::<NextSequenceResult>(), 16);
        assert_eq!(align_of::<NextSequenceResult>(), 8);
        assert_eq!(offset_of!(NextSequenceResult, ok), 8);

        assert_eq!(size_of::<ProgressReceiptArgs>(), 48);
        assert_eq!(align_of::<ProgressReceiptArgs>(), 8);
        assert_eq!(offset_of!(ProgressReceiptArgs, sent_position), 8);
        assert_eq!(offset_of!(ProgressReceiptArgs, entry_sequence), 16);
        assert_eq!(offset_of!(ProgressReceiptArgs, accepted_sequence), 24);
        assert_eq!(offset_of!(ProgressReceiptArgs, accepted_position), 32);
        assert_eq!(offset_of!(ProgressReceiptArgs, outcome), 40);
        assert_eq!(offset_of!(ProgressReceiptArgs, sent_is_paused), 41);
        assert_eq!(offset_of!(ProgressReceiptArgs, has_accepted_sequence), 42);
        assert_eq!(offset_of!(ProgressReceiptArgs, has_accepted_position), 43);
        assert_eq!(offset_of!(ProgressReceiptArgs, has_accepted_is_paused), 44);
        assert_eq!(offset_of!(ProgressReceiptArgs, accepted_is_paused), 45);

        assert_eq!(size_of::<StopPlanResult>(), 24);
        assert_eq!(align_of::<StopPlanResult>(), 8);
        assert_eq!(offset_of!(StopPlanResult, stop_sequence), 8);
        assert_eq!(offset_of!(StopPlanResult, status), 16);
        assert_eq!(offset_of!(StopPlanResult, has_stop_sequence), 17);

        assert_eq!(size_of::<StopErrorResult>(), 8);
        assert_eq!(align_of::<StopErrorResult>(), 4);
        assert_eq!(offset_of!(StopErrorResult, action), 4);

        assert_eq!(size_of::<JournalSaveEntry>(), 3);
        assert_eq!(align_of::<JournalSaveEntry>(), 1);
        assert_eq!(offset_of!(JournalSaveEntry, is_current_owner), 1);
        assert_eq!(offset_of!(JournalSaveEntry, is_terminal), 2);
    }

    #[test]
    fn plan_save_abi_handles_null_and_delegates() {
        assert_eq!(
            // SAFETY: test: null pointers with count 0 are allowed by the function's contract.
            unsafe {
                bale_core_progress_plan_save(std::ptr::null(), 0, 1, 1, std::ptr::null_mut())
            },
            0
        );
        let raw = [JournalSaveEntry {
            same_key_as_new: 0,
            is_current_owner: 1,
            is_terminal: 1,
        }; 10];
        let mut out_abi = [0u8; 10];
        let mut out_core = [0u8; 10];
        // SAFETY: test: `raw` and `out_abi` are 10-element arrays, matching the count passed, and do not overlap.
        let kept_abi = unsafe {
            bale_core_progress_plan_save(raw.as_ptr(), raw.len(), 1, 1, out_abi.as_mut_ptr())
        };
        let kept_core = progress::plan_journal_save(&raw, true, true, &mut out_core);
        assert_eq!(kept_abi, kept_core);
        assert_eq!(out_abi, out_core);
    }
}
