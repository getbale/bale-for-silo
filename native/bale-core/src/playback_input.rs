//! Playback remote/controller input state machines and key/chapter helpers,
//! ported from `src/Bale.Core/Playback/PlaybackControls.cs` and `PlaybackRemoteKeys.cs`.

use std::collections::HashSet;

/// .NET `Math.Max(double, double)` semantics: NaN propagates, `+0.0` beats `-0.0`.
#[inline]
fn dotnet_max(a: f64, b: f64) -> f64 {
    if a.is_nan() {
        return a;
    }
    if b.is_nan() {
        return b;
    }
    if a > b {
        a
    } else if b > a {
        b
    } else if a == 0.0 {
        if a.is_sign_positive() { a } else { b }
    } else {
        a
    }
}

/// .NET `Math.Min(double, double)` semantics: NaN propagates, `-0.0` beats `+0.0`.
#[inline]
fn dotnet_min(a: f64, b: f64) -> f64 {
    if a.is_nan() {
        return a;
    }
    if b.is_nan() {
        return b;
    }
    if a < b {
        a
    } else if b < a {
        b
    } else if a == 0.0 {
        if a.is_sign_negative() { a } else { b }
    } else {
        a
    }
}

// --- PlaybackControlsState ---

/// `TvPlayerScreen.kt CONTROLS_AUTO_HIDE_MS`.
pub const CONTROLS_HIDE_AFTER_MS: i64 = 5_000;

/// The player's on-screen controls state (`PlaybackControlsState`).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ControlsState {
    pub hide_after_ms: i64,
    pub last_input: i64,
    pub visible: u8,
    pub _pad: [u8; 7],
}

impl ControlsState {
    pub const fn new(hide_after_ms: i64) -> Self {
        Self {
            hide_after_ms,
            last_input: 0,
            visible: 0,
            _pad: [0; 7],
        }
    }

    pub fn show(&mut self, now_ms: i64) {
        self.visible = 1;
        self.last_input = now_ms;
    }

    pub fn input(&mut self, now_ms: i64) {
        if self.visible != 0 {
            self.last_input = now_ms;
        }
    }

    pub fn hide(&mut self) {
        self.visible = 0;
    }

    pub fn should_hide(&self, now_ms: i64, scrubbing: bool) -> bool {
        self.visible != 0
            && !scrubbing
            && now_ms.wrapping_sub(self.last_input) >= self.hide_after_ms
    }
}

// --- PlaybackScrub ---

pub const SCRUB_STEP_SECONDS: f64 = 10.0;

/// The focused scrubber's preview state (`PlaybackScrub`, `TvPlayerScrubber.kt`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct ScrubState {
    pub has_preview: u8,
    pub _pad: [u8; 7],
    pub preview: f64,
}

impl ScrubState {
    pub const fn new() -> Self {
        Self {
            has_preview: 0,
            _pad: [0; 7],
            preview: 0.0,
        }
    }

    pub fn preview(&self) -> Option<f64> {
        (self.has_preview != 0).then_some(self.preview)
    }

    pub fn nudge(&mut self, position: f64, duration: Option<f64>, forward: bool) -> f64 {
        let origin = self.preview().unwrap_or(position);
        let base = if origin.is_finite() { origin } else { 0.0 };
        let step = if forward {
            SCRUB_STEP_SECONDS
        } else {
            -SCRUB_STEP_SECONDS
        };
        let mut target = dotnet_max(0.0, base + step);
        if let Some(end) = duration
            && end > 0.0
            && end.is_finite()
        {
            target = dotnet_min(target, end);
        }
        self.has_preview = 1;
        self.preview = target;
        target
    }

    pub fn commit(&mut self) -> Option<f64> {
        let target = self.preview();
        self.has_preview = 0;
        self.preview = 0.0;
        target
    }

    pub fn cancel(&mut self) {
        self.has_preview = 0;
        self.preview = 0.0;
    }
}

// --- PlaybackHoldScan ---

pub const HOLD_SCAN_DELAY_MS: i64 = 250;
pub const HOLD_SCAN_RATE: f64 = 60.0;

/// Held-trigger steady scan state (`PlaybackHoldScan`, owner's map).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct HoldScanState {
    pub delay_ms: i64,
    pub rate: f64,
    pub pressed_at: i64,
    pub last_tick: i64,
    pub target: f64,
    pub direction: i32,
    pub has_target: u8,
    pub _pad: [u8; 3],
}

impl HoldScanState {
    pub const fn new(delay_ms: i64, rate: f64) -> Self {
        Self {
            delay_ms,
            rate,
            pressed_at: 0,
            last_tick: 0,
            target: 0.0,
            direction: 0,
            has_target: 0,
            _pad: [0; 3],
        }
    }

    pub fn press(&mut self, forward: bool, now_ms: i64) {
        self.direction = if forward { 1 } else { -1 };
        self.pressed_at = now_ms;
        self.last_tick = now_ms;
        self.has_target = 0;
        self.target = 0.0;
    }

    pub fn tick(&mut self, now_ms: i64, origin: f64, duration: Option<f64>) -> Option<f64> {
        if self.direction == 0 || now_ms.wrapping_sub(self.pressed_at) < self.delay_ms {
            return None;
        }
        let mut current = if self.has_target == 0 {
            let seeded = if origin.is_finite() {
                dotnet_max(0.0, origin)
            } else {
                0.0
            };
            self.last_tick = now_ms;
            seeded
        } else {
            let dt = now_ms.wrapping_sub(self.last_tick) as f64;
            self.target + (((self.direction as f64) * self.rate) * dt) / 1000.0
        };
        self.last_tick = now_ms;
        current = dotnet_max(0.0, current);
        if let Some(end) = duration
            && end > 0.0
            && end.is_finite()
        {
            current = dotnet_min(current, end);
        }
        self.has_target = 1;
        self.target = current;
        Some(current)
    }

    pub fn release(&mut self) -> Option<f64> {
        let target = (self.has_target != 0).then_some(self.target);
        self.direction = 0;
        self.has_target = 0;
        self.target = 0.0;
        target
    }
}

// --- PlaybackRemoteKeys ---

/// Matches `Bale.Core.Playback.PlaybackKeyAction`.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyAction {
    None = 0,
    PlayPause = 1,
    Select = 2,
    RevealControls = 3,
    SkipBack = 4,
    SkipForward = 5,
    PreviousChapter = 6,
    NextChapter = 7,
    OpenOptions = 8,
    Stop = 9,
    ConsumeOnly = 10,
}

const KEY_ENTER: i32 = 13;
const KEY_SPACE: i32 = 32;
const KEY_PAGE_UP: i32 = 33;
const KEY_PAGE_DOWN: i32 = 34;
const KEY_LEFT: i32 = 37;
const KEY_UP: i32 = 38;
const KEY_RIGHT: i32 = 39;
const KEY_DOWN: i32 = 40;
const KEY_J: i32 = 74;
const KEY_L: i32 = 76;
const KEY_MEDIA_NEXT_TRACK: i32 = 176;
const KEY_MEDIA_PREVIOUS_TRACK: i32 = 177;
const KEY_MEDIA_STOP: i32 = 178;
const KEY_MEDIA_PLAY_PAUSE: i32 = 179;
const KEY_GAMEPAD_A: i32 = 195;
const KEY_GAMEPAD_RIGHT_SHOULDER: i32 = 199;
const KEY_GAMEPAD_LEFT_SHOULDER: i32 = 200;
const KEY_GAMEPAD_LEFT_TRIGGER: i32 = 201;
const KEY_GAMEPAD_RIGHT_TRIGGER: i32 = 202;
const KEY_GAMEPAD_DPAD_UP: i32 = 203;
const KEY_GAMEPAD_DPAD_DOWN: i32 = 204;
const KEY_GAMEPAD_DPAD_LEFT: i32 = 205;
const KEY_GAMEPAD_DPAD_RIGHT: i32 = 206;
const KEY_GAMEPAD_MENU: i32 = 207;
const KEY_GAMEPAD_LEFT_THUMBSTICK_UP: i32 = 211;
const KEY_GAMEPAD_LEFT_THUMBSTICK_DOWN: i32 = 212;
const KEY_GAMEPAD_LEFT_THUMBSTICK_RIGHT: i32 = 213;
const KEY_GAMEPAD_LEFT_THUMBSTICK_LEFT: i32 = 214;

/// Maps one controller, remote or keyboard key (`PlaybackRemoteKeys.Action`).
pub fn remote_key_action(
    key: i32,
    key_down: bool,
    first_down: bool,
    clean_playback: bool,
    modifier: bool,
) -> KeyAction {
    let first_press = |action: KeyAction| {
        if key_down && first_down {
            action
        } else {
            KeyAction::ConsumeOnly
        }
    };

    match key {
        KEY_SPACE if modifier => KeyAction::None,
        KEY_SPACE if !clean_playback => KeyAction::None,
        KEY_SPACE => first_press(KeyAction::Select),
        KEY_MEDIA_PLAY_PAUSE => first_press(KeyAction::PlayPause),
        KEY_MEDIA_STOP => first_press(KeyAction::Stop),
        KEY_GAMEPAD_LEFT_TRIGGER | KEY_J | KEY_MEDIA_PREVIOUS_TRACK => {
            first_press(KeyAction::SkipBack)
        }
        KEY_GAMEPAD_RIGHT_TRIGGER | KEY_L | KEY_MEDIA_NEXT_TRACK => {
            first_press(KeyAction::SkipForward)
        }
        KEY_GAMEPAD_MENU => first_press(KeyAction::OpenOptions),
        KEY_GAMEPAD_LEFT_SHOULDER | KEY_PAGE_UP => first_press(KeyAction::PreviousChapter),
        KEY_GAMEPAD_RIGHT_SHOULDER | KEY_PAGE_DOWN => first_press(KeyAction::NextChapter),
        _ if !clean_playback => KeyAction::None,
        KEY_GAMEPAD_A | KEY_ENTER => first_press(KeyAction::Select),
        KEY_LEFT
        | KEY_UP
        | KEY_RIGHT
        | KEY_DOWN
        | KEY_GAMEPAD_DPAD_UP
        | KEY_GAMEPAD_DPAD_DOWN
        | KEY_GAMEPAD_DPAD_LEFT
        | KEY_GAMEPAD_DPAD_RIGHT
        | KEY_GAMEPAD_LEFT_THUMBSTICK_UP
        | KEY_GAMEPAD_LEFT_THUMBSTICK_DOWN
        | KEY_GAMEPAD_LEFT_THUMBSTICK_RIGHT
        | KEY_GAMEPAD_LEFT_THUMBSTICK_LEFT => first_press(KeyAction::RevealControls),
        _ => KeyAction::None,
    }
}

// --- PlaybackChapters ---

pub const CHAPTER_RESTART_WINDOW_SECONDS: f64 = 3.0;

/// Bumper chapter jump target (`PlaybackChapters.Target`).
///
/// `starts` may contain NaN (representing C# `null` or `double.NaN`), infinities, negatives,
/// duplicates, and `-0.0`.
pub fn chapter_target(starts: &[f64], position: f64, forward: bool) -> Option<f64> {
    let mut seen = HashSet::with_capacity(starts.len());
    let mut ordered = Vec::with_capacity(starts.len());
    for &start in starts {
        if start.is_finite() && start >= 0.0 {
            let key = if start == 0.0 { 0u64 } else { start.to_bits() };
            if seen.insert(key) {
                ordered.push(start);
            }
        }
    }
    ordered.sort_by(|a, b| a.total_cmp(b));

    if ordered.is_empty() || !position.is_finite() {
        return None;
    }
    if forward {
        for &start in &ordered {
            if start > position + 0.5 {
                return Some(start);
            }
        }
        return None;
    }

    let current = ordered
        .iter()
        .copied()
        .rfind(|&start| start <= position + 0.5)
        .unwrap_or(f64::NAN);
    if !current.is_nan() && position - current > CHAPTER_RESTART_WINDOW_SECONDS {
        return Some(current);
    }
    let threshold = if current.is_nan() { position } else { current } - 0.001;
    let previous = ordered
        .iter()
        .copied()
        .rfind(|&start| start < threshold)
        .unwrap_or(f64::NAN);
    if !previous.is_nan() {
        return Some(previous);
    }
    if position > 0.5 { Some(0.0) } else { None }
}

// --- PlaybackTransportDedup ---

/// Deduplicates Play/Pause arriving on both key and system routes (`PlaybackTransportDedup`).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TransportDedupState {
    pub window_ms: i64,
    pub last_key: i64,
    pub last_system: i64,
}

impl TransportDedupState {
    pub const fn new(window_ms: i64) -> Self {
        Self {
            window_ms,
            last_key: i64::MIN / 2,
            last_system: i64::MIN / 2,
        }
    }

    pub fn accept_key(&mut self, now_ms: i64) -> bool {
        if now_ms.wrapping_sub(self.last_system) < self.window_ms {
            return false;
        }
        self.last_key = now_ms;
        true
    }

    pub fn accept_system(&mut self, now_ms: i64) -> bool {
        if now_ms.wrapping_sub(self.last_key) < self.window_ms {
            return false;
        }
        self.last_system = now_ms;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn controls_state_show_input_hide_and_timeout() {
        let mut s = ControlsState::new(CONTROLS_HIDE_AFTER_MS);
        assert_eq!(s.visible, 0);
        assert!(!s.should_hide(10_000, false));

        s.show(1_000);
        assert_eq!(s.visible, 1);
        assert!(!s.should_hide(5_999, false));
        assert!(s.should_hide(6_000, false));
        assert!(!s.should_hide(6_000, true));

        s.input(4_000);
        assert!(!s.should_hide(8_999, false));
        assert!(s.should_hide(9_000, false));

        s.hide();
        assert_eq!(s.visible, 0);
        s.input(10_000);
        assert_eq!(s.last_input, 4_000);
    }

    #[test]
    fn scrub_nudge_commit_cancel_and_clamping() {
        let mut s = ScrubState::new();
        assert_eq!(s.preview(), None);
        assert_eq!(s.nudge(5.0, Some(20.0), false), 0.0);
        assert_eq!(s.nudge(5.0, Some(20.0), true), 10.0);
        assert_eq!(s.nudge(5.0, Some(15.0), true), 15.0);
        assert_eq!(s.commit(), Some(15.0));
        assert_eq!(s.preview(), None);
        assert_eq!(s.commit(), None);

        assert_eq!(s.nudge(f64::NAN, None, true), 10.0);
        s.cancel();
        assert_eq!(s.preview(), None);
    }

    #[test]
    fn hold_scan_tap_vs_hold_and_clamp() {
        let mut s = HoldScanState::new(HOLD_SCAN_DELAY_MS, HOLD_SCAN_RATE);
        s.press(true, 100);
        assert_eq!(s.tick(349, 50.0, Some(200.0)), None);
        assert_eq!(s.tick(350, 50.0, Some(200.0)), Some(50.0));
        assert_eq!(s.tick(1_350, 999.0, Some(200.0)), Some(110.0));
        assert_eq!(s.tick(5_000, 999.0, Some(200.0)), Some(200.0));
        assert_eq!(s.release(), Some(200.0));
        assert_eq!(s.direction, 0);
        assert_eq!(s.release(), None);
    }

    #[test]
    fn remote_keys_clean_vs_controls_and_modifiers() {
        assert_eq!(
            remote_key_action(KEY_SPACE, true, true, true, false),
            KeyAction::Select
        );
        assert_eq!(
            remote_key_action(KEY_SPACE, true, true, true, true),
            KeyAction::None
        );
        assert_eq!(
            remote_key_action(KEY_SPACE, true, true, false, false),
            KeyAction::None
        );
        assert_eq!(
            remote_key_action(KEY_SPACE, true, false, true, false),
            KeyAction::ConsumeOnly
        );
        assert_eq!(
            remote_key_action(KEY_MEDIA_PLAY_PAUSE, true, true, false, true),
            KeyAction::PlayPause
        );
        assert_eq!(
            remote_key_action(KEY_GAMEPAD_DPAD_UP, true, true, true, false),
            KeyAction::RevealControls
        );
        assert_eq!(
            remote_key_action(KEY_GAMEPAD_DPAD_UP, true, true, false, false),
            KeyAction::None
        );
    }

    #[test]
    fn chapters_forward_back_and_negative_zero() {
        let starts = [-0.0, 0.0, 120.0, 300.0, f64::NAN, -5.0, f64::INFINITY];
        assert_eq!(chapter_target(&starts, 10.0, true), Some(120.0));
        assert_eq!(chapter_target(&starts, 300.0, true), None);
        assert_eq!(chapter_target(&starts, 125.0, false), Some(120.0));
        // Within 3 s of 120.0 goes to previous (-0.0 preserved as first zero seen)
        let prev = chapter_target(&starts, 122.0, false).unwrap();
        assert_eq!(prev.to_bits(), (-0.0f64).to_bits());
        assert_eq!(chapter_target(&starts, 0.2, false), None);
        assert_eq!(chapter_target(&[60.0], 10.0, false), Some(0.0));
    }

    #[test]
    fn transport_dedup_window() {
        let mut d = TransportDedupState::new(500);
        assert!(d.accept_key(1_000));
        assert!(!d.accept_system(1_499));
        assert!(d.accept_system(1_500));
        assert!(!d.accept_key(1_999));
        assert!(d.accept_key(2_000));
    }
}
