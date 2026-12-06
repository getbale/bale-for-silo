//! Intro/recap/credits skip markers and prompt state machine, ported from
//! `src/Bale.Core/Playback/{PlaybackMarkers,IntroSkipPrompt,PlaybackSkipMarkers}.cs`
//! (docs/rust-port.md).
//!
//! Matches silo-android `MarkerTimeline.kt`, `IntroAutoSkipController.kt`, `MarkerSkipTarget.kt`,
//! `TvPlayerScreen.kt` / `TvPlayerViewModel.kt`, and silo-apple `CreditsAutoSkipPolicy`.

use std::cmp::Ordering;
use std::collections::HashSet;

/// The spec's `INTRO_PROMPT_SECONDS` (`IntroAutoSkipController.DEFAULT_COUNTDOWN_SECONDS`).
pub const PROMPT_MS: i64 = 5_000;

/// The spec's `PLAYBACK_PAUSE_GRACE_MS` (`TvPlayerViewModel.kt`): a shorter stall is a rebuffer.
pub const PAUSE_GRACE_MS: i64 = 1_500;

/// How close to the end of the file a skip may land and still be the end of it.
pub const END_SLACK_SECONDS: f64 = 1.0;

/// The marker kinds of the server's contract (`MarkerOccurrence.kind`; silo-android
/// `MarkerTimeline.kt` `MarkerKind`).
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MarkerKind {
    Intro = 0,
    Credits = 1,
    Recap = 2,
    Preview = 3,
}

impl MarkerKind {
    pub fn from_u8(value: u8) -> Option<Self> {
        match value {
            0 => Some(Self::Intro),
            1 => Some(Self::Credits),
            2 => Some(Self::Recap),
            3 => Some(Self::Preview),
            _ => None,
        }
    }
}

/// One marker occurrence in source seconds, end-exclusive (silo-android `model/catalog/TimeRange`).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MarkerRange {
    pub start: f64,
    pub end: f64,
}

impl MarkerRange {
    pub const fn new(start: f64, end: f64) -> Self {
        Self { start, end }
    }

    /// The spec's "inside": `start <= p < end`.
    pub fn contains(self, position: f64) -> bool {
        position >= self.start && position < self.end
    }
}

/// Every marker occurrence of one file, in source-time order (silo-android `MarkerTimeline.kt`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MarkerTimeline {
    by_kind: [Vec<MarkerRange>; 4],
}

impl MarkerTimeline {
    pub const fn empty() -> Self {
        Self {
            by_kind: [Vec::new(), Vec::new(), Vec::new(), Vec::new()],
        }
    }

    /// No valid occurrence of any kind.
    pub fn is_empty(&self) -> bool {
        self.by_kind.iter().all(Vec::is_empty)
    }

    /// Prefers `segments`; the singular fields stand in when a server sends none. An empty slice
    /// means no markers, even with stale singular fields. Invalid ranges (non-finite, negative
    /// start, end not after start) are dropped; the rest are ordered by start, then end.
    pub fn resolve(
        segments: Option<&[(MarkerKind, f64, f64)]>,
        intro: Option<MarkerRange>,
        credits: Option<MarkerRange>,
        recap: Option<MarkerRange>,
        preview: Option<MarkerRange>,
    ) -> Self {
        let mut regions: Vec<(MarkerKind, MarkerRange)> = match segments {
            Some(list) => list
                .iter()
                .map(|&(kind, start, end)| (kind, MarkerRange::new(start, end)))
                .collect(),
            None => {
                let mut list = Vec::with_capacity(4);
                if let Some(r) = intro {
                    list.push((MarkerKind::Intro, r));
                }
                if let Some(r) = credits {
                    list.push((MarkerKind::Credits, r));
                }
                if let Some(r) = recap {
                    list.push((MarkerKind::Recap, r));
                }
                if let Some(r) = preview {
                    list.push((MarkerKind::Preview, r));
                }
                list
            }
        };

        regions.retain(|&(_, r)| {
            r.start.is_finite() && r.end.is_finite() && r.start >= 0.0 && r.end > r.start
        });

        regions.sort_by(|a, b| {
            a.1.start
                .partial_cmp(&b.1.start)
                .unwrap_or(Ordering::Equal)
                .then_with(|| a.1.end.partial_cmp(&b.1.end).unwrap_or(Ordering::Equal))
        });

        let mut by_kind: [Vec<MarkerRange>; 4] = Default::default();
        for (kind, range) in regions {
            by_kind[kind as usize].push(range);
        }
        Self { by_kind }
    }

    /// Valid occurrences of `kind`, ordered by start then end.
    pub fn ranges(&self, kind: MarkerKind) -> &[MarkerRange] {
        &self.by_kind[kind as usize]
    }

    /// How many occurrences of `kind` the file has.
    pub fn count(&self, kind: MarkerKind) -> usize {
        self.by_kind[kind as usize].len()
    }

    /// The occurrence of `kind` playing at `position`; ranges are end-exclusive.
    pub fn active(&self, kind: MarkerKind, position: f64) -> Option<MarkerRange> {
        if !position.is_finite() {
            return None;
        }
        let mut active = None;
        for &range in self.ranges(kind) {
            if range.contains(position) {
                active = Some(range);
            }
        }
        active
    }

    /// The occurrence a prompt for `kind` is about: the one playing or, between occurrences, the
    /// one that last started, so an undo offered after a skip stays anchored to the range it
    /// skipped. Before any starts, the first, so scrubbing back past it keeps that undo too.
    pub fn occurrence_at(&self, kind: MarkerKind, position: f64) -> Option<MarkerRange> {
        if !position.is_finite() {
            return None;
        }
        let occurrences = self.ranges(kind);
        let mut latest: Option<MarkerRange> = None;
        let mut active: Option<MarkerRange> = None;
        for &range in occurrences {
            if range.start > position {
                break;
            }
            if latest.is_none_or(|last| range.end > last.end) {
                latest = Some(range);
            }
            if position < range.end {
                active = Some(range);
            }
        }
        // Equal-end occurrences keep one identity before and after a skip.
        if let Some(playing) = active {
            return occurrences.iter().copied().find(|r| r.end == playing.end);
        }
        latest.or_else(|| occurrences.first().copied())
    }

    /// Where the closing credits begin: the start of the last credits range, extended back over
    /// credits ranges that run into it (1 s of rounding allowed), so a scene between two credits
    /// ranges still counts as part of the episode.
    pub fn final_credits_start(&self) -> Option<f64> {
        let credits = self.ranges(MarkerKind::Credits);
        let last = credits.last()?;
        let mut start = last.start;
        for range in credits.iter().rev() {
            if range.end >= start - 1.0 {
                start = start.min(range.start);
            }
        }
        Some(start)
    }
}

/// `playback.intro_skip_mode` (settings contract revision 7).
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IntroSkipMode {
    Never = 0,
    Ask = 1,
    Always = 2,
}

impl IntroSkipMode {
    pub fn from_u8(value: u8) -> Self {
        match value {
            0 => Self::Never,
            2 => Self::Always,
            _ => Self::Ask,
        }
    }
}

/// How playback moves, as far as the intro pill's timer is concerned.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PromptActivity {
    Playing = 0,
    Stalled = 1,
    Paused = 2,
}

impl PromptActivity {
    pub fn from_u8(value: u8) -> Self {
        match value {
            0 => Self::Playing,
            2 => Self::Paused,
            _ => Self::Stalled,
        }
    }
}

/// Which intro pill shows.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IntroPromptKind {
    Skip = 0,
    Undo = 1,
}

/// The intro pill on screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IntroPromptPill {
    pub kind: IntroPromptKind,
    pub run: i32,
    pub remaining_ms: i64,
    pub running: bool,
    pub total_ms: i64,
}

impl IntroPromptPill {
    /// The fill: 0 when the timer starts, 1 exactly as it runs out (`NoticeCountdownFill.kt`).
    pub fn progress(self) -> f64 {
        if self.total_ms <= 0 {
            1.0
        } else {
            (1.0 - self.remaining_ms as f64 / self.total_ms as f64).clamp(0.0, 1.0)
        }
    }
}

/// Ordinal identity of an occurrence within a file/attempt.
///
/// Mirrors C#'s `$"{prefix}@{range.Start:R}-{range.End:R}"` with ordinal UTF-16 comparison on the
/// prefix and exact IEEE-754 bit identity on the finite bounds (including `-0.0` vs `+0.0`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct OccurrenceKey {
    prefix: Vec<u16>,
    start_bits: u64,
    end_bits: u64,
}

impl OccurrenceKey {
    fn new(prefix: &[u16], range: MarkerRange) -> Self {
        Self {
            prefix: prefix.to_vec(),
            start_bits: range.start.to_bits(),
            end_bits: range.end.to_bits(),
        }
    }
}

/// The intro-skip pill's state machine: silo-android `IntroAutoSkipController.kt`, which
/// implements the `never` / `ask` / `always` tables of silo-server
/// `docs/design/2026-08-16-intro-skip-mode.md` ("Prompt behaviour").
#[derive(Clone, Debug)]
pub struct IntroSkipPrompt {
    prompt_ms: i64,
    pause_grace_ms: i64,
    resolved: HashSet<OccurrenceKey>,
    // The intro whose ask offer timed out while the playhead is still inside it: not resolved
    // (scrubbing back in re-offers), but not re-offered on the spot either.
    expired_key: Option<OccurrenceKey>,
    active_key: Option<OccurrenceKey>,
    active_range: MarkerRange,
    active_kind: IntroPromptKind,
    last_mode: Option<IntroSkipMode>,
    remaining_ms: i64,
    running_since: Option<i64>,
    stall_since: Option<i64>,
    run: i32,
    pill: Option<IntroPromptPill>,
}

impl IntroSkipPrompt {
    pub fn new(prompt_ms: i64, pause_grace_ms: i64) -> Self {
        Self {
            prompt_ms,
            pause_grace_ms,
            resolved: HashSet::new(),
            expired_key: None,
            active_key: None,
            active_range: MarkerRange::new(0.0, 0.0),
            active_kind: IntroPromptKind::Skip,
            last_mode: None,
            remaining_ms: 0,
            running_since: None,
            stall_since: None,
            run: 0,
            pill: None,
        }
    }

    pub fn pill(&self) -> Option<IntroPromptPill> {
        self.pill
    }

    /// Re-evaluates the pill. Returns a position when `always` has just skipped an intro; the
    /// caller must seek there.
    pub fn update(
        &mut self,
        position: f64,
        intro: Option<MarkerRange>,
        key_prefix: Option<&[u16]>,
        mode: IntroSkipMode,
        activity: PromptActivity,
        now_ms: i64,
    ) -> Option<f64> {
        let (active, until) = self.settle(activity, now_ms);
        // Each intro is keyed by its range, not only by the caller's prefix: an episode may have several.
        let key = match (key_prefix, intro) {
            (Some(prefix), Some(range)) => Some(OccurrenceKey::new(prefix, range)),
            _ => None,
        };

        // A mode change re-evaluates from scratch: ask -> never takes the offer down, never -> always
        // skips the intro the viewer is sitting in.
        if self.last_mode != Some(mode) {
            self.last_mode = Some(mode);
            self.expired_key = None;
            self.clear_prompt();
        }

        // The undo pill is pinned to the intro it skipped, not to the playhead: the skip itself moved
        // playback out of the range. Only its timer, Select, Back, a different intro, a reset or a
        // mode change take it down.
        if self.active_key.is_some()
            && self.active_kind == IntroPromptKind::Undo
            && key.as_ref() == self.active_key.as_ref()
        {
            self.gate(active, until, now_ms);
            return None;
        }

        let (Some(key), Some(inside)) = (key, intro) else {
            // Leaving the range clears the timed-out marker, so seeking back in re-offers with a full
            // timer. It does not clear the resolved intros.
            self.expired_key = None;
            self.clear_prompt();
            return None;
        };

        if !position.is_finite() || !inside.contains(position) {
            self.expired_key = None;
            self.clear_prompt();
            return None;
        }

        if let Some(active_key) = &self.active_key
            && active_key != &key
        {
            self.expired_key = None;
            self.clear_prompt();
        }

        if mode == IntroSkipMode::Never
            || self.resolved.contains(&key)
            || self.expired_key.as_ref() == Some(&key)
        {
            self.clear_prompt();
            return None;
        }

        if self.active_key.is_none() {
            // Held until playback actually runs, so the pill and its fill start together (the spec's
            // Timing; a seek or a reload is no start, so an always skip never lands on a mount that
            // is still coming up).
            if activity != PromptActivity::Playing {
                return None;
            }
            self.active_key = Some(key);
            self.active_range = inside;
            self.active_kind = if mode == IntroSkipMode::Always {
                IntroPromptKind::Undo
            } else {
                IntroPromptKind::Skip
            };
            self.remaining_ms = self.prompt_ms;
            self.running_since = Some(now_ms);
            self.run = self.run.wrapping_add(1);
            self.publish();
            return if self.active_kind == IntroPromptKind::Undo {
                Some(inside.end)
            } else {
                None
            };
        }

        // The offer is already up for this intro; only the pause gate and the timer can move.
        self.gate(active, until, now_ms);
        None
    }

    /// The pill's action: resolves the intro, hides the pill, and returns where the caller must
    /// seek (the intro's end for the ask offer, its start for the always undo).
    pub fn select(&mut self) -> Option<f64> {
        let key = self.active_key.clone()?;
        let target = if self.active_kind == IntroPromptKind::Skip {
            self.active_range.end
        } else {
            self.active_range.start
        };
        self.resolved.insert(key);
        self.expired_key = None;
        self.clear_prompt();
        Some(target)
    }

    /// Back while the pill shows: hide it and resolve the intro without moving playback.
    pub fn dismiss(&mut self) -> bool {
        let Some(key) = self.active_key.clone() else {
            return false;
        };
        self.resolved.insert(key);
        self.expired_key = None;
        self.clear_prompt();
        true
    }

    /// Forgets every decision, for when playback moves to other content (a new attempt).
    pub fn reset(&mut self) {
        self.resolved.clear();
        self.expired_key = None;
        self.last_mode = None;
        self.stall_since = None;
        self.clear_prompt();
    }

    fn settle(&mut self, activity: PromptActivity, now_ms: i64) -> (bool, i64) {
        match activity {
            PromptActivity::Playing => {
                self.stall_since = None;
                (true, now_ms)
            }
            PromptActivity::Paused => {
                self.stall_since = None;
                (false, now_ms)
            }
            PromptActivity::Stalled => {
                let stall_since = *self.stall_since.get_or_insert(now_ms);
                let frozen_at = stall_since.wrapping_add(self.pause_grace_ms);
                if now_ms < frozen_at {
                    (true, now_ms)
                } else {
                    (false, frozen_at)
                }
            }
        }
    }

    fn gate(&mut self, active: bool, until: i64, now_ms: i64) {
        if self.active_key.is_none() {
            return;
        }
        if let Some(since) = self.running_since {
            self.remaining_ms = self
                .remaining_ms
                .wrapping_sub(until.wrapping_sub(since).max(0));
            self.running_since = if active { Some(now_ms) } else { None };
        } else if active {
            self.running_since = Some(now_ms);
        }
        if self.remaining_ms <= 0 {
            self.expire();
            return;
        }
        self.publish();
    }

    fn expire(&mut self) {
        if let Some(key) = self.active_key.clone() {
            if self.active_kind == IntroPromptKind::Undo {
                self.resolved.insert(key);
            } else {
                self.expired_key = Some(key);
            }
        }
        self.clear_prompt();
    }

    fn publish(&mut self) {
        self.pill = Some(IntroPromptPill {
            kind: self.active_kind,
            run: self.run,
            remaining_ms: self.remaining_ms.max(0),
            running: self.running_since.is_some(),
            total_ms: self.prompt_ms,
        });
    }

    fn clear_prompt(&mut self) {
        self.active_key = None;
        self.running_since = None;
        self.remaining_ms = 0;
        self.pill = None;
    }
}

/// Which skip pill shows in the player's bottom-end slot (`TvPlayerScreen.kt` `TvPlayerOverlays`).
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkipPillKind {
    SkipIntro = 0,
    WatchIntro = 1,
    SkipRecap = 2,
    SkipCredits = 3,
}

/// The skip pill state produced by [`PlaybackSkipMarkers`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SkipPillState {
    pub kind: SkipPillKind,
    pub progress: f64,
    pub timed: bool,
    pub takes_focus: bool,
    pub run: i32,
}

/// A seek the skip markers ask for: the pill's action or an automatic skip.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SkipMarkerSeek {
    pub target: f64,
    pub kind: SkipPillKind,
    pub automatic: bool,
}

/// A skip to `target` ends playback instead of seeking: it lands at, past, or within
/// [`END_SLACK_SECONDS`] of the end of a file of known `duration`.
pub fn ends_playback(target: f64, duration: Option<f64>) -> bool {
    let Some(end) = duration else {
        return false;
    };
    end > 0.0 && end.is_finite() && !target.is_nan() && target >= end - END_SLACK_SECONDS
}

/// The player's skip markers (silo-android `TvPlayerViewModel.kt` / `TvPlayerScreen.kt`, with tvOS
/// for the credits setting).
#[derive(Clone, Debug)]
pub struct PlaybackSkipMarkers {
    intro: IntroSkipPrompt,
    credits_skipped: HashSet<OccurrenceKey>,
    pill: Option<SkipPillState>,
}

impl PlaybackSkipMarkers {
    pub fn new(prompt_ms: i64, pause_grace_ms: i64) -> Self {
        Self {
            intro: IntroSkipPrompt::new(prompt_ms, pause_grace_ms),
            credits_skipped: HashSet::new(),
            pill: None,
        }
    }

    pub fn pill(&self) -> Option<SkipPillState> {
        self.pill
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update(
        &mut self,
        markers: &MarkerTimeline,
        position: f64,
        file_key: Option<&[u16]>,
        mode: IntroSkipMode,
        auto_skip_credits: bool,
        activity: PromptActivity,
        presented: bool,
        loading: bool,
        now_ms: i64,
    ) -> Option<SkipMarkerSeek> {
        // A mount still coming up is a stall for the timer: a running pill freezes after the grace
        // window, nothing starts.
        let intro_activity = if presented {
            activity
        } else {
            PromptActivity::Stalled
        };
        let skip = self.intro.update(
            position,
            markers.occurrence_at(MarkerKind::Intro, position),
            file_key,
            mode,
            intro_activity,
            now_ms,
        );
        if let Some(intro) = self.intro.pill() {
            self.pill = Some(Self::intro_pill(intro));
            return skip.map(|intro_end| SkipMarkerSeek {
                target: intro_end,
                kind: SkipPillKind::SkipIntro,
                automatic: true,
            });
        }
        let eligible = presented && !loading && file_key.is_some();
        if eligible
            && auto_skip_credits
            && activity == PromptActivity::Playing
            && let Some(credits) = markers.active(MarkerKind::Credits, position)
            && self
                .credits_skipped
                .insert(OccurrenceKey::new(file_key.unwrap(), credits))
        {
            self.pill = None;
            return Some(SkipMarkerSeek {
                target: credits.end,
                kind: SkipPillKind::SkipCredits,
                automatic: true,
            });
        }
        self.pill = if eligible {
            Self::target(markers, position).map(|(kind, _)| Self::marker_pill(kind))
        } else {
            None
        };
        None
    }

    pub fn select(
        &mut self,
        markers: &MarkerTimeline,
        position: f64,
        file_key: Option<&[u16]>,
    ) -> Option<SkipMarkerSeek> {
        let kind = self.pill.map(|p| p.kind);
        if let Some(intro) = self.intro.select() {
            self.pill = None;
            return Some(SkipMarkerSeek {
                target: intro,
                kind: kind.unwrap_or(SkipPillKind::SkipIntro),
                automatic: false,
            });
        }
        if !matches!(
            kind,
            Some(SkipPillKind::SkipRecap | SkipPillKind::SkipCredits)
        ) {
            return None;
        }
        let file = file_key?;
        let (target_kind, range) = Self::target(markers, position)?;
        if target_kind == SkipPillKind::SkipCredits {
            self.credits_skipped.insert(OccurrenceKey::new(file, range));
        }
        self.pill = None;
        Some(SkipMarkerSeek {
            target: range.end,
            kind: target_kind,
            automatic: false,
        })
    }

    pub fn dismiss(&mut self) -> bool {
        if !self.intro.dismiss() {
            return false;
        }
        self.pill = None;
        true
    }

    pub fn reset(&mut self) {
        self.intro.reset();
        self.credits_skipped.clear();
        self.pill = None;
    }

    /// `MarkerSkipTarget.kt` `markerSkipTarget`: the recap or credits occurrence playing, recap first.
    fn target(markers: &MarkerTimeline, position: f64) -> Option<(SkipPillKind, MarkerRange)> {
        if let Some(recap) = markers.active(MarkerKind::Recap, position) {
            return Some((SkipPillKind::SkipRecap, recap));
        }
        if let Some(credits) = markers.active(MarkerKind::Credits, position) {
            return Some((SkipPillKind::SkipCredits, credits));
        }
        None
    }

    fn intro_pill(pill: IntroPromptPill) -> SkipPillState {
        SkipPillState {
            kind: if pill.kind == IntroPromptKind::Undo {
                SkipPillKind::WatchIntro
            } else {
                SkipPillKind::SkipIntro
            },
            progress: pill.progress(),
            timed: true,
            takes_focus: true,
            run: pill.run,
        }
    }

    fn marker_pill(kind: SkipPillKind) -> SkipPillState {
        SkipPillState {
            kind,
            progress: 0.0,
            timed: false,
            takes_focus: false,
            run: 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utf16(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    #[test]
    fn marker_timeline_resolves_orders_and_queries() {
        let timeline = MarkerTimeline::resolve(
            Some(&[
                (MarkerKind::Credits, 3189.0, 3300.0),
                (MarkerKind::Credits, 50.0, 40.0),
                (MarkerKind::Credits, -5.0, 10.0),
                (MarkerKind::Credits, 2975.5, 3167.4),
                (MarkerKind::Credits, 100.0, f64::INFINITY),
                (MarkerKind::Intro, 30.0, 90.0),
                (MarkerKind::Recap, 0.0, 25.0),
            ]),
            None,
            None,
            None,
            None,
        );
        assert!(!timeline.is_empty());
        assert_eq!(
            timeline.ranges(MarkerKind::Credits),
            &[
                MarkerRange::new(2975.5, 3167.4),
                MarkerRange::new(3189.0, 3300.0)
            ]
        );
        assert_eq!(
            timeline.active(MarkerKind::Credits, 3000.0),
            Some(MarkerRange::new(2975.5, 3167.4))
        );
        assert_eq!(timeline.active(MarkerKind::Credits, 3167.4), None);
        assert_eq!(timeline.active(MarkerKind::Credits, f64::NAN), None);
        assert_eq!(timeline.final_credits_start(), Some(3189.0));
    }

    #[test]
    fn intro_prompt_ask_and_always_lifecycle() {
        let file = utf16("file-1");
        let intro = Some(MarkerRange::new(30.0, 90.0));
        let mut prompt = IntroSkipPrompt::new(3_000, PAUSE_GRACE_MS);

        assert_eq!(
            prompt.update(
                35.0,
                intro,
                Some(&file),
                IntroSkipMode::Ask,
                PromptActivity::Playing,
                0
            ),
            None
        );
        assert_eq!(prompt.pill().unwrap().remaining_ms, 3_000);
        assert_eq!(
            prompt.update(
                36.0,
                intro,
                Some(&file),
                IntroSkipMode::Ask,
                PromptActivity::Playing,
                3_000
            ),
            None
        );
        assert!(prompt.pill().is_none());
        // Scrubbing out and back in re-offers.
        prompt.update(
            95.0,
            intro,
            Some(&file),
            IntroSkipMode::Ask,
            PromptActivity::Playing,
            3_100,
        );
        prompt.update(
            32.0,
            intro,
            Some(&file),
            IntroSkipMode::Ask,
            PromptActivity::Playing,
            3_200,
        );
        assert_eq!(prompt.select(), Some(90.0));
        assert!(prompt.pill().is_none());

        // Always mode skips immediately and offers undo.
        prompt.reset();
        assert_eq!(
            prompt.update(
                35.0,
                intro,
                Some(&file),
                IntroSkipMode::Always,
                PromptActivity::Playing,
                0
            ),
            Some(90.0)
        );
        assert_eq!(prompt.pill().unwrap().kind, IntroPromptKind::Undo);
        assert_eq!(prompt.select(), Some(30.0));
    }

    #[test]
    fn skip_markers_recap_credits_and_ends_playback() {
        let timeline = MarkerTimeline::resolve(
            Some(&[
                (MarkerKind::Recap, 0.0, 25.0),
                (MarkerKind::Intro, 30.0, 90.0),
                (MarkerKind::Credits, 2975.0, 3160.0),
            ]),
            None,
            None,
            None,
            None,
        );
        let file = utf16("file-1");
        let mut skips = PlaybackSkipMarkers::new(PROMPT_MS, PAUSE_GRACE_MS);

        assert_eq!(
            skips.update(
                &timeline,
                10.0,
                Some(&file),
                IntroSkipMode::Ask,
                false,
                PromptActivity::Playing,
                true,
                false,
                0,
            ),
            None
        );
        assert_eq!(skips.pill().unwrap().kind, SkipPillKind::SkipRecap);
        assert_eq!(
            skips.select(&timeline, 10.0, Some(&file)),
            Some(SkipMarkerSeek {
                target: 25.0,
                kind: SkipPillKind::SkipRecap,
                automatic: false,
            })
        );

        assert_eq!(
            skips.update(
                &timeline,
                3000.0,
                Some(&file),
                IntroSkipMode::Ask,
                true,
                PromptActivity::Playing,
                true,
                false,
                1_000,
            ),
            Some(SkipMarkerSeek {
                target: 3160.0,
                kind: SkipPillKind::SkipCredits,
                automatic: true,
            })
        );
        assert!(ends_playback(3160.0, Some(3160.5)));
        assert!(!ends_playback(3150.0, Some(3160.5)));
        assert!(!ends_playback(f64::NAN, Some(3160.5)));
        assert!(!ends_playback(3160.0, None));
    }
}
