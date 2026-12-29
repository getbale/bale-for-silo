//! Up Next: which episode comes after this one, when its card rises, and what its countdown and the end of the film do.
//! As Android's `NextEpisodeResolver.kt`, `NextUpPrompt.kt` (e580e1811) and `TvPlayerViewModel.kt`, and Apple's `c466777f`
//! and `PlayerSettings.swift`.

/// Wall-clock countdown at the end of an episode, in seconds.
pub const COUNTDOWN_SECONDS: i32 = 10;

/// Default prompt lead before the end of the file (`playback.next_up_prompt_seconds`).
pub const PROMPT_DEFAULT_SECONDS: i32 = 30;

/// Maximum contract prompt lead in seconds (`PlayerSettings.swift`).
pub const PROMPT_MAX_SECONDS: i32 = 120;

/// What [`next_season`] needs to know of a season.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SeasonChoiceInfo {
    pub number: i64,
    pub episode_count: i64,
    pub is_specials: bool,
}

/// What the end of the film does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpNextEnd {
    /// Play the next episode now.
    Advance,
    /// Show the card (its countdown, if any, runs from here).
    Show,
    /// Leave the player, as without Up Next.
    Leave,
}

/// The card of one play.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UpNextState {
    ended_at: i64,
    countdown: Option<i32>,
    auto_play: bool,
    /// The prompt point has raised it, or the viewer asked for it: the point does nothing more.
    handled: bool,
    dismissed: bool,
    requested: bool,
    visible: bool,
    finished: bool,
    video_ended: bool,
    /// `playback.next_up_enabled` is off.
    off: bool,
}

/// Index of the next episode in the same season (smallest episode number > `episode_number`). Of two
/// with the same number, the first.
pub fn next_in_season(episode_numbers: &[i64], episode_number: i64) -> Option<usize> {
    let mut best: Option<(usize, i64)> = None;
    for (idx, &num) in episode_numbers.iter().enumerate() {
        if num > episode_number && best.is_none_or(|(_, best_num)| num < best_num) {
            best = Some((idx, num));
        }
    }
    best.map(|(idx, _)| idx)
}

/// Index of the first episode in a season (smallest episode number). Of two with the same number, the
/// first.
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
    let specials = season == 0 || seasons.iter().any(|c| c.number == season && c.is_specials);
    let mut best: Option<i64> = None;
    for c in seasons {
        if c.is_specials || c.number <= 0 || c.episode_count <= 0 {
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

/// Whole seconds until the end, rounded up.
fn remaining_countdown(end: f64, position: f64) -> i32 {
    // What isn't a number becomes 0, as a position past the end does.
    (end - position).max(0.0).ceil() as i32
}

impl UpNextState {
    pub const fn new(auto_play: bool) -> Self {
        Self {
            ended_at: 0,
            countdown: None,
            auto_play,
            handled: false,
            dismissed: false,
            requested: false,
            visible: false,
            finished: false,
            video_ended: false,
            off: false,
        }
    }

    /// The seconds the card shows, or None while nothing counts down.
    pub fn countdown(&self) -> Option<i32> {
        self.countdown
    }

    pub fn auto_play(&self) -> bool {
        self.auto_play
    }

    pub fn is_visible(&self) -> bool {
        self.visible
    }

    /// The viewer has seen it to its credits or its end.
    pub fn is_finished(&self) -> bool {
        self.finished
    }

    /// The card is up because the film is over.
    pub fn has_video_ended(&self) -> bool {
        self.video_ended
    }

    pub fn set_auto_play(
        &mut self,
        value: bool,
        now_ms: i64,
        position: f64,
        duration: Option<f64>,
    ) {
        if self.auto_play == value {
            return;
        }
        self.auto_play = value;
        if !value {
            self.countdown = None;
            return;
        }
        if !self.visible || self.dismissed {
            return;
        }
        if self.video_ended {
            self.ended_at = now_ms;
            self.countdown = Some(COUNTDOWN_SECONDS);
        } else if !self.requested
            && let Some(end) = duration
        {
            self.countdown = Some(remaining_countdown(end, position));
        }
    }

    /// Off, an episode plays to its end and the player closes: the card comes only when the viewer asks for it, and not at
    /// the end (tvOS `closesAtEndInsteadOfNextUp`, Android `skipAutomaticNextUp`). True when a card that opened by itself
    /// closes for that.
    pub fn set_enabled(&mut self, value: bool) -> bool {
        self.off = !value;
        let closes = !value && self.visible && (!self.requested || self.video_ended);
        if closes {
            self.visible = false;
            self.countdown = None;
        }
        closes
    }

    pub fn show_now(&mut self) -> bool {
        if self.visible {
            return false;
        }
        self.handled = true;
        self.dismissed = false;
        self.requested = true;
        self.visible = true;
        self.video_ended = false;
        self.countdown = None;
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
        if self.handled
            || self.off
            || seeking
            || !crosses_prompt_point(previous, current, duration, prompt_seconds)
        {
            return false;
        }
        self.handled = true;
        self.visible = true;
        let cd = if self.auto_play {
            duration.map(|end| remaining_countdown(end, current))
        } else {
            None
        };
        self.countdown = cd;
        true
    }

    pub fn note_credits(&mut self, position: f64, credits_start: Option<f64>) {
        if let Some(credits) = credits_start
            && credits.is_finite()
            && credits > 0.0
            && position >= credits
        {
            self.finished = true;
        }
    }

    /// Whatever comes next, the end closes the player: the viewer has hidden the card, or wants none.
    pub fn closes_at_end(&self) -> bool {
        self.dismissed || self.off
    }

    pub fn note_ended(&mut self) {
        self.finished = true;
    }

    pub fn on_ended(&mut self, now_ms: i64) -> UpNextEnd {
        self.note_ended();
        if self.closes_at_end() {
            return UpNextEnd::Leave;
        }
        if self.visible && !self.video_ended && self.countdown.is_some() {
            return UpNextEnd::Advance;
        }
        self.handled = true;
        self.visible = true;
        self.video_ended = true;
        self.ended_at = now_ms;
        self.countdown = self.auto_play.then_some(COUNTDOWN_SECONDS);
        UpNextEnd::Show
    }

    pub fn tick(&mut self, now_ms: i64, position: f64, duration: Option<f64>) -> bool {
        if !self.visible || self.countdown.is_none() {
            return false;
        }
        if self.video_ended {
            let elapsed_secs = (now_ms.wrapping_sub(self.ended_at) / 1000) as i32;
            let remaining = COUNTDOWN_SECONDS.wrapping_sub(elapsed_secs).max(0);
            self.countdown = Some(remaining);
            return remaining == 0;
        }
        if let Some(end) = duration {
            self.countdown = Some(remaining_countdown(end, position));
        }
        false
    }

    pub fn dismiss(&mut self) {
        self.dismissed = true;
        self.visible = false;
        self.countdown = None;
    }
}

#[cfg(test)]
mod tests;
