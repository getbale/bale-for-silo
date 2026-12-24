//! Up Next episode successor resolution, prompt crossing, and state machine.
//!
//! Ported from `src/Bale.Core/Playback/PlaybackUpNext.cs` (docs/rust-port.md, slice 16).
//! Behaviour matches Android's `NextEpisodeResolver.kt`, `NextUpPrompt.kt` (e580e1811),
//! `TvPlayerViewModel.kt`, and Apple's `c466777f` / `PlayerSettings.swift`.

/// Wall-clock countdown at the end of an episode, in seconds.
pub const COUNTDOWN_SECONDS: i32 = 10;

/// Default prompt lead before the end of the file (`playback.next_up_prompt_seconds`).
pub const PROMPT_DEFAULT_SECONDS: i32 = 30;

/// Maximum contract prompt lead in seconds (`PlayerSettings.swift`).
pub const PROMPT_MAX_SECONDS: i32 = 120;

/// Minimal season metadata needed for [`next_season`].
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SeasonChoiceInfo {
    pub number: i64,
    pub episode_count: i64,
    pub is_specials: u8,
    pub _pad: [u8; 7],
}

/// Action returned by [`UpNextState::on_ended`].
/// Values match C# `UpNextEnd` (`Advance = 0`, `Show = 1`, `Leave = 2`).
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpNextEnd {
    /// Play the next episode now.
    Advance = 0,
    /// Show the card (its countdown, if any, runs from here).
    Show = 1,
    /// Leave the player, as without Up Next.
    Leave = 2,
}

/// Fixed-layout state for `PlaybackUpNextState`, owned by C# and passed by pointer.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UpNextState {
    pub ended_at: i64,
    pub countdown: i32,
    pub has_countdown: u8,
    pub auto_play: u8,
    pub handled: u8,
    pub dismissed: u8,
    pub requested: u8,
    pub visible: u8,
    pub finished: u8,
    pub video_ended: u8,
    /// `playback.next_up_enabled` is off.
    pub off: u8,
    pub _pad: [u8; 3],
}

/// Index of the next episode in the same season (smallest episode number > `episode_number`),
/// preserving first occurrence on ties (matching LINQ `OrderBy().FirstOrDefault()`).
pub fn next_in_season(episode_numbers: &[i64], episode_number: i64) -> Option<usize> {
    let mut best: Option<(usize, i64)> = None;
    for (idx, &num) in episode_numbers.iter().enumerate() {
        if num > episode_number && best.is_none_or(|(_, best_num)| num < best_num) {
            best = Some((idx, num));
        }
    }
    best.map(|(idx, _)| idx)
}

/// Index of the first episode in a season (smallest episode number),
/// preserving first occurrence on ties.
pub fn first_in_season(episode_numbers: &[i64]) -> Option<usize> {
    let mut best: Option<(usize, i64)> = None;
    for (idx, &num) in episode_numbers.iter().enumerate() {
        if best.is_none_or(|(_, best_num)| num < best_num) {
            best = Some((idx, num));
        }
    }
    best.map(|(idx, _)| idx)
}

/// The season to continue into after the last episode of `season`, or `None`.
/// The last special continues into the first numbered season (Apple c466777f);
/// a regular episode never continues into Specials.
pub fn next_season(seasons: &[SeasonChoiceInfo], season: i64) -> Option<i64> {
    let specials = season == 0
        || seasons
            .iter()
            .any(|c| c.number == season && c.is_specials != 0);
    let mut best: Option<i64> = None;
    for c in seasons {
        if c.is_specials != 0 || c.number <= 0 || c.episode_count <= 0 {
            continue;
        }
        if specials {
            if best.is_none_or(|b| c.number < b) {
                best = Some(c.number);
            }
        } else if c.number > season && best.is_none_or(|b| c.number < b) {
            best = Some(c.number);
        }
    }
    best
}

/// Clamp `playback.next_up_prompt_seconds` to `0..=120`.
pub fn clamp_prompt_seconds(seconds: i64) -> i32 {
    seconds.clamp(0, i64::from(PROMPT_MAX_SECONDS)) as i32
}

/// True when playback moves from `previous` to `position` across `prompt_seconds` before `duration`.
pub fn crosses_prompt_point(
    previous: f64,
    position: f64,
    duration: Option<f64>,
    prompt_seconds: i32,
) -> bool {
    if prompt_seconds <= 0 {
        return false;
    }
    let Some(end) = duration else {
        return false;
    };
    if !end.is_finite() || end <= 0.0 {
        return false;
    }
    let prompt_start = end - f64::from(prompt_seconds);
    previous < prompt_start && position >= prompt_start
}

/// Matches C# `(int)Math.Ceiling(Math.Max(0, end - position))` on x86-64 unchecked arithmetic.
fn remaining_countdown(end: f64, position: f64) -> i32 {
    let diff = end - position;
    let clamped = if diff.is_nan() {
        f64::NAN
    } else if diff > 0.0 {
        diff
    } else {
        0.0
    };
    let ceil = clamped.ceil();
    if ceil.is_nan()
        || !ceil.is_finite()
        || ceil < f64::from(i32::MIN)
        || ceil > f64::from(i32::MAX)
    {
        i32::MIN
    } else {
        ceil as i32
    }
}

impl UpNextState {
    pub const fn new(auto_play: bool) -> Self {
        Self {
            ended_at: 0,
            countdown: 0,
            has_countdown: 0,
            auto_play: auto_play as u8,
            handled: 0,
            dismissed: 0,
            requested: 0,
            visible: 0,
            finished: 0,
            video_ended: 0,
            off: 0,
            _pad: [0; 3],
        }
    }

    pub fn set_countdown(&mut self, value: Option<i32>) {
        match value {
            Some(v) => {
                self.countdown = v;
                self.has_countdown = 1;
            }
            None => {
                self.countdown = 0;
                self.has_countdown = 0;
            }
        }
    }

    pub fn countdown(&self) -> Option<i32> {
        (self.has_countdown != 0).then_some(self.countdown)
    }

    pub fn set_auto_play(
        &mut self,
        value: bool,
        now_ms: i64,
        position: f64,
        duration: Option<f64>,
    ) {
        if (self.auto_play != 0) == value {
            return;
        }
        self.auto_play = u8::from(value);
        if !value {
            self.set_countdown(None);
            return;
        }
        if self.visible == 0 || self.dismissed != 0 {
            return;
        }
        if self.video_ended != 0 {
            self.ended_at = now_ms;
            self.set_countdown(Some(COUNTDOWN_SECONDS));
        } else if self.requested == 0
            && let Some(end) = duration
        {
            self.set_countdown(Some(remaining_countdown(end, position)));
        }
    }

    /// Off, an episode plays to its end and the player closes: the card comes only when the viewer asks for it, and not at
    /// the end (tvOS `closesAtEndInsteadOfNextUp`, Android `skipAutomaticNextUp`). True when a card that opened by itself
    /// closes for that.
    pub fn set_enabled(&mut self, value: bool) -> bool {
        self.off = u8::from(!value);
        let closes = !value && self.visible != 0 && (self.requested == 0 || self.video_ended != 0);
        if closes {
            self.visible = 0;
            self.set_countdown(None);
        }
        closes
    }

    pub fn show_now(&mut self) -> bool {
        if self.visible != 0 {
            return false;
        }
        self.handled = 1;
        self.dismissed = 0;
        self.requested = 1;
        self.visible = 1;
        self.video_ended = 0;
        self.set_countdown(None);
        true
    }

    #[allow(clippy::too_many_arguments)]
    pub fn on_position(
        &mut self,
        previous: f64,
        current: f64,
        duration: Option<f64>,
        credits_start: Option<f64>,
        prompt_seconds: i32,
        seeking: bool,
    ) -> bool {
        if !seeking {
            self.note_credits(current, credits_start);
        }
        if self.handled != 0
            || self.off != 0
            || seeking
            || !crosses_prompt_point(previous, current, duration, prompt_seconds)
        {
            return false;
        }
        self.handled = 1;
        self.visible = 1;
        let cd = if self.auto_play != 0 {
            duration.map(|end| remaining_countdown(end, current))
        } else {
            None
        };
        self.set_countdown(cd);
        true
    }

    pub fn note_credits(&mut self, position: f64, credits_start: Option<f64>) {
        if let Some(credits) = credits_start
            && credits.is_finite()
            && credits > 0.0
            && position >= credits
        {
            self.finished = 1;
        }
    }

    pub fn note_ended(&mut self) {
        self.finished = 1;
    }

    pub fn on_ended(&mut self, now_ms: i64) -> UpNextEnd {
        self.note_ended();
        if self.dismissed != 0 || self.off != 0 {
            return UpNextEnd::Leave;
        }
        if self.visible != 0 && self.video_ended == 0 && self.has_countdown != 0 {
            return UpNextEnd::Advance;
        }
        self.handled = 1;
        self.visible = 1;
        self.video_ended = 1;
        self.ended_at = now_ms;
        self.set_countdown((self.auto_play != 0).then_some(COUNTDOWN_SECONDS));
        UpNextEnd::Show
    }

    pub fn tick(&mut self, now_ms: i64, position: f64, duration: Option<f64>) -> bool {
        if self.visible == 0 || self.has_countdown == 0 {
            return false;
        }
        if self.video_ended != 0 {
            let elapsed_secs = (now_ms.wrapping_sub(self.ended_at) / 1000) as i32;
            let remaining = COUNTDOWN_SECONDS.wrapping_sub(elapsed_secs).max(0);
            self.set_countdown(Some(remaining));
            return remaining == 0;
        }
        if let Some(end) = duration {
            self.set_countdown(Some(remaining_countdown(end, position)));
        }
        false
    }

    pub fn dismiss(&mut self) {
        self.dismissed = 1;
        self.visible = 0;
        self.set_countdown(None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn season(number: i64, episode_count: i64, is_specials: bool) -> SeasonChoiceInfo {
        SeasonChoiceInfo {
            number,
            episode_count,
            is_specials: u8::from(is_specials),
            _pad: [0; 7],
        }
    }

    #[test]
    fn next_in_season_and_first_preserve_tie_order() {
        let eps = [5, 2, 2, 4, 1];
        assert_eq!(first_in_season(&eps), Some(4));
        assert_eq!(next_in_season(&eps, 1), Some(1));
        assert_eq!(next_in_season(&eps, 2), Some(3));
        assert_eq!(next_in_season(&eps, 5), None);
        assert_eq!(first_in_season(&[]), None);
        assert_eq!(next_in_season(&[], 0), None);
    }

    #[test]
    fn next_season_skips_empty_and_specials() {
        let seasons = [
            season(0, 3, true),
            season(1, 0, false),
            season(2, 10, false),
            season(3, 5, true),
            season(5, 8, false),
        ];
        assert_eq!(next_season(&seasons, 0), Some(2));
        assert_eq!(next_season(&seasons, 3), Some(2));
        assert_eq!(next_season(&seasons, 2), Some(5));
        assert_eq!(next_season(&seasons, 5), None);
    }

    #[test]
    fn prompt_clamp_and_crossing_edge_cases() {
        assert_eq!(clamp_prompt_seconds(i64::MIN), 0);
        assert_eq!(clamp_prompt_seconds(0), 0);
        assert_eq!(clamp_prompt_seconds(30), 30);
        assert_eq!(clamp_prompt_seconds(i64::MAX), PROMPT_MAX_SECONDS);

        assert!(!crosses_prompt_point(560.0, 580.0, Some(f64::INFINITY), 30));
        assert!(!crosses_prompt_point(560.0, 580.0, Some(f64::NAN), 30));
        assert!(!crosses_prompt_point(560.0, 580.0, Some(-10.0), 30));
        assert!(crosses_prompt_point(569.9, 570.0, Some(600.0), 30));
        assert!(!crosses_prompt_point(570.0, 571.0, Some(600.0), 30));
    }

    #[test]
    fn state_layout_and_lifecycle() {
        assert_eq!(std::mem::size_of::<UpNextState>(), 24);
        assert_eq!(std::mem::align_of::<UpNextState>(), 8);
        assert_eq!(std::mem::size_of::<SeasonChoiceInfo>(), 24);

        let mut s = UpNextState::new(true);
        assert!(s.show_now());
        assert!(!s.show_now());
        assert_eq!(s.countdown(), None);
        // Crossing after manual show does not start countdown
        assert!(!s.on_position(569.0, 571.0, Some(600.0), Some(560.0), 30, false));
        assert_eq!(s.finished, 1);
        assert_eq!(s.countdown(), None);
        // End still runs 10s countdown
        assert_eq!(s.on_ended(1000), UpNextEnd::Show);
        assert_eq!(s.countdown(), Some(10));
        assert!(!s.tick(6000, 0.0, Some(600.0)));
        assert_eq!(s.countdown(), Some(5));
        assert!(s.tick(11_000, 0.0, Some(600.0)));
        assert_eq!(s.countdown(), Some(0));
    }

    #[test]
    fn off_leaves_at_the_end_and_shows_only_a_card_that_was_asked_for() {
        let mut s = UpNextState::new(false);
        assert!(!s.set_enabled(false));
        assert!(!s.on_position(569.0, 571.0, Some(600.0), Some(560.0), 30, false));
        assert_eq!((s.visible, s.finished), (0, 1));
        assert!(s.show_now());
        assert!(!s.set_enabled(false));
        assert_eq!((s.visible, s.countdown()), (1, None));
        assert_eq!(s.on_ended(1000), UpNextEnd::Leave);

        // The setting is read while a card is up: the one before the end, then the one at the end.
        let mut before = UpNextState::new(true);
        assert!(before.on_position(569.0, 571.0, Some(600.0), None, 30, false));
        let mut ended = UpNextState::new(true);
        assert_eq!(ended.on_ended(1000), UpNextEnd::Show);
        for mut card in [before, ended] {
            assert!(!card.set_enabled(true));
            assert!(card.set_enabled(false));
            assert_eq!((card.visible, card.countdown()), (0, None));
            assert!(!card.tick(60_000, 600.0, Some(600.0)));
        }

        // On again before the point: the card comes as usual.
        let mut again = UpNextState::new(true);
        again.set_enabled(false);
        again.set_enabled(true);
        assert!(again.on_position(569.0, 571.0, Some(600.0), None, 30, false));
    }
}
