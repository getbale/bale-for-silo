//! PGS subtitle window range and refresh scheduling rules.
//!
//! Ported from `src/Bale.Core/Playback/PgsSubtitleRange.cs` and the pure timing/scheduling
//! decisions in `src/Bale.Xbox/PlayerPage.PgsSubtitles.cs` (silo-server `subtitle_stream.go`:
//! `windowed=1` positioned extraction with source PTS).

use crate::dotnet::dotnet_max;

pub const LEAD_SECONDS: f64 = 30.0;
pub const DURATION_SECONDS: f64 = 180.0;
pub const REFRESH_SECONDS: f64 = 45.0;
pub const RETRY_DELAY_MS: i64 = 10_000;
pub const MAX_VIDEO_DIMENSION: i64 = 16_384;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PgsRange {
    pub start: f64,
    pub end: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PgsRefreshPlan {
    pub cancel_loading: bool,
    pub clear_loaded: bool,
    pub start_fetch: bool,
    pub fetch_range: PgsRange,
}

pub fn range_at(source_seconds: f64) -> PgsRange {
    let start = dotnet_max(
        0.0,
        if source_seconds.is_finite() {
            source_seconds - LEAD_SECONDS
        } else {
            0.0
        },
    );
    PgsRange {
        start,
        end: start + DURATION_SECONDS,
    }
}

pub fn range_contains(range: PgsRange, source_seconds: f64) -> bool {
    source_seconds >= range.start && source_seconds < range.end
}

pub fn range_needs_refresh(range: PgsRange, source_seconds: f64, duration: Option<f64>) -> bool {
    !range_contains(range, source_seconds)
        || (source_seconds >= range.end - REFRESH_SECONDS
            && !matches!(duration, Some(d) if d > 0.0 && range.end >= d))
}

pub fn plan_refresh(
    source_seconds: f64,
    duration: Option<f64>,
    loaded: Option<PgsRange>,
    loading: Option<PgsRange>,
    now_ms: i64,
    retry_after_ms: i64,
) -> PgsRefreshPlan {
    let mut cancel_loading = false;
    if let Some(loading_range) = loading {
        if range_contains(loading_range, source_seconds) {
            return PgsRefreshPlan {
                cancel_loading: false,
                clear_loaded: false,
                start_fetch: false,
                fetch_range: PgsRange {
                    start: 0.0,
                    end: 0.0,
                },
            };
        }
        // A backward seek can still be covered by the current window but leave an overlapping
        // prefetch's coverage. Retire it before returning below, or it would replace useful cues.
        cancel_loading = true;
    }

    if let Some(loaded_range) = loaded
        && !range_needs_refresh(loaded_range, source_seconds, duration)
    {
        return PgsRefreshPlan {
            cancel_loading,
            clear_loaded: false,
            start_fetch: false,
            fetch_range: PgsRange {
                start: 0.0,
                end: 0.0,
            },
        };
    }

    if now_ms < retry_after_ms {
        return PgsRefreshPlan {
            cancel_loading,
            clear_loaded: false,
            start_fetch: false,
            fetch_range: PgsRange {
                start: 0.0,
                end: 0.0,
            },
        };
    }

    // Outside coverage, remove the old picture immediately, including a seek while paused.
    // Prefetch inside coverage keeps the current window on screen until atomic replacement.
    let clear_loaded = !matches!(loaded, Some(r) if range_contains(r, source_seconds));
    let fetch_range = range_at(source_seconds);
    PgsRefreshPlan {
        cancel_loading,
        clear_loaded,
        start_fetch: true,
        fetch_range,
    }
}

pub fn video_dimension(size: Option<i64>) -> u32 {
    match size {
        Some(v) if v > 0 && v <= MAX_VIDEO_DIMENSION => v as u32,
        _ => 0,
    }
}

pub fn retry_after_ms(now_ms: i64) -> i64 {
    now_ms.wrapping_add(RETRY_DELAY_MS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn range_at_clamps_lead_and_handles_non_finite() {
        assert_eq!(
            range_at(0.0),
            PgsRange {
                start: 0.0,
                end: 180.0
            }
        );
        assert_eq!(
            range_at(20.0),
            PgsRange {
                start: 0.0,
                end: 180.0
            }
        );
        assert_eq!(
            range_at(1500.0),
            PgsRange {
                start: 1470.0,
                end: 1650.0
            }
        );
        assert_eq!(
            range_at(f64::NAN),
            PgsRange {
                start: 0.0,
                end: 180.0
            }
        );
        assert_eq!(
            range_at(f64::INFINITY),
            PgsRange {
                start: 0.0,
                end: 180.0
            }
        );
    }

    #[test]
    fn plan_refresh_cancels_out_of_coverage_prefetch_even_when_loaded_still_covers() {
        let loaded = Some(PgsRange {
            start: 0.0,
            end: 180.0,
        });
        let loading = Some(PgsRange {
            start: 105.0,
            end: 285.0,
        });
        let plan = plan_refresh(50.0, None, loaded, loading, 1000, 0);
        assert!(plan.cancel_loading);
        assert!(!plan.clear_loaded);
        assert!(!plan.start_fetch);
    }

    #[test]
    fn plan_refresh_clears_when_outside_loaded_and_keeps_when_prefetching() {
        let loaded = Some(PgsRange {
            start: 0.0,
            end: 180.0,
        });
        let prefetch = plan_refresh(140.0, None, loaded, None, 1000, 0);
        assert!(!prefetch.cancel_loading);
        assert!(!prefetch.clear_loaded);
        assert!(prefetch.start_fetch);
        assert_eq!(prefetch.fetch_range, range_at(140.0));

        let seek_out = plan_refresh(300.0, None, loaded, None, 1000, 0);
        assert!(!seek_out.cancel_loading);
        assert!(seek_out.clear_loaded);
        assert!(seek_out.start_fetch);
        assert_eq!(seek_out.fetch_range, range_at(300.0));
    }

    #[test]
    fn video_dimension_bounds() {
        assert_eq!(video_dimension(None), 0);
        assert_eq!(video_dimension(Some(0)), 0);
        assert_eq!(video_dimension(Some(-1)), 0);
        assert_eq!(video_dimension(Some(1920)), 1920);
        assert_eq!(video_dimension(Some(16384)), 16384);
        assert_eq!(video_dimension(Some(16385)), 0);
    }
}
