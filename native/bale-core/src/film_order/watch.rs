//! What becomes of a film that is open. Its worker looks at the engine ten times a second and right after each command
//! ([`Watch::look`]); what changed since the last look is told once.

use crate::smoothness::{NativePlaybackStall, SmoothnessEvent, SmoothnessMeter};

/// The engine's state, as bale_gpu fills it in (`engine_session.rs`, `SessionState`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EngineState {
    pub position: f64,
    pub duration: f64,
    pub frames_per_second: f64,
    pub jitter: f64,
    pub frame_delay: f64,
    pub frames_rendered: u64,
    pub frames_dropped: u64,
    pub frames_corrupted: u64,
    pub width: u32,
    pub height: u32,
    pub flags: u32,
    pub ready_state: u32,
}

/// Something the engine told of itself (`engine_events.rs`, `PlaybackEvent`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EngineEvent {
    /// On the engine's own clock.
    pub seconds: f64,
    /// Media Foundation's number.
    pub kind: u32,
    pub reserved: u32,
    pub qpc_ms: f64,
    pub position: f64,
}

const PAUSED: u32 = 1;
const ENDED: u32 = 2;
const FAILED: u32 = 4;
const SEEKING: u32 = 8;
const WAITING: u32 = 16;

impl EngineState {
    fn is(&self, flag: u32) -> bool {
        self.flags & flag != 0
    }

    /// The engine goes on at once when it is told to play.
    pub fn has_picture(&self) -> bool {
        !self.is(WAITING | SEEKING)
    }
}

/// The numbers are Windows' `MediaPlaybackState`.
#[repr(i32)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Runs {
    #[default]
    Opening = 1,
    /// It wants to go on and has nothing to show, or is on its way to another place.
    Buffering = 2,
    Playing = 3,
    Paused = 4,
}

impl Runs {
    fn of(state: &EngineState) -> Self {
        if state.is(PAUSED) {
            Self::Paused
        } else if state.is(WAITING) || state.is(SEEKING) {
            Self::Buffering
        } else {
            Self::Playing
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// The picture's size is known, or another one.
    PictureSize,
    WaitBegan,
    WaitEnded,
    SeekLanded,
    Runs(Runs),
    Failed,
    /// The end of what the source has.
    Ended,
    /// The engine's clock stands still although the engine says that it plays, or goes on again.
    ClockStopped(bool),
    /// So many of the engine's events were lost.
    LostEvents(u32),
}

/// When a look is taken.
#[derive(Clone, Copy, Debug)]
pub struct Now {
    /// On the clock of the film's [`SmoothnessMeter`].
    pub seconds: f64,
    pub ms: i64,
}

/// What the engine told since the last look.
#[derive(Clone, Copy, Debug, Default)]
pub struct Told<'a> {
    pub events: &'a [EngineEvent],
    /// Its own clock now.
    pub seconds: f64,
    pub lost: u32,
    /// The film's reader had nothing to give in the meantime.
    pub waits_for_network: bool,
}

/// A seek whose beginning the engine never shows has landed after so long.
const UNSEEN_SEEK_MS: i64 = 400;

#[derive(Debug, Default)]
struct Seek {
    is_under_way: bool,
    issued: i64,
    was_seen: bool,
}

/// One film's, from its opened engine on.
#[derive(Debug, Default)]
pub struct Watch {
    last: EngineState,
    runs: Runs,
    clock: FrozenClock,
    is_frozen: bool,
    has_ended: bool,
    has_failed: bool,
    seek: Seek,
    /// From the engine's clock to the meter's.
    clock_offset: Option<f64>,
    lost: u32,
}

/// Where a seek goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Goes {
    /// The film is there already.
    Nowhere,
    To(f64),
}

impl Watch {
    /// The state of the last look. A clock that stands still counts as waiting there.
    pub fn last(&self) -> &EngineState {
        &self.last
    }

    pub fn runs(&self) -> Runs {
        self.runs
    }

    /// The film's place isn't worth a seek if it is this near.
    pub fn goes(target: f64, position: f64) -> Goes {
        let target = target.max(0.0);
        if (position - target).abs() < 0.5 {
            Goes::Nowhere
        } else {
            Goes::To(target)
        }
    }

    /// A seek is about to begin. The next look belongs before the engine hears of it.
    pub fn begins_seek(&mut self) {
        self.seek.is_under_way = true;
    }

    /// The engine hears of the seek now.
    pub fn seeks(&mut self, now: Now, meter: &mut SmoothnessMeter) -> Option<NativePlaybackStall> {
        self.seek.issued = now.ms;
        self.seek.was_seen = false;
        meter.observe(SmoothnessEvent::Seeking, now.seconds, false)
    }

    /// The engine refused the seek.
    pub fn seek_failed(&mut self, now: Now, meter: &mut SmoothnessMeter) {
        self.seek.is_under_way = false;
        meter.observe(SmoothnessEvent::Seeked, now.seconds, false);
        if self.runs == Runs::Playing {
            meter.observe(SmoothnessEvent::Playing, now.seconds, false);
        }
    }

    /// `heard` gets the stalls that ended.
    pub fn look(
        &mut self,
        mut state: EngineState,
        told: Told<'_>,
        now: Now,
        meter: &mut SmoothnessMeter,
        mut heard: impl FnMut(NativePlaybackStall),
    ) -> Vec<Change> {
        let mut changes = Vec::new();
        self.hear(&state, told, now, meter, &mut heard);
        if told.lost != self.lost {
            self.lost = told.lost;
            changes.push(Change::LostEvents(told.lost));
        }
        let is_running = !state.is(PAUSED | ENDED | FAILED | SEEKING | WAITING);
        let is_frozen = self.clock.stands_still(&state, is_running, now.ms);
        if is_frozen != self.is_frozen {
            self.is_frozen = is_frozen;
            changes.push(Change::ClockStopped(is_frozen));
            let kind = match (is_frozen, is_running) {
                (true, _) => Some(SmoothnessEvent::Waiting),
                (false, true) => Some(SmoothnessEvent::Playing),
                (false, false) => None,
            };
            if let Some(kind) = kind {
                meter
                    .observe(kind, now.seconds, false)
                    .into_iter()
                    .for_each(&mut heard);
            }
        }
        if is_frozen {
            state.flags |= WAITING;
        }
        let before = std::mem::replace(&mut self.last, state);
        self.compare(&before, now, &mut changes);
        if state.is(FAILED) && !self.has_failed {
            self.has_failed = true;
            changes.push(Change::Failed);
            return changes;
        }
        if state.is(ENDED) && !self.has_ended {
            changes.push(Change::Ended);
        }
        self.has_ended = state.is(ENDED);
        changes
    }

    fn compare(&mut self, before: &EngineState, now: Now, changes: &mut Vec<Change>) {
        let state = self.last;
        if (state.width, state.height) != (before.width, before.height) {
            changes.push(Change::PictureSize);
        }
        match (before.is(WAITING), state.is(WAITING)) {
            (false, true) => changes.push(Change::WaitBegan),
            (true, false) => changes.push(Change::WaitEnded),
            _ => {}
        }
        if self.seek.is_under_way {
            if state.is(SEEKING) {
                self.seek.was_seen = true;
            } else if self.seek.was_seen || now.ms - self.seek.issued > UNSEEN_SEEK_MS {
                self.seek.is_under_way = false;
                changes.push(Change::SeekLanded);
            }
        }
        let runs = Runs::of(&state);
        if runs != self.runs {
            self.runs = runs;
            changes.push(Change::Runs(runs));
        }
    }

    /// The meter takes the engine's own times, so that it also counts a stall that began and ended between two looks.
    fn hear(
        &mut self,
        state: &EngineState,
        told: Told<'_>,
        now: Now,
        meter: &mut SmoothnessMeter,
        heard: &mut impl FnMut(NativePlaybackStall),
    ) {
        let offset = *self.clock_offset.get_or_insert(now.seconds - told.seconds);
        meter.note_network_wait(told.waits_for_network);
        for event in told.events {
            let kind = kind_of(event.kind);
            if kind == SmoothnessEvent::Ended {
                // The meter counts nothing after the end.
                meter.observe_dropped(state.frames_dropped);
                meter.observe_position(state.position);
            }
            let stall = meter.observe(kind, event.seconds + offset, told.waits_for_network);
            if let Some(stall) = stall {
                heard(stall);
            }
        }
        meter.observe_dropped(state.frames_dropped);
        meter.observe_position(state.position);
    }
}

/// `MF_MEDIA_ENGINE_EVENT`, of which bale_gpu passes on only these.
fn kind_of(event: u32) -> SmoothnessEvent {
    match event {
        8 => SmoothnessEvent::Play,
        9 => SmoothnessEvent::Pause,
        12 => SmoothnessEvent::Waiting,
        13 => SmoothnessEvent::Playing,
        16 => SmoothnessEvent::Seeking,
        17 => SmoothnessEvent::Seeked,
        19 => SmoothnessEvent::Ended,
        1005 => SmoothnessEvent::BufferingStarted,
        _ => SmoothnessEvent::BufferingEnded,
    }
}

/// Longer than any hitch of a clock that runs.
const FROZEN_MS: i64 = 1_000;
/// Nearer to its end than this, a film's clock that stops is the end coming.
const END_SECONDS: f64 = 1.0;

/// The engine can stop without a word when its source stops giving samples.
#[derive(Debug, Default)]
struct FrozenClock {
    position: Option<f64>,
    /// When the clock last moved, or didn't have to.
    since: i64,
}

impl FrozenClock {
    fn stands_still(&mut self, state: &EngineState, is_running: bool, now_ms: i64) -> bool {
        if !is_running || self.position != Some(state.position) {
            self.position = Some(state.position);
            self.since = now_ms;
            return false;
        }
        // A length that isn't known has no end to wait for.
        let is_ending = state.duration - state.position < END_SECONDS;
        now_ms - self.since >= FROZEN_MS && !is_ending
    }
}
