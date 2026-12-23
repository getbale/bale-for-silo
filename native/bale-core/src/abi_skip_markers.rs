//! The handle ABI for intro/recap/credits skip markers (`skip_markers.rs`).
//!
//! `MarkerTimeline` is immutable after creation (`*mut MarkerTimeline`, null treated as empty).
//! `IntroSkipPrompt` and `PlaybackSkipMarkers` own a `Mutex` behind a handle (`SafeHandle` in C#),
//! taking an explicit clock (`now_ms`) and writing fixed-layout `#[repr(C)]` tick results, no JSON.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Mutex;

use crate::abi_meters::{create, destroy, with};
use crate::catalog::Page;
use crate::skip_markers::{
    IntroPromptPill, IntroSkipMode, IntroSkipPrompt, MarkerKind, MarkerRange, MarkerTimeline,
    PlaybackSkipMarkers, PromptActivity, SkipMarkerSeek, SkipPillState, ends_playback,
};

static EMPTY_TIMELINE: MarkerTimeline = MarkerTimeline::empty();

/// One segment passed to `bale_core_marker_timeline_create`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct MarkerSegmentArg {
    pub kind: u8,
    pub _pad: [u8; 7],
    pub start: f64,
    pub end: f64,
}

/// Fixed-layout tick result for `bale_core_intro_prompt_update`.
#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct IntroPromptTickResult {
    pub has_seek: u8,
    pub has_pill: u8,
    pub pill_kind: u8,
    pub pill_running: u8,
    pub pill_run: i32,
    pub seek_target: f64,
    pub pill_remaining_ms: i64,
    pub pill_total_ms: i64,
}

/// Fixed-layout tick result for `bale_core_skip_markers_update` and `bale_core_skip_markers_select`.
#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct SkipMarkersTickResult {
    pub has_seek: u8,
    pub seek_kind: u8,
    pub seek_automatic: u8,
    pub has_pill: u8,
    pub pill_kind: u8,
    pub pill_timed: u8,
    pub pill_takes_focus: u8,
    pub _pad: u8,
    pub pill_run: i32,
    pub _pad2: u32,
    pub seek_target: f64,
    pub pill_progress: f64,
}

const FLAG_AUTO_SKIP_CREDITS: u32 = 1 << 0;
const FLAG_PRESENTED: u32 = 1 << 1;
const FLAG_LOADING: u32 = 1 << 2;

unsafe fn slice_utf16<'a>(ptr: *const u16, len: usize, present: u8) -> Option<&'a [u16]> {
    if present == 0 {
        return None;
    }
    if len == 0 || ptr.is_null() {
        return Some(&[]);
    }
    // SAFETY: `ptr` is non-null and `len` is non-zero (checked above); the caller guarantees `len` elements at `ptr`
    // for this call (# Safety).
    Some(unsafe { std::slice::from_raw_parts(ptr, len) })
}

fn opt_range(present: u8, start: f64, end: f64) -> Option<MarkerRange> {
    (present != 0).then_some(MarkerRange::new(start, end))
}

unsafe fn timeline_ref<'a>(handle: *const MarkerTimeline) -> &'a MarkerTimeline {
    if handle.is_null() {
        &EMPTY_TIMELINE
    } else {
        // SAFETY: non-null (checked above), and the caller of this unsafe fn guarantees a live timeline that is not
        // freed while the reference is used.
        unsafe { &*handle }
    }
}

fn pack_intro_result(seek: Option<f64>, pill: Option<IntroPromptPill>) -> IntroPromptTickResult {
    let mut out = IntroPromptTickResult::default();
    if let Some(target) = seek {
        out.has_seek = 1;
        out.seek_target = target;
    }
    if let Some(p) = pill {
        out.has_pill = 1;
        out.pill_kind = p.kind as u8;
        out.pill_running = u8::from(p.running);
        out.pill_run = p.run;
        out.pill_remaining_ms = p.remaining_ms;
        out.pill_total_ms = p.total_ms;
    }
    out
}

fn pack_skip_result(
    seek: Option<SkipMarkerSeek>,
    pill: Option<SkipPillState>,
) -> SkipMarkersTickResult {
    let mut out = SkipMarkersTickResult::default();
    if let Some(s) = seek {
        out.has_seek = 1;
        out.seek_kind = s.kind as u8;
        out.seek_automatic = u8::from(s.automatic);
        out.seek_target = s.target;
    }
    if let Some(p) = pill {
        out.has_pill = 1;
        out.pill_kind = p.kind as u8;
        out.pill_timed = u8::from(p.timed);
        out.pill_takes_focus = u8::from(p.takes_focus);
        out.pill_run = p.run;
        out.pill_progress = p.progress;
    }
    out
}

// --- MarkerTimeline ---

/// Resolves a `MarkerTimeline` from optional segments or singular marker fields.
///
/// # Safety
/// If `has_segments != 0` and `segments_len > 0`, `segments` must point to `segments_len` valid
/// `MarkerSegmentArg` values.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn bale_core_marker_timeline_create(
    has_segments: u8,
    segments: *const MarkerSegmentArg,
    segments_len: usize,
    has_intro: u8,
    intro_start: f64,
    intro_end: f64,
    has_credits: u8,
    credits_start: f64,
    credits_end: f64,
    has_recap: u8,
    recap_start: f64,
    recap_end: f64,
    has_preview: u8,
    preview_start: f64,
    preview_end: f64,
) -> *mut MarkerTimeline {
    catch_unwind(AssertUnwindSafe(|| {
        let seg_vec: Option<Vec<(MarkerKind, f64, f64)>> = if has_segments != 0 {
            let slice = if segments_len == 0 || segments.is_null() {
                &[]
            } else {
                // SAFETY: `segments` is non-null and `segments_len` is non-zero (checked above); the caller guarantees
                // `segments_len` elements at `segments` for this call (# Safety).
                unsafe { std::slice::from_raw_parts(segments, segments_len) }
            };
            Some(
                slice
                    .iter()
                    .filter_map(|s| MarkerKind::from_u8(s.kind).map(|k| (k, s.start, s.end)))
                    .collect(),
            )
        } else {
            None
        };
        let timeline = MarkerTimeline::resolve(
            seg_vec.as_deref(),
            opt_range(has_intro, intro_start, intro_end),
            opt_range(has_credits, credits_start, credits_end),
            opt_range(has_recap, recap_start, recap_end),
            opt_range(has_preview, preview_start, preview_end),
        );
        Box::into_raw(Box::new(timeline))
    }))
    .unwrap_or(std::ptr::null_mut())
}

/// The markers that the call `playback.markers` read, out of its page. To be released with
/// [`bale_core_marker_timeline_destroy`]; the page stays. Null, which is an empty timeline, for any other page.
///
/// # Safety
/// A non-null `page` must be open and stay open until this returns.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_page_markers(page: *const Page) -> *mut MarkerTimeline {
    // SAFETY: a non-null page is open by the ABI contract.
    match unsafe { page.as_ref() } {
        Some(Page::Markers(markers)) => Box::into_raw(Box::new(markers.clone())),
        _ => std::ptr::null_mut(),
    }
}

/// # Safety
/// A handle from `bale_core_marker_timeline_create` or [`bale_core_page_markers`], released once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_marker_timeline_destroy(handle: *mut MarkerTimeline) {
    if !handle.is_null() {
        // SAFETY: non-null (checked above) and the caller passes a handle from the matching create call, released
        // exactly once, so the Box is still owned here.
        let _ = catch_unwind(AssertUnwindSafe(|| unsafe {
            drop(Box::from_raw(handle));
        }));
    }
}

/// # Safety
/// Null or a live `MarkerTimeline` handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_marker_timeline_is_empty(handle: *const MarkerTimeline) -> u8 {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the caller passes `handle` null or a live timeline from bale_core_marker_timeline_create (# Safety);
        // timeline_ref() maps null to the empty timeline.
        u8::from(unsafe { timeline_ref(handle) }.is_empty())
    }))
    .unwrap_or(1)
}

/// # Safety
/// Null or a live `MarkerTimeline` handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_marker_timeline_count(
    handle: *const MarkerTimeline,
    kind: u8,
) -> usize {
    catch_unwind(AssertUnwindSafe(|| {
        let Some(kind) = MarkerKind::from_u8(kind) else {
            return 0;
        };
        // SAFETY: the caller passes `handle` null or a live timeline from bale_core_marker_timeline_create (# Safety);
        // timeline_ref() maps null to the empty timeline.
        unsafe { timeline_ref(handle) }.count(kind)
    }))
    .unwrap_or(0)
}

/// Copies up to `capacity` ranges of `kind` into `out` and returns the number written.
///
/// # Safety
/// Null or a live `MarkerTimeline` handle; `out` must be valid for `capacity` elements if `capacity > 0`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_marker_timeline_ranges(
    handle: *const MarkerTimeline,
    kind: u8,
    out: *mut MarkerRange,
    capacity: usize,
) -> usize {
    catch_unwind(AssertUnwindSafe(|| {
        let Some(kind) = MarkerKind::from_u8(kind) else {
            return 0;
        };
        if out.is_null() || capacity == 0 {
            return 0;
        }
        // SAFETY: the caller passes `handle` null or a live timeline from bale_core_marker_timeline_create (# Safety);
        // timeline_ref() maps null to the empty timeline.
        let ranges = unsafe { timeline_ref(handle) }.ranges(kind);
        let n = ranges.len().min(capacity);
        // SAFETY: `out` is non-null (checked above) with room for `capacity` ranges (the caller's contract), and n <=
        // capacity; the source is the timeline's own Vec, so they cannot overlap.
        unsafe { std::ptr::copy_nonoverlapping(ranges.as_ptr(), out, n) };
        n
    }))
    .unwrap_or(0)
}

/// # Safety
/// Null or a live `MarkerTimeline` handle; `out` must be valid if non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_marker_timeline_active(
    handle: *const MarkerTimeline,
    kind: u8,
    position: f64,
    out: *mut MarkerRange,
) -> u8 {
    catch_unwind(AssertUnwindSafe(|| {
        let Some(kind) = MarkerKind::from_u8(kind) else {
            return 0;
        };
        // SAFETY: the caller passes `handle` null or a live timeline from bale_core_marker_timeline_create (# Safety);
        // timeline_ref() maps null to the empty timeline.
        let Some(range) = unsafe { timeline_ref(handle) }.active(kind, position) else {
            return 0;
        };
        if !out.is_null() {
            // SAFETY: `out` was checked non-null just above; the caller guarantees it is writable (# Safety).
            unsafe { *out = range };
        }
        1
    }))
    .unwrap_or(0)
}

/// # Safety
/// Null or a live `MarkerTimeline` handle; `out` must be valid if non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_marker_timeline_occurrence_at(
    handle: *const MarkerTimeline,
    kind: u8,
    position: f64,
    out: *mut MarkerRange,
) -> u8 {
    catch_unwind(AssertUnwindSafe(|| {
        let Some(kind) = MarkerKind::from_u8(kind) else {
            return 0;
        };
        // SAFETY: the caller passes `handle` null or a live timeline from bale_core_marker_timeline_create (# Safety);
        // timeline_ref() maps null to the empty timeline.
        let Some(range) = unsafe { timeline_ref(handle) }.occurrence_at(kind, position) else {
            return 0;
        };
        if !out.is_null() {
            // SAFETY: `out` was checked non-null just above; the caller guarantees it is writable (# Safety).
            unsafe { *out = range };
        }
        1
    }))
    .unwrap_or(0)
}

/// # Safety
/// Null or a live `MarkerTimeline` handle; `out` must be valid if non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_marker_timeline_final_credits_start(
    handle: *const MarkerTimeline,
    out: *mut f64,
) -> u8 {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the caller passes `handle` null or a live timeline from bale_core_marker_timeline_create (# Safety);
        // timeline_ref() maps null to the empty timeline.
        let Some(start) = unsafe { timeline_ref(handle) }.final_credits_start() else {
            return 0;
        };
        if !out.is_null() {
            // SAFETY: `out` was checked non-null just above; the caller guarantees it is writable (# Safety).
            unsafe { *out = start };
        }
        1
    }))
    .unwrap_or(0)
}

// --- IntroSkipPrompt ---

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_intro_prompt_create(
    prompt_ms: i64,
    pause_grace_ms: i64,
) -> *mut Mutex<IntroSkipPrompt> {
    create(IntroSkipPrompt::new(prompt_ms, pause_grace_ms))
}

/// # Safety
/// A handle from `bale_core_intro_prompt_create`, released once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_intro_prompt_destroy(handle: *mut Mutex<IntroSkipPrompt>) {
    // SAFETY: the caller passes a handle from the matching create call and releases it exactly once (# Safety above);
    // destroy() ignores null.
    unsafe { destroy(handle) }
}

/// # Safety
/// A live handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_intro_prompt_reset(handle: *mut Mutex<IntroSkipPrompt>) {
    // SAFETY: `handle` is null or a live handle from the matching create call, per this function's # Safety contract;
    // with() turns null into the fallback and locks the handle's Mutex.
    unsafe { with(handle, (), IntroSkipPrompt::reset) }
}

/// # Safety
/// A live handle; `key_ptr` valid for `key_len` u16s if `has_key != 0 && key_len > 0`; `out` valid if non-null.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn bale_core_intro_prompt_update(
    handle: *mut Mutex<IntroSkipPrompt>,
    position: f64,
    has_intro: u8,
    intro_start: f64,
    intro_end: f64,
    key_ptr: *const u16,
    key_len: usize,
    has_key: u8,
    mode: u8,
    activity: u8,
    now_ms: i64,
    out: *mut IntroPromptTickResult,
) {
    // SAFETY: `handle` is null or a live handle from the matching create call, per this function's # Safety contract;
    // with() turns null into the fallback and locks the handle's Mutex.
    let result = unsafe {
        with(handle, IntroPromptTickResult::default(), |prompt| {
            let intro = opt_range(has_intro, intro_start, intro_end);
            let key = slice_utf16(key_ptr, key_len, has_key);
            let seek = prompt.update(
                position,
                intro,
                key,
                IntroSkipMode::from_u8(mode),
                PromptActivity::from_u8(activity),
                now_ms,
            );
            pack_intro_result(seek, prompt.pill())
        })
    };
    if !out.is_null() {
        // SAFETY: `out` was checked non-null just above; the caller guarantees it is writable (# Safety).
        unsafe { *out = result };
    }
}

/// # Safety
/// A live handle; `out_target` valid if non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_intro_prompt_select(
    handle: *mut Mutex<IntroSkipPrompt>,
    out_target: *mut f64,
) -> u8 {
    // SAFETY: `handle` is null or a live handle from the matching create call, per this function's # Safety contract;
    // with() turns null into the fallback and locks the handle's Mutex.
    unsafe {
        with(handle, 0, |prompt| match prompt.select() {
            Some(target) => {
                if !out_target.is_null() {
                    *out_target = target;
                }
                1
            }
            None => 0,
        })
    }
}

/// # Safety
/// A live handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_intro_prompt_dismiss(handle: *mut Mutex<IntroSkipPrompt>) -> u8 {
    // SAFETY: `handle` is null or a live handle from the matching create call, per this function's # Safety contract;
    // with() turns null into the fallback and locks the handle's Mutex.
    unsafe { with(handle, 0, |prompt| u8::from(prompt.dismiss())) }
}

// --- PlaybackSkipMarkers ---

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_skip_markers_create(
    prompt_ms: i64,
    pause_grace_ms: i64,
) -> *mut Mutex<PlaybackSkipMarkers> {
    create(PlaybackSkipMarkers::new(prompt_ms, pause_grace_ms))
}

/// # Safety
/// A handle from `bale_core_skip_markers_create`, released once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_skip_markers_destroy(handle: *mut Mutex<PlaybackSkipMarkers>) {
    // SAFETY: the caller passes a handle from the matching create call and releases it exactly once (# Safety above);
    // destroy() ignores null.
    unsafe { destroy(handle) }
}

/// # Safety
/// A live handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_skip_markers_reset(handle: *mut Mutex<PlaybackSkipMarkers>) {
    // SAFETY: `handle` is null or a live handle from the matching create call, per this function's # Safety contract;
    // with() turns null into the fallback and locks the handle's Mutex.
    unsafe { with(handle, (), PlaybackSkipMarkers::reset) }
}

/// # Safety
/// A live handle; `timeline` null or a live `MarkerTimeline` handle; `file_key_ptr` valid for
/// `file_key_len` u16s if `has_file_key != 0 && file_key_len > 0`; `out` valid if non-null.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn bale_core_skip_markers_update(
    handle: *mut Mutex<PlaybackSkipMarkers>,
    timeline: *const MarkerTimeline,
    position: f64,
    file_key_ptr: *const u16,
    file_key_len: usize,
    has_file_key: u8,
    mode: u8,
    activity: u8,
    flags: u32,
    now_ms: i64,
    out: *mut SkipMarkersTickResult,
) {
    // SAFETY: `handle` is null or a live handle from the matching create call, per this function's # Safety contract;
    // with() turns null into the fallback and locks the handle's Mutex.
    let result = unsafe {
        with(handle, SkipMarkersTickResult::default(), |skips| {
            let markers = timeline_ref(timeline);
            let file_key = slice_utf16(file_key_ptr, file_key_len, has_file_key);
            let seek = skips.update(
                markers,
                position,
                file_key,
                IntroSkipMode::from_u8(mode),
                (flags & FLAG_AUTO_SKIP_CREDITS) != 0,
                PromptActivity::from_u8(activity),
                (flags & FLAG_PRESENTED) != 0,
                (flags & FLAG_LOADING) != 0,
                now_ms,
            );
            pack_skip_result(seek, skips.pill())
        })
    };
    if !out.is_null() {
        // SAFETY: `out` was checked non-null just above; the caller guarantees it is writable (# Safety).
        unsafe { *out = result };
    }
}

/// # Safety
/// A live handle; `timeline` null or a live `MarkerTimeline` handle; `file_key_ptr` valid for
/// `file_key_len` u16s if `has_file_key != 0 && file_key_len > 0`; `out` valid if non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_skip_markers_select(
    handle: *mut Mutex<PlaybackSkipMarkers>,
    timeline: *const MarkerTimeline,
    position: f64,
    file_key_ptr: *const u16,
    file_key_len: usize,
    has_file_key: u8,
    out: *mut SkipMarkersTickResult,
) {
    // SAFETY: `handle` is null or a live handle from the matching create call, per this function's # Safety contract;
    // with() turns null into the fallback and locks the handle's Mutex.
    let result = unsafe {
        with(handle, SkipMarkersTickResult::default(), |skips| {
            let markers = timeline_ref(timeline);
            let file_key = slice_utf16(file_key_ptr, file_key_len, has_file_key);
            let seek = skips.select(markers, position, file_key);
            pack_skip_result(seek, skips.pill())
        })
    };
    if !out.is_null() {
        // SAFETY: `out` was checked non-null just above; the caller guarantees it is writable (# Safety).
        unsafe { *out = result };
    }
}

/// # Safety
/// A live handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_skip_markers_dismiss(
    handle: *mut Mutex<PlaybackSkipMarkers>,
) -> u8 {
    // SAFETY: `handle` is null or a live handle from the matching create call, per this function's # Safety contract;
    // with() turns null into the fallback and locks the handle's Mutex.
    unsafe { with(handle, 0, |skips| u8::from(skips.dismiss())) }
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_skip_markers_ends_playback(
    target: f64,
    has_duration: u8,
    duration: f64,
) -> u8 {
    u8::from(ends_playback(
        target,
        (has_duration != 0).then_some(duration),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_gives_its_markers_as_often_as_asked() {
        let intro = MarkerRange::new(1.0, 9.5);
        let page = Page::Markers(MarkerTimeline::resolve(None, Some(intro), None, None, None));
        // SAFETY: test: the pages outlive each call, and every handle is destroyed once.
        unsafe {
            let (first, second) = (bale_core_page_markers(&page), bale_core_page_markers(&page));
            bale_core_marker_timeline_destroy(first);
            assert_eq!(timeline_ref(second).ranges(MarkerKind::Intro), [intro]);
            bale_core_marker_timeline_destroy(second);
            assert!(bale_core_page_markers(&Page::Seasons(Vec::new())).is_null());
            assert!(bale_core_page_markers(std::ptr::null()).is_null());
        }
    }

    #[test]
    fn handles_roundtrip_and_null_safety() {
        let segs = [
            MarkerSegmentArg {
                kind: MarkerKind::Intro as u8,
                _pad: [0; 7],
                start: 30.0,
                end: 90.0,
            },
            MarkerSegmentArg {
                kind: MarkerKind::Credits as u8,
                _pad: [0; 7],
                start: 1000.0,
                end: 1100.0,
            },
        ];
        let file: Vec<u16> = "file-1".encode_utf16().collect();
        // SAFETY: test: every handle comes from the matching create call above and is destroyed once at the end;
        // pointer arguments point to locals that outlive each call.
        unsafe {
            let timeline = bale_core_marker_timeline_create(
                1,
                segs.as_ptr(),
                segs.len(),
                0,
                0.0,
                0.0,
                0,
                0.0,
                0.0,
                0,
                0.0,
                0.0,
                0,
                0.0,
                0.0,
            );
            assert_eq!(bale_core_marker_timeline_is_empty(timeline), 0);
            assert_eq!(
                bale_core_marker_timeline_count(timeline, MarkerKind::Intro as u8),
                1
            );

            let skips = bale_core_skip_markers_create(5_000, 1_500);
            let mut tick = SkipMarkersTickResult::default();
            bale_core_skip_markers_update(
                skips,
                timeline,
                35.0,
                file.as_ptr(),
                file.len(),
                1,
                IntroSkipMode::Always as u8,
                PromptActivity::Playing as u8,
                FLAG_PRESENTED,
                0,
                &mut tick,
            );
            assert_eq!(tick.has_seek, 1);
            assert_eq!(tick.seek_target, 90.0);
            assert_eq!(tick.has_pill, 1);
            assert_eq!(tick.pill_kind, 1); // WatchIntro
            assert_eq!(bale_core_skip_markers_dismiss(skips), 1);
            assert_eq!(bale_core_skip_markers_dismiss(skips), 0);
            bale_core_skip_markers_reset(skips);
            bale_core_skip_markers_destroy(skips);
            bale_core_marker_timeline_destroy(timeline);

            // Null safety
            assert_eq!(bale_core_marker_timeline_is_empty(std::ptr::null()), 1);
            assert_eq!(bale_core_skip_markers_dismiss(std::ptr::null_mut()), 0);
            assert_eq!(bale_core_intro_prompt_dismiss(std::ptr::null_mut()), 0);
            assert_eq!(bale_core_skip_markers_ends_playback(99.5, 1, 100.0), 1);
            assert_eq!(bale_core_skip_markers_ends_playback(99.5, 0, 100.0), 0);
        }
    }
}
