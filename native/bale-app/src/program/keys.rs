//! A key's way through the window. Windows gives the key itself, such as a controller's A; the pages and the player also go by
//! what it stands for, which XAML worked out before.
//!
//! One press of Back can come as a key, as a call of the system's, or as both: it is one Back.

use super::focus::Place;
use crate::window::host::Holder;
use crate::window::keys::{Key, is_shoulder};

#[cfg(test)]
mod tests;

const BACKSPACE: i32 = 8;
const ESCAPE: i32 = 27;
const SPACE: i32 = 32;
const PAGE_UP: i32 = 33;
const PAGE_DOWN: i32 = 34;
const LEFT: i32 = 37;
const UP: i32 = 38;
const RIGHT: i32 = 39;
const DOWN: i32 = 40;
const NAVIGATION_ACCEPT: i32 = 142;
const NAVIGATION_CANCEL: i32 = 143;
const GO_BACK: i32 = 166;
const GAMEPAD_A: i32 = 195;
const GAMEPAD_B: i32 = 196;
const LEFT_TRIGGER: i32 = 201;
const RIGHT_TRIGGER: i32 = 202;

/// The keys of a controller that stand for another one: the D-pad and the left stick are the arrows. XAML's own table
/// (RemapVirtualKey.cpp in microsoft/microsoft-ui-xaml), where every other key stands for itself.
const STANDS_FOR: [(i32, i32); 10] = [
    (GAMEPAD_A, SPACE),
    (GAMEPAD_B, ESCAPE),
    (203, UP),
    (204, DOWN),
    (205, LEFT),
    (206, RIGHT),
    (211, UP),
    (212, DOWN),
    (213, RIGHT),
    (214, LEFT),
];

/// A system Back this soon after a Back key did something is the same press, in milliseconds.
const SAME_PRESS: u64 = 500;

/// What a `Windows.System.VirtualKey` stands for.
pub fn stands_for(key: i32) -> i32 {
    let found = STANDS_FOR.iter().find(|(itself, _)| *itself == key);
    found.map_or(key, |(_, other)| *other)
}

/// The controller's B, a remote's Back, and Escape and Backspace.
fn is_back(key: i32) -> bool {
    matches!(
        key,
        GAMEPAD_B | NAVIGATION_CANCEL | GO_BACK | ESCAPE | BACKSPACE
    )
}

/// Bumpers, triggers and Page Up/Down page nothing, but on a page that has a use for them.
fn never_pages(key: i32) -> bool {
    is_shoulder(key) || matches!(key, LEFT_TRIGGER | RIGHT_TRIGGER | PAGE_UP | PAGE_DOWN)
}

/// As Windows gives it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pressed {
    pub key: i32,
    pub is_down: bool,
    /// It was down before this: the viewer holds it.
    pub was_down: bool,
}

impl Pressed {
    fn as_key(self) -> Key {
        Key {
            key: stands_for(self.key),
            original: self.key,
            is_down: self.is_down,
            is_repeat: self.is_down && self.was_down,
        }
    }
}

/// Where the keys go now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Where {
    pub focus: Option<Place>,
    /// Whose the keys are while the pages have the focus.
    pub reads: Holder,
    /// The page on screen, and whether it is a title's.
    pub page: Option<bool>,
}

/// Everybody in the window who may hear of a key.
pub trait Hearers {
    fn place(&self) -> Where;

    /// A key goes down, whoever gets it.
    fn pressed(&mut self);

    /// One page fades into another: the key was meant for the one before.
    fn drops(&mut self, is_back: bool) -> bool;

    /// For the pages, the bar or what is open over them. True: it was of use.
    fn give(&mut self, key: Key) -> bool;

    /// For the player on screen, whatever has the focus. False: there is none, or it leaves the key to that.
    fn give_player(&mut self, key: Key) -> bool;

    /// For the controls of this player, which have the focus.
    fn give_controls(&mut self, player: u64, key: Key) -> bool;

    /// Back. False: nothing has a use for it.
    fn back(&mut self) -> bool;

    fn log(&mut self, line: &str);
}

/// What the keys have done so far.
#[derive(Debug, Default)]
pub struct Keys {
    /// When a Back key last did something. It may be held since.
    used_back_at: Option<u64>,
    is_back_held: bool,
}

impl Keys {
    /// Takes a key through the window. True: somebody had a use for it, and the system does nothing more with it.
    pub fn key(&mut self, pressed: Pressed, now: u64, to: &mut dyn Hearers) -> bool {
        let key = pressed.as_key();
        let is_used = if key.is_down {
            down(key, to)
        } else {
            up(key, to)
        };
        if is_back(key.key) {
            self.note_back(key.is_down, is_used, now);
        }
        is_used
    }

    fn note_back(&mut self, is_down: bool, is_used: bool, now: u64) {
        if is_down {
            self.is_back_held = is_used;
            self.used_back_at = is_used.then_some(now);
        } else if std::mem::take(&mut self.is_back_held) {
            self.used_back_at = Some(now);
        }
    }

    /// Back as the system says it: a TV remote's, or after a key that nobody used. Whatever comes of it, the system does
    /// nothing more: at the root it would close Bale.
    pub fn system_back(&mut self, now: u64, to: &mut dyn Hearers) {
        let is_recent = |at: u64| now.saturating_sub(at) < SAME_PRESS;
        if self.is_back_held || self.used_back_at.is_some_and(is_recent) {
            to.log("back: system, the same press as the key before");
            return;
        }
        // Names the source of an unexpected stop (a remote, HDMI-CEC or a controller).
        to.log("back: system");
        go_back(to);
    }
}

fn down(key: Key, to: &mut dyn Hearers) -> bool {
    to.pressed();
    if to.drops(is_back(key.key)) {
        return true;
    }
    let place = to.place();
    if is_for_layer(place) {
        if to.give(key) || never_pages(key.key) {
            return true;
        }
    } else {
        if to.give_player(for_player(key)) {
            return true;
        }
        if never_pages(key.key) && !(is_shoulder(key.key) && takes_shoulders(place)) {
            return true;
        }
        if give_focused(place, key, to) {
            return true;
        }
    }
    back_key(key, to)
}

fn up(key: Key, to: &mut dyn Hearers) -> bool {
    // A Select let go after a page has come must not press the first thing on it.
    if to.drops(is_back(key.key)) {
        return true;
    }
    let place = to.place();
    if is_for_layer(place) {
        return to.give(key) || never_pages(key.key);
    }
    to.give_player(for_player(key)) || give_focused(place, key, to)
}

/// What is open over the pages has every key, before anything else in the window hears of it.
fn is_for_layer(place: Where) -> bool {
    place.focus == Some(Place::Pages) && place.reads == Holder::Layer
}

/// LB and RB are the page's own keys; elsewhere they do nothing.
fn takes_shoulders(place: Where) -> bool {
    place.focus == Some(Place::Pages) && place.reads == Holder::Page && place.page.is_some()
}

/// Select is a controller's, not the keyboard's Space, which plays and pauses.
fn for_player(key: Key) -> Key {
    let is_select = matches!(key.original, GAMEPAD_A | NAVIGATION_ACCEPT);
    Key {
        key: if is_select { GAMEPAD_A } else { key.key },
        ..key
    }
}

fn give_focused(place: Where, key: Key, to: &mut dyn Hearers) -> bool {
    match place.focus {
        Some(Place::Pages) => to.give(key),
        Some(Place::Controls(player)) => to.give_controls(player, key),
        Some(Place::Player(_)) | None => false,
    }
}

/// Escape, which a controller's B stands for, and Backspace, once nobody else had a use for them.
fn back_key(key: Key, to: &mut dyn Hearers) -> bool {
    if !matches!(key.key, ESCAPE | BACKSPACE) {
        return false;
    }
    // Held, it does nothing more on a page. A title's has always taken it.
    if key.is_repeat && to.place().page == Some(false) {
        return true;
    }
    let (stands_for, itself) = (name(key.key), name(key.original));
    to.log(&format!("back: key={stands_for} original={itself}"));
    go_back(to);
    true
}

fn go_back(to: &mut dyn Hearers) {
    if !to.back() {
        to.log("back: nothing has a use for it");
    }
}

fn name(key: i32) -> &'static str {
    match key {
        BACKSPACE => "Back",
        GAMEPAD_B => "GamepadB",
        _ => "Escape",
    }
}
