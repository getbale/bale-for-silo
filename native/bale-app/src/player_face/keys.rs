//! The keys, in the order in which they are offered: first to the player itself, whatever has the focus, and what it leaves
//! to the drawn layer, to what has the focus there.

use bale_core::playback_input::{KeyAction, TransportDedupState, remote_key_action};

use super::drawing::Pressed;
use super::focus::{Focus, Move};
use super::request::{PillAnswer, Request};
use super::shelf::Tab;
use super::{Cx, PlayerFace};

/// A remote's Select can come as "navigation accept" or as a controller's A, and is the same everywhere (behavior-spec PL-5).
const NAVIGATION_ACCEPT: i32 = 142;
const GAMEPAD_A: i32 = 195;

/// A remote's Play/Pause can come twice, as a key and as a command of the system. So can its Select, by both of its names.
const SAME_PRESS_MS: i64 = 500;

#[derive(Clone, Copy, Debug)]
pub struct Press {
    /// By the number that Windows has for it.
    pub key: i32,
    pub is_down: bool,
    /// Not a repeat.
    pub is_first: bool,
    /// Ctrl, Alt or the Windows key is held.
    pub has_modifier: bool,
}

#[derive(Debug)]
pub struct Keys {
    /// Those that brought something up: their repeats and their release belong to that press.
    handled: Vec<i32>,
    toggles: TransportDedupState,
    /// The Select that was pressed, held or let go last, and when.
    select: Option<(i32, i64)>,
}

impl Default for Keys {
    fn default() -> Self {
        Self {
            handled: Vec::new(),
            toggles: TransportDedupState::new(SAME_PRESS_MS),
            select: None,
        }
    }
}

impl Keys {
    fn has_handled(&self, key: i32) -> bool {
        self.handled.contains(&key)
    }

    fn forget(&mut self, key: i32) {
        self.handled.retain(|handled| *handled != key);
    }

    fn handle(&mut self, key: i32) {
        if !self.has_handled(key) {
            self.handled.push(key);
        }
    }

    /// Whether this begins the same press of Select once more, by its other name.
    fn is_select_again(&mut self, press: Press, now_ms: i64) -> bool {
        if !matches!(press.key, NAVIGATION_ACCEPT | GAMEPAD_A) {
            return false;
        }
        let begins = press.is_down && press.is_first;
        let is_other = |(key, at): (i32, i64)| key != press.key && now_ms - at < SAME_PRESS_MS;
        if begins && self.select.is_some_and(is_other) {
            return true;
        }
        if begins || self.select.is_some_and(|(key, _)| key == press.key) {
            self.select = Some((press.key, now_ms));
        }
        false
    }

    /// The system's Play or Pause. False: the key of the same press was here already.
    pub fn accepts_system_toggle(&mut self, now_ms: i64) -> bool {
        self.toggles.accept_system(now_ms)
    }
}

/// The key that the rules and the drawn controls know for it.
fn known(key: i32) -> i32 {
    if key == NAVIGATION_ACCEPT {
        GAMEPAD_A
    } else {
        key
    }
}

fn needs_the_layer(action: KeyAction) -> bool {
    matches!(
        action,
        KeyAction::Select
            | KeyAction::RevealControls
            | KeyAction::OpenOptions
            | KeyAction::SkipBack
            | KeyAction::SkipForward
            | KeyAction::PreviousChapter
            | KeyAction::NextChapter
    )
}

impl PlayerFace {
    /// True: the player has done something with it, or has swallowed it.
    pub(super) fn player_key(&mut self, press: Press, cx: &mut Cx) -> bool {
        let (key, now_ms) = (press.key, cx.facts.now_ms);
        if !cx.facts.is_open() {
            return false;
        }
        if self.keys.is_select_again(press, now_ms) {
            // To its end it belongs to the press that was here already.
            self.keys.handle(key);
            return true;
        }
        if cx.facts.has_error() && Move::of(key) == Some(Move::Choose) {
            if press.is_down && press.is_first {
                cx.ask(Request::Retry);
            }
            return true;
        }
        if press.is_down {
            self.controls.keep_up(now_ms);
        }
        if press.is_down && press.is_first {
            self.keys.forget(key);
        } else if self.keys.has_handled(key) {
            if !press.is_down {
                self.keys.forget(key);
            }
            return true;
        }
        if !press.is_down && self.hold.is_of(key) {
            self.end_hold(cx);
        }
        let action = self.action_of(press, cx);
        let had_failed = self.layer_has_failed;
        if needs_the_layer(action) {
            if !self.ensure_layer(true, cx) {
                self.keys.handle(key);
                return true;
            }
            // The press brought the layer back, and only shows what is there.
            if had_failed && matches!(action, KeyAction::Select | KeyAction::RevealControls) {
                self.keys.handle(key);
                self.show_what_is_there(cx);
                return true;
            }
        }
        self.act(action, key, cx)
    }

    fn action_of(&self, press: Press, cx: &Cx) -> KeyAction {
        let is_covered = self.controls.is_visible()
            || self.up_next.is_visible
            || self.shelf.is_open()
            || self.quality.kind().is_some();
        let is_clean = !cx.facts.has_error() && (self.layer_has_failed || !is_covered);
        let Press {
            key,
            is_down,
            is_first,
            has_modifier,
        } = press;
        match remote_key_action(known(key), is_down, is_first, is_clean, has_modifier) {
            action @ (KeyAction::None | KeyAction::Stop) => action,
            action if self.start.has_played => action,
            // On the start screen only leaving does something.
            _ => KeyAction::ConsumeOnly,
        }
    }

    fn show_what_is_there(&mut self, cx: &mut Cx) {
        if self.up_next.is_visible {
            self.focus_over_film(Focus::PlayNext, cx);
        } else if !self.focus_quality_pill(cx) {
            self.show_controls("play-pause", cx);
        }
    }

    fn act(&mut self, action: KeyAction, key: i32, cx: &mut Cx) -> bool {
        match action {
            KeyAction::None => return false,
            KeyAction::ConsumeOnly => {}
            KeyAction::PlayPause => {
                // Which way a remote's key comes is logged once for each press.
                cx.log(format!("player: transport key={key} play-pause"));
                if self.keys.toggles.accept_key(cx.facts.now_ms) {
                    cx.ask(Request::Toggle("key"));
                }
            }
            KeyAction::Select => {
                self.keys.handle(key);
                // The skip pill takes it, unless a held trigger has the input.
                let is_offered = self.skip.pill().is_some_and(|pill| pill.takes_focus);
                if self.hold.is_held() || !is_offered || !self.choose_skip_pill(cx) {
                    self.show_controls("play-pause", cx);
                }
            }
            KeyAction::RevealControls => self.show_controls("play-pause", cx),
            KeyAction::OpenOptions if self.shelf.is_open() => self.close_shelf(cx),
            KeyAction::OpenOptions => self.open_shelf(Tab::Info, cx),
            KeyAction::PreviousChapter => self.go_to_chapter(false, cx),
            KeyAction::NextChapter => self.go_to_chapter(true, cx),
            KeyAction::Stop => {
                cx.log(format!("player: transport key={key} stop"));
                self.leave(cx);
            }
            KeyAction::SkipBack => self.hold.press(key, false, cx.facts.now_ms),
            KeyAction::SkipForward => self.hold.press(key, true, cx.facts.now_ms),
        }
        true
    }

    /// A key that the player has left to the drawn layer. The controls go by the key that was `sent`, the rest by the one
    /// that the system made of it.
    pub(super) fn layer_key(&mut self, press: Press, sent: i32, cx: &mut Cx) -> bool {
        let (is_repeat, sent) = (!press.is_first, known(sent));
        if !press.is_down {
            let pressed = cx.drawing.key(sent, false, false);
            return pressed == Pressed::Taken;
        }
        if self.focus != Focus::None {
            let key = Move::of(press.key);
            return key.is_some_and(|key| self.key_over_film(key, is_repeat, cx));
        }
        if self.shelf.is_open() {
            let key = Move::of(press.key);
            return key.is_some_and(|key| self.shelf_key(key, is_repeat, cx));
        }
        match cx.drawing.key(sent, true, is_repeat) {
            Pressed::Taken => true,
            // From the bar to the pill above its end; without one the focus stays.
            Pressed::LeavesUp => {
                if self.skip.is_visible {
                    self.focus_over_film(Focus::SkipPill, cx);
                }
                true
            }
            // The page's Back has it.
            Pressed::LeavesBack | Pressed::NotTaken => false,
        }
    }

    fn key_over_film(&mut self, key: Move, is_repeat: bool, cx: &mut Cx) -> bool {
        if key == Move::Choose {
            if !is_repeat {
                self.choose_over_film(cx);
            }
            return true;
        }
        match self.focus {
            Focus::SkipPill => self.skip_pill_key(key, cx),
            Focus::Primary | Focus::Keep => self.quality_pill_key(key, cx),
            _ => return self.card_key(key, cx),
        }
        true
    }

    fn choose_over_film(&mut self, cx: &mut Cx) {
        match self.focus {
            Focus::None => {}
            Focus::SkipPill => {
                self.choose_skip_pill(cx);
            }
            Focus::Primary => cx.ask(Request::AnswerPill(PillAnswer::Primary)),
            Focus::Keep => cx.ask(Request::AnswerPill(PillAnswer::Keep)),
            Focus::PlayNext => self.advance(cx),
            Focus::Hide => self.dismiss_card(cx),
        }
    }
}
