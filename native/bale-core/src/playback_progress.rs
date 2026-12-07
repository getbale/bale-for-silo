//! Pure progress/stop receipt and journal state-transition rules for `PlaybackProgressReporter`.
//!
//! Mirrors the serialized writer and receipt rules in:
//! - `shared/src/commonMain/kotlin/org/siloserver/silo/repository/SequencedPlayback.kt`
//! - `shared/src/commonMain/kotlin/org/siloserver/silo/network/apiv2/PlaybackV2Api.kt`
//! - `androidTvApp/src/androidMain/kotlin/org/siloserver/silo/tv/ui/screens/player/TvPlayerViewModel.kt`
//! - `android-shared/src/androidMain/kotlin/org/siloserver/silo/common/player/PlaybackSessionLifecycle.kt`
//!
//! I/O, journal persistence, save-before-send ordering, HTTP dispatch, mutex/async coordination
//! and logging remain in C#.

use crate::dotnet::dotnet_double_equals;

// TvPlayerViewModel.kt: POSITION_RECORD_INTERVAL_SEC measures content movement, not elapsed wall time.
pub(crate) const POSITION_RECORD_INTERVAL_SECONDS: f64 = 10.0;

// PlaybackSessionLifecycle.kt: PROGRESS_REPORT_INTERVAL_MS sends every 10 wall-clock seconds, even while paused.
pub(crate) const PROGRESS_REPORT_INTERVAL_TICKS: i64 = 10 * 10_000_000;

// SequencedPlayback.kt bounds settled tombstones, never discarding a pending mutation.
pub(crate) const MAX_SETTLED_TOMBSTONES: usize = 8;

// SequencedPlayback.kt: at most three sends, with 250/500ms backoff; recovery gets one.
pub(crate) const LIVE_STOP_ATTEMPTS: i32 = 3;
pub(crate) const REPLAY_STOP_ATTEMPTS: i32 = 1;
pub(crate) const STOP_RETRY_BASE_MS: i32 = 250;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Position {
    pub(crate) position: f64,
    pub(crate) is_paused: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum ProgressOutcome {
    Other = 0,
    Applied = 1,
    Replayed = 2,
    StaleSample = 3,
}

impl ProgressOutcome {
    pub(crate) fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::Applied,
            2 => Self::Replayed,
            3 => Self::StaleSample,
            _ => Self::Other,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum StopOutcome {
    Other = 0,
    Replayed = 1,
    Stopped = 2,
}

impl StopOutcome {
    pub(crate) fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::Replayed,
            2 => Self::Stopped,
            _ => Self::Other,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum StopPlanStatus {
    AlreadyTerminal = 0,
    ReuseExistingStop = 1,
    CreateStop = 2,
    InvalidPosition = 3,
    SequenceExhausted = 4,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct StopPlan {
    pub(crate) status: StopPlanStatus,
    pub(crate) entry_sequence: i64,
    pub(crate) stop_sequence: Option<i64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum StopErrorKind {
    Other = 0,
    HttpRequest = 1,
    Api = 2,
}

impl StopErrorKind {
    pub(crate) fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::HttpRequest,
            2 => Self::Api,
            _ => Self::Other,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum StopErrorAction {
    Rethrow = 0,
    SettleTerminal = 1,
    RetryAfterDelay = 2,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct StopErrorDecision {
    pub(crate) action: StopErrorAction,
    pub(crate) delay_ms: i32,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct ProgressReceiptInput {
    pub(crate) outcome: ProgressOutcome,
    pub(crate) sent_sequence: i64,
    pub(crate) sent_position: f64,
    pub(crate) sent_is_paused: bool,
    pub(crate) entry_sequence: i64,
    pub(crate) accepted_sequence: Option<i64>,
    pub(crate) accepted_position: Option<f64>,
    pub(crate) accepted_is_paused: Option<bool>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct JournalSaveEntry {
    pub same_key_as_new: u8,
    pub is_current_owner: u8,
    pub is_terminal: u8,
}

#[inline]
pub(crate) fn is_valid_position(position: f64) -> bool {
    position.is_finite() && position >= 0.0
}

#[inline]
pub(crate) fn next_sequence(sequence: i64) -> Option<i64> {
    (0..i64::MAX).contains(&sequence).then(|| sequence + 1)
}

#[inline]
pub(crate) fn should_record_position(saved: Option<Position>, position: Position) -> bool {
    match saved {
        None => true,
        Some(saved) => {
            saved.is_paused != position.is_paused
                || (position.position - saved.position).abs() >= POSITION_RECORD_INTERVAL_SECONDS
        }
    }
}

#[inline]
pub(crate) fn should_save_last_position(saved: Option<Position>, position: Position) -> bool {
    match saved {
        None => true,
        Some(saved) => {
            saved.is_paused != position.is_paused
                || !dotnet_double_equals(saved.position, position.position)
        }
    }
}

#[inline]
pub(crate) fn is_report_due(elapsed_ticks: i64) -> bool {
    elapsed_ticks >= PROGRESS_REPORT_INTERVAL_TICKS
}

#[inline]
pub(crate) fn is_active_entry(is_live: bool, is_terminal: bool, has_stop: bool) -> bool {
    is_live && !is_terminal && !has_stop
}

#[inline]
pub(crate) fn is_replayable_entry(
    same_owner: bool,
    is_terminal: bool,
    is_live: bool,
    has_stop: bool,
) -> bool {
    same_owner && !is_terminal && (!is_live || has_stop)
}

pub(crate) fn apply_progress_receipt(input: ProgressReceiptInput) -> Option<i64> {
    if !matches!(
        input.outcome,
        ProgressOutcome::Applied | ProgressOutcome::Replayed | ProgressOutcome::StaleSample
    ) {
        return None;
    }
    let accepted_sequence = input.accepted_sequence?;
    if accepted_sequence < input.sent_sequence {
        return None;
    }
    let accepted_position = input.accepted_position?;
    if !is_valid_position(accepted_position) {
        return None;
    }
    let accepted_is_paused = input.accepted_is_paused?;
    if accepted_sequence == input.sent_sequence
        && (accepted_position != input.sent_position || accepted_is_paused != input.sent_is_paused)
    {
        return None;
    }
    Some(input.entry_sequence.max(accepted_sequence))
}

pub(crate) fn plan_stop(
    is_terminal: bool,
    has_stop: bool,
    entry_sequence: i64,
    position: Option<f64>,
) -> StopPlan {
    if is_terminal {
        return StopPlan {
            status: StopPlanStatus::AlreadyTerminal,
            entry_sequence,
            stop_sequence: None,
        };
    }
    if has_stop {
        return StopPlan {
            status: StopPlanStatus::ReuseExistingStop,
            entry_sequence,
            stop_sequence: None,
        };
    }
    if let Some(pos) = position {
        if !is_valid_position(pos) {
            return StopPlan {
                status: StopPlanStatus::InvalidPosition,
                entry_sequence,
                stop_sequence: None,
            };
        }
        let Some(next) = next_sequence(entry_sequence) else {
            return StopPlan {
                status: StopPlanStatus::SequenceExhausted,
                entry_sequence,
                stop_sequence: None,
            };
        };
        StopPlan {
            status: StopPlanStatus::CreateStop,
            entry_sequence: next,
            stop_sequence: Some(next),
        }
    } else {
        StopPlan {
            status: StopPlanStatus::CreateStop,
            entry_sequence,
            stop_sequence: None,
        }
    }
}

#[inline]
pub(crate) fn validate_stop_receipt(outcome: StopOutcome, stop_id_matches: bool) -> bool {
    // PlaybackV2Api.kt: replayed is the winning stop's receipt, possibly a different stop_id.
    outcome == StopOutcome::Replayed || (outcome == StopOutcome::Stopped && stop_id_matches)
}

#[inline]
pub(crate) fn stop_attempts(is_replay: bool) -> i32 {
    if is_replay {
        REPLAY_STOP_ATTEMPTS
    } else {
        LIVE_STOP_ATTEMPTS
    }
}

#[inline]
pub(crate) fn stop_error_decision(
    kind: StopErrorKind,
    status_code: i32,
    attempt: i32,
    max_attempts: i32,
) -> StopErrorDecision {
    if kind == StopErrorKind::Api && status_code == 404 {
        return StopErrorDecision {
            action: StopErrorAction::SettleTerminal,
            delay_ms: 0,
        };
    }
    if attempt.wrapping_add(1) < max_attempts
        && (kind == StopErrorKind::HttpRequest
            || (kind == StopErrorKind::Api && status_code == 503))
    {
        return StopErrorDecision {
            action: StopErrorAction::RetryAfterDelay,
            delay_ms: STOP_RETRY_BASE_MS.wrapping_mul(attempt.wrapping_add(1)),
        };
    }
    StopErrorDecision {
        action: StopErrorAction::Rethrow,
        delay_ms: 0,
    }
}

pub(crate) fn plan_journal_save(
    existing: &[JournalSaveEntry],
    new_is_current_owner: bool,
    new_is_terminal: bool,
    keep_out: &mut [u8],
) -> usize {
    debug_assert_eq!(existing.len(), keep_out.len());
    for (entry, keep) in existing.iter().zip(keep_out.iter_mut()) {
        *keep = u8::from(entry.same_key_as_new == 0);
    }
    let mut tombstones_kept = usize::from(new_is_current_owner && new_is_terminal);
    for (entry, keep) in existing.iter().zip(keep_out.iter_mut()).rev() {
        if *keep != 0 && entry.is_current_owner != 0 && entry.is_terminal != 0 {
            if tombstones_kept < MAX_SETTLED_TOMBSTONES {
                tombstones_kept += 1;
            } else {
                *keep = 0;
            }
        }
    }
    keep_out.iter().filter(|&&k| k != 0).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_positions_and_sequences() {
        assert!(is_valid_position(0.0));
        assert!(is_valid_position(-0.0));
        assert!(is_valid_position(42.5));
        assert!(!is_valid_position(-0.0001));
        assert!(!is_valid_position(f64::NAN));
        assert!(!is_valid_position(f64::INFINITY));
        assert!(!is_valid_position(f64::NEG_INFINITY));

        assert_eq!(next_sequence(0), Some(1));
        assert_eq!(next_sequence(i64::MAX - 1), Some(i64::MAX));
        assert_eq!(next_sequence(i64::MAX), None);
        assert_eq!(next_sequence(-1), None);
    }

    #[test]
    fn position_recording_measures_content_movement_and_pause_changes() {
        let pos = |p, paused| Position {
            position: p,
            is_paused: paused,
        };
        assert!(should_record_position(None, pos(0.0, false)));
        assert!(!should_record_position(
            Some(pos(10.0, false)),
            pos(19.99, false)
        ));
        assert!(should_record_position(
            Some(pos(10.0, false)),
            pos(20.0, false)
        ));
        assert!(should_record_position(
            Some(pos(10.0, false)),
            pos(0.0, false)
        ));
        assert!(should_record_position(
            Some(pos(10.0, false)),
            pos(10.0, true)
        ));
        assert!(!should_record_position(
            Some(pos(0.0, false)),
            pos(-0.0, false)
        ));
    }

    #[test]
    fn last_position_equality_matches_dotnet_record_semantics() {
        let pos = |p, paused| Position {
            position: p,
            is_paused: paused,
        };
        assert!(should_save_last_position(None, pos(0.0, false)));
        assert!(!should_save_last_position(
            Some(pos(0.0, false)),
            pos(-0.0, false)
        ));
        assert!(should_save_last_position(
            Some(pos(10.0, false)),
            pos(10.0, true)
        ));
        assert!(should_save_last_position(
            Some(pos(10.0, false)),
            pos(10.5, false)
        ));
        assert!(!should_save_last_position(
            Some(pos(f64::NAN, false)),
            pos(f64::NAN, false)
        ));
    }

    #[test]
    fn heartbeat_and_entry_eligibility_rules() {
        assert!(!is_report_due(PROGRESS_REPORT_INTERVAL_TICKS - 1));
        assert!(is_report_due(PROGRESS_REPORT_INTERVAL_TICKS));
        assert!(is_report_due(PROGRESS_REPORT_INTERVAL_TICKS + 1));

        assert!(is_active_entry(true, false, false));
        assert!(!is_active_entry(false, false, false));
        assert!(!is_active_entry(true, true, false));
        assert!(!is_active_entry(true, false, true));

        assert!(is_replayable_entry(true, false, false, false));
        assert!(is_replayable_entry(true, false, true, true));
        assert!(!is_replayable_entry(true, false, true, false));
        assert!(!is_replayable_entry(true, true, false, true));
        assert!(!is_replayable_entry(false, false, false, true));
    }

    #[test]
    fn progress_receipt_rules_advance_sequence_or_reject_inconsistent() {
        let base = ProgressReceiptInput {
            outcome: ProgressOutcome::Applied,
            sent_sequence: 3,
            sent_position: 10.0,
            sent_is_paused: false,
            entry_sequence: 3,
            accepted_sequence: Some(3),
            accepted_position: Some(10.0),
            accepted_is_paused: Some(false),
        };
        assert_eq!(apply_progress_receipt(base), Some(3));

        // Newer accepted sequence may differ in position/pause and advances writer sequence.
        let stale = ProgressReceiptInput {
            outcome: ProgressOutcome::StaleSample,
            accepted_sequence: Some(8),
            accepted_position: Some(40.0),
            accepted_is_paused: Some(true),
            ..base
        };
        assert_eq!(apply_progress_receipt(stale), Some(8));

        // Invalid outcome, missing fields, regressed sequence, mismatched sample at same sequence.
        assert_eq!(
            apply_progress_receipt(ProgressReceiptInput {
                outcome: ProgressOutcome::Other,
                ..base
            }),
            None
        );
        assert_eq!(
            apply_progress_receipt(ProgressReceiptInput {
                accepted_sequence: Some(2),
                ..base
            }),
            None
        );
        assert_eq!(
            apply_progress_receipt(ProgressReceiptInput {
                accepted_position: Some(11.0),
                ..base
            }),
            None
        );
        assert_eq!(
            apply_progress_receipt(ProgressReceiptInput {
                accepted_is_paused: Some(true),
                ..base
            }),
            None
        );
        assert_eq!(
            apply_progress_receipt(ProgressReceiptInput {
                accepted_position: Some(-1.0),
                accepted_sequence: Some(4),
                ..base
            }),
            None
        );
    }

    #[test]
    fn stop_planning_receipts_and_retries() {
        assert_eq!(
            plan_stop(true, false, 5, Some(-1.0)).status,
            StopPlanStatus::AlreadyTerminal
        );
        assert_eq!(
            plan_stop(false, true, 5, Some(-1.0)).status,
            StopPlanStatus::ReuseExistingStop
        );
        assert_eq!(
            plan_stop(false, false, 5, Some(-1.0)).status,
            StopPlanStatus::InvalidPosition
        );
        assert_eq!(
            plan_stop(false, false, i64::MAX, Some(1.0)).status,
            StopPlanStatus::SequenceExhausted
        );
        assert_eq!(
            plan_stop(false, false, 5, Some(12.5)),
            StopPlan {
                status: StopPlanStatus::CreateStop,
                entry_sequence: 6,
                stop_sequence: Some(6),
            }
        );
        assert_eq!(
            plan_stop(false, false, 5, None),
            StopPlan {
                status: StopPlanStatus::CreateStop,
                entry_sequence: 5,
                stop_sequence: None,
            }
        );

        assert!(validate_stop_receipt(StopOutcome::Replayed, false));
        assert!(validate_stop_receipt(StopOutcome::Stopped, true));
        assert!(!validate_stop_receipt(StopOutcome::Stopped, false));
        assert!(!validate_stop_receipt(StopOutcome::Other, true));

        assert_eq!(stop_attempts(false), 3);
        assert_eq!(stop_attempts(true), 1);

        assert_eq!(
            stop_error_decision(StopErrorKind::Api, 404, 0, 1),
            StopErrorDecision {
                action: StopErrorAction::SettleTerminal,
                delay_ms: 0
            }
        );
        assert_eq!(
            stop_error_decision(StopErrorKind::Api, 503, 0, 3),
            StopErrorDecision {
                action: StopErrorAction::RetryAfterDelay,
                delay_ms: 250
            }
        );
        assert_eq!(
            stop_error_decision(StopErrorKind::HttpRequest, 0, 1, 3),
            StopErrorDecision {
                action: StopErrorAction::RetryAfterDelay,
                delay_ms: 500
            }
        );
        assert_eq!(
            stop_error_decision(StopErrorKind::HttpRequest, 0, 2, 3),
            StopErrorDecision {
                action: StopErrorAction::Rethrow,
                delay_ms: 0
            }
        );
        assert_eq!(
            stop_error_decision(StopErrorKind::Api, 500, 0, 3),
            StopErrorDecision {
                action: StopErrorAction::Rethrow,
                delay_ms: 0
            }
        );
    }

    #[test]
    fn journal_save_replaces_key_and_bounds_current_owner_tombstones() {
        let mut entries = Vec::new();
        // 10 settled tombstones for current owner, 1 pending for current owner, 2 settled for another owner.
        for _ in 0..10 {
            entries.push(JournalSaveEntry {
                same_key_as_new: 0,
                is_current_owner: 1,
                is_terminal: 1,
            });
        }
        entries.push(JournalSaveEntry {
            same_key_as_new: 0,
            is_current_owner: 1,
            is_terminal: 0,
        });
        entries.push(JournalSaveEntry {
            same_key_as_new: 0,
            is_current_owner: 0,
            is_terminal: 1,
        });
        entries[5].same_key_as_new = 1;

        let mut keep = vec![0u8; entries.len()];
        let kept = plan_journal_save(&entries, true, true, &mut keep);
        // Existing current-owner tombstones excluding index 5: indices 0,1,2,3,4,6,7,8,9 (9 entries).
        // New entry is also a current-owner tombstone, so 7 existing tombstones survive: 2,3,4,6,7,8,9.
        // Plus pending (10) and other owner (11) = 9 kept.
        assert_eq!(kept, 9);
        assert_eq!(keep, vec![0, 0, 1, 1, 1, 0, 1, 1, 1, 1, 1, 1]);
    }
}
