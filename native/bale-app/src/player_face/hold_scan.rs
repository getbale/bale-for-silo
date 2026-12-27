//! A trigger that is held (owner's map): let go at once it skips; held, it scans on from where the film is, and letting go
//! seeks there.

use bale_core::playback_input::{HOLD_SCAN_DELAY_MS, HOLD_SCAN_RATE, HoldScanState};

use super::feedback::Label;
use super::{Cx, PlayerFace};

#[derive(Debug)]
pub struct HoldScan {
    state: HoldScanState,
    /// The key whose release ends it.
    key: Option<i32>,
}

impl Default for HoldScan {
    fn default() -> Self {
        Self {
            state: HoldScanState::new(HOLD_SCAN_DELAY_MS, HOLD_SCAN_RATE),
            key: None,
        }
    }
}

impl HoldScan {
    pub fn is_held(&self) -> bool {
        self.state.direction != 0
    }

    /// Where it would land; None until it has lasted a moment.
    pub fn target(&self) -> Option<f64> {
        (self.state.has_target != 0).then_some(self.state.target)
    }

    pub fn is_of(&self, key: i32) -> bool {
        self.key == Some(key)
    }

    pub fn press(&mut self, key: i32, forward: bool, now_ms: i64) {
        self.key = Some(key);
        self.state.press(forward, now_ms);
    }

    fn release(&mut self) -> (bool, Option<f64>) {
        self.key = None;
        let forward = self.state.direction > 0;
        (forward, self.state.release())
    }
}

impl PlayerFace {
    /// Of the tick.
    pub(super) fn update_hold_scan(&mut self, cx: &mut Cx) {
        if !self.hold.is_held() {
            return;
        }
        let facts = cx.facts;
        if !facts.is_open() || facts.is_suspended() || !facts.has_attempt() {
            self.hold.release();
            return;
        }
        let begins = self.hold.target().is_none();
        let state = &mut self.hold.state;
        let Some(target) = state.tick(facts.now_ms, facts.heading(), facts.raw_length()) else {
            return;
        };
        let (word, label) = if state.direction > 0 {
            ("forward", "Fast-forward")
        } else {
            ("back", "Rewind")
        };
        if begins {
            cx.log(format!("player: hold scan {word}"));
        }
        self.feedback.label = Some(Label::Fixed(label));
        self.show_feedback(0, target, cx);
        self.controls.keep_up(facts.now_ms);
        self.update_controls(true, cx);
    }

    /// The trigger was let go.
    pub(super) fn end_hold(&mut self, cx: &mut Cx) {
        match self.hold.release() {
            (_, Some(target)) => self.seek_to(target, cx),
            (forward, None) => self.skip(forward, cx),
        }
    }
}
