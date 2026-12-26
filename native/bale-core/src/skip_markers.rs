//! Intro/recap/credits skip markers and prompt state machine, ported from
//! `src/Bale.Core/Playback/{PlaybackMarkers,IntroSkipPrompt,PlaybackSkipMarkers}.cs`
//! (docs/rust-port.md).
//!
//! Matches silo-android `MarkerTimeline.kt`, `IntroAutoSkipController.kt`, `MarkerSkipTarget.kt`,
//! `TvPlayerScreen.kt` / `TvPlayerViewModel.kt`, and silo-apple `CreditsAutoSkipPolicy`.

use std::cmp::Ordering;
use std::collections::HashSet;

/// How long a timed skip pill stays (`IntroAutoSkipController.DEFAULT_COUNTDOWN_SECONDS`).
pub const PROMPT_MS: i64 = 10_000;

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

/// Which pill a prompt shows.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IntroPromptKind {
    Skip = 0,
    Undo = 1,
    /// The skip offer after its timer ran out: back while the controls are up, without a timer. It
    /// never takes focus, and takes neither Back nor the player's own Select.
    Returned = 2,
}

/// A prompt's pill on screen.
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
        if self.kind == IntroPromptKind::Returned {
            0.0
        } else if self.total_ms <= 0 {
            1.0
        } else {
            (1.0 - self.remaining_ms as f64 / self.total_ms as f64).clamp(0.0, 1.0)
        }
    }
}

/// Ordinal identity of an occurrence within a file/attempt.
///
/// The prefix compares by UTF-16 unit and the bounds by their exact bits. The kind belongs to it: a
/// recap and credits with the same bounds are decided separately.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct OccurrenceKey {
    prefix: Vec<u16>,
    kind: MarkerKind,
    start_bits: u64,
    end_bits: u64,
}

impl OccurrenceKey {
    fn new(prefix: &[u16], kind: MarkerKind, range: MarkerRange) -> Self {
        Self {
            prefix: prefix.to_vec(),
            kind,
            start_bits: range.start.to_bits(),
            end_bits: range.end.to_bits(),
        }
    }
}

/// What a prompt knows at one tick.
#[derive(Clone, Copy, Debug)]
pub struct PromptFacts<'a> {
    pub position: f64,
    pub kind: MarkerKind,
    /// The occurrence of `kind` the prompt is about.
    pub range: Option<MarkerRange>,
    /// The playing file; without one there is no pill.
    pub key_prefix: Option<&'a [u16]>,
    pub mode: IntroSkipMode,
    /// Skip an undecided range once, without a pill (`playback.auto_skip_credits`).
    pub skips_by_itself: bool,
    pub activity: PromptActivity,
    /// The controls show, and nothing covers them or scrubs.
    pub controls_up: bool,
    pub now_ms: i64,
}

/// The skip pill's state machine: silo-android `IntroAutoSkipController.kt`, which implements the
/// `never` / `ask` / `always` tables of silo-server `docs/design/2026-08-16-intro-skip-mode.md`
/// ("Prompt behaviour"). The player runs two: one for the intro, one for recap and credits, which
/// always asks.
#[derive(Clone, Debug)]
pub struct IntroSkipPrompt {
    prompt_ms: i64,
    pause_grace_ms: i64,
    resolved: HashSet<OccurrenceKey>,
    // The range whose ask offer timed out while the playhead is still inside it: not resolved
    // (scrubbing back in re-offers), but not re-offered on the spot either. It returns with the controls.
    expired: Option<(OccurrenceKey, MarkerRange)>,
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
            expired: None,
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

    /// Re-evaluates the pill. Returns a position when a range was just skipped without a press; the
    /// caller must seek there.
    pub fn update(&mut self, facts: PromptFacts<'_>) -> Option<f64> {
        let PromptFacts { mode, now_ms, .. } = facts;
        let (active, until) = self.settle(facts.activity, now_ms);

        // A mode change re-evaluates from scratch: ask -> never takes the offer down, never -> always
        // skips the intro the viewer is sitting in.
        if self.last_mode != Some(mode) {
            self.last_mode = Some(mode);
            self.clear();
        }

        // Each range is keyed by its bounds, not only by the caller's prefix: an episode may have several.
        let (Some(prefix), Some(range)) = (facts.key_prefix, facts.range) else {
            // Leaving the range clears the timed-out marker, so seeking back in re-offers with a full
            // timer. It does not clear the resolved ranges.
            self.clear();
            return None;
        };
        let key = OccurrenceKey::new(prefix, facts.kind, range);

        // The undo pill is pinned to the intro it skipped, not to the playhead: the skip itself moved
        // playback out of the range. Only its timer, Select, Back, a different intro, a reset or a
        // mode change take it down.
        if self.active_kind == IntroPromptKind::Undo && self.active_key.as_ref() == Some(&key) {
            self.gate(active, until, facts.controls_up, now_ms);
            return None;
        }

        if !facts.position.is_finite() || !range.contains(facts.position) {
            self.clear();
            return None;
        }

        // Another range drops the old one's offer, also one that timed out: a paused seek straight
        // into the next range would otherwise leave its returned pill aimed at the old range's end.
        let is_other = |old: &OccurrenceKey| *old != key;
        if self.active_key.as_ref().is_some_and(is_other)
            || self.expired.as_ref().is_some_and(|(old, _)| is_other(old))
        {
            self.clear();
        }

        if mode == IntroSkipMode::Never || self.resolved.contains(&key) {
            self.clear_prompt();
            return None;
        }

        // A seek or a reload is no start, so a skip never lands on a mount that is still coming up.
        let playing = facts.activity == PromptActivity::Playing;
        if facts.skips_by_itself {
            if !playing {
                return None;
            }
            self.resolved.insert(key);
            self.clear();
            return Some(range.end);
        }

        if self.expired.is_some() {
            self.return_with_controls(facts.controls_up);
            return None;
        }

        if self.active_key.is_none() {
            // Held until playback actually runs, so the pill and its fill start together (the spec's
            // Timing).
            if !playing {
                return None;
            }
            self.active_key = Some(key);
            self.active_range = range;
            self.active_kind = if mode == IntroSkipMode::Always {
                IntroPromptKind::Undo
            } else {
                IntroPromptKind::Skip
            };
            self.remaining_ms = self.prompt_ms;
            self.running_since = Some(now_ms);
            self.run = self.run.wrapping_add(1);
            self.publish();
            return (self.active_kind == IntroPromptKind::Undo).then_some(range.end);
        }

        // The offer is already up for this range; only the pause gate and the timer can move.
        self.gate(active, until, facts.controls_up, now_ms);
        None
    }

    /// Where the pill's action goes: the range's end for a skip offer, its start for the undo.
    fn target(&self) -> Option<(OccurrenceKey, f64)> {
        let target = match (self.active_key.clone(), &self.expired) {
            (Some(key), _) if self.active_kind == IntroPromptKind::Undo => {
                (key, self.active_range.start)
            }
            (Some(key), _) => (key, self.active_range.end),
            (None, Some((key, range))) if self.pill.is_some() => (key.clone(), range.end),
            _ => return None,
        };
        Some(target)
    }

    /// The pill's action: resolves the range, hides the pill, and returns where the caller must seek.
    pub fn select(&mut self) -> Option<f64> {
        let (key, target) = self.target()?;
        self.resolved.insert(key);
        self.clear();
        Some(target)
    }

    /// Back while the timed pill shows: hide it and resolve the range without moving playback. The
    /// returned pill takes no Back.
    pub fn dismiss(&mut self) -> bool {
        let Some(key) = self.active_key.take() else {
            return false;
        };
        self.resolved.insert(key);
        self.clear();
        true
    }

    /// Forgets every decision, for when playback moves to other content (a new attempt).
    pub fn reset(&mut self) {
        self.resolved.clear();
        self.last_mode = None;
        self.stall_since = None;
        self.clear();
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

    fn gate(&mut self, active: bool, until: i64, controls_up: bool, now_ms: i64) {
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
            self.expire(controls_up);
            return;
        }
        self.publish();
    }

    /// The timer ran out. The undo resolves its intro: the viewer was told and let it go. The offer
    /// decides nothing, and with the controls up it stays without its timer.
    fn expire(&mut self, controls_up: bool) {
        let expired = self.active_key.take();
        self.clear_prompt();
        match expired {
            Some(key) if self.active_kind == IntroPromptKind::Undo => {
                self.resolved.insert(key);
            }
            Some(key) => {
                self.expired = Some((key, self.active_range));
                self.return_with_controls(controls_up);
            }
            None => {}
        }
    }

    fn return_with_controls(&mut self, controls_up: bool) {
        self.pill = controls_up.then_some(IntroPromptPill {
            kind: IntroPromptKind::Returned,
            run: self.run,
            remaining_ms: 0,
            running: false,
            total_ms: self.prompt_ms,
        });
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

    /// The pill down, and no range that timed out.
    fn clear(&mut self) {
        self.expired = None;
        self.clear_prompt();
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

/// What the player knows at one tick.
#[derive(Clone, Copy, Debug)]
pub struct SkipFacts<'a> {
    pub markers: &'a MarkerTimeline,
    /// Source seconds: the playhead, or the target of a seek still in flight.
    pub position: f64,
    pub file_key: Option<&'a [u16]>,
    pub mode: IntroSkipMode,
    pub auto_skip_credits: bool,
    pub activity: PromptActivity,
    /// The mount presented its first frame and has not failed.
    pub presented: bool,
    /// A mount is loading (a reload, not a rebuffer).
    pub loading: bool,
    /// Up Next covers the pills.
    pub covered: bool,
    /// The controls show, and nothing covers them or scrubs.
    pub controls_up: bool,
    pub now_ms: i64,
}

/// The player's skip markers (silo-android `TvPlayerViewModel.kt` / `TvPlayerScreen.kt`): one prompt
/// for the intro, one for recap and credits, and one pill on screen.
#[derive(Clone, Debug)]
pub struct PlaybackSkipMarkers {
    intro: IntroSkipPrompt,
    segment: IntroSkipPrompt,
    pill: Option<SkipPillState>,
}

impl PlaybackSkipMarkers {
    pub fn new(prompt_ms: i64, pause_grace_ms: i64) -> Self {
        Self {
            intro: IntroSkipPrompt::new(prompt_ms, pause_grace_ms),
            segment: IntroSkipPrompt::new(prompt_ms, pause_grace_ms),
            pill: None,
        }
    }

    pub fn pill(&self) -> Option<SkipPillState> {
        self.pill
    }

    /// Re-evaluates the pills; returns a skip that needs no press, which the caller must seek to.
    pub fn update(&mut self, facts: &SkipFacts<'_>) -> Option<SkipMarkerSeek> {
        let SkipFacts {
            markers, position, ..
        } = *facts;
        // A mount still coming up is a stall for the timer: a running pill freezes after the grace
        // window, nothing starts.
        let activity = if facts.presented {
            facts.activity
        } else {
            PromptActivity::Stalled
        };
        let intro = PromptFacts {
            position,
            kind: MarkerKind::Intro,
            range: markers.occurrence_at(MarkerKind::Intro, position),
            key_prefix: facts.file_key,
            mode: facts.mode,
            skips_by_itself: false,
            activity,
            controls_up: facts.controls_up,
            now_ms: facts.now_ms,
        };
        let intro_skip = self.intro.update(intro);

        // Recap and credits always ask, whatever the intro mode says. Behind the intro pill or Up Next
        // the timer waits, so the pill shows with the time it had, or in full.
        let (kind, range) = Self::segment_at(markers, position);
        let segment_skip = self.segment.update(PromptFacts {
            kind,
            range,
            mode: IntroSkipMode::Ask,
            skips_by_itself: kind == MarkerKind::Credits && facts.auto_skip_credits,
            activity: if facts.covered || self.intro.pill().is_some() {
                PromptActivity::Paused
            } else if facts.loading {
                PromptActivity::Stalled
            } else {
                activity
            },
            ..intro
        });

        self.pill = match (self.intro.pill(), self.segment.pill()) {
            (Some(pill), _) => Some(Self::shown(MarkerKind::Intro, pill)),
            (None, Some(pill)) if facts.presented && !facts.loading => {
                Some(Self::shown(kind, pill))
            }
            _ => None,
        };
        let automatic = |target, kind| SkipMarkerSeek {
            target,
            kind,
            automatic: true,
        };
        intro_skip
            .map(|end| automatic(end, SkipPillKind::SkipIntro))
            .or_else(|| segment_skip.map(|end| automatic(end, SkipPillKind::SkipCredits)))
    }

    /// The pill's action at `position`. Recap or credits that ended since the last tick give nothing.
    pub fn select(&mut self, position: f64) -> Option<SkipMarkerSeek> {
        let kind = self.pill?.kind;
        let target = if self.intro.pill().is_some() {
            self.intro.select()?
        } else {
            self.segment.target().filter(|&(_, end)| position < end)?;
            self.segment.select()?
        };
        self.pill = None;
        Some(SkipMarkerSeek {
            target,
            kind,
            automatic: false,
        })
    }

    /// Back on the pill that shows: only a timed one takes it.
    pub fn dismiss(&mut self) -> bool {
        let dismissed = match self.pill {
            None => false,
            Some(_) if self.intro.pill().is_some() => self.intro.dismiss(),
            Some(_) => self.segment.dismiss(),
        };
        if dismissed {
            self.pill = None;
        }
        dismissed
    }

    pub fn reset(&mut self) {
        self.intro.reset();
        self.segment.reset();
        self.pill = None;
    }

    /// `MarkerSkipTarget.kt` `markerSkipTarget`: the recap or credits occurrence playing, recap first.
    fn segment_at(markers: &MarkerTimeline, position: f64) -> (MarkerKind, Option<MarkerRange>) {
        match markers.active(MarkerKind::Recap, position) {
            Some(recap) => (MarkerKind::Recap, Some(recap)),
            None => (
                MarkerKind::Credits,
                markers.active(MarkerKind::Credits, position),
            ),
        }
    }

    fn shown(kind: MarkerKind, pill: IntroPromptPill) -> SkipPillState {
        let timed = pill.kind != IntroPromptKind::Returned;
        SkipPillState {
            kind: match kind {
                MarkerKind::Recap => SkipPillKind::SkipRecap,
                MarkerKind::Credits => SkipPillKind::SkipCredits,
                _ if pill.kind == IntroPromptKind::Undo => SkipPillKind::WatchIntro,
                _ => SkipPillKind::SkipIntro,
            },
            progress: pill.progress(),
            timed,
            takes_focus: timed,
            run: pill.run,
        }
    }
}

#[cfg(test)]
mod tests;
