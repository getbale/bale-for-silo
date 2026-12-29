//! The players' coming and going. When that is, is `bale_app::window`'s to say. Two are there while the next episode's fades in
//! and the one before still fades out.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::{Rc, Weak};

use bale_app::navigation::Event;
use bale_app::player_host::Opening;
use bale_app::program::leaves::Waiting;
use bale_app::program::player_place::Part;
use bale_app::window::keys::Key;
use bale_native::program::player::{self as visits, Press};
use bale_native::program::{console, window as pages};
use windows::System::VirtualKey;
use windows::UI::Core::{CoreVirtualKeyStates, CoreWindow};
use windows_core::Interface;

use crate::player::{Player, panel};
use crate::window::{Size, Window, tell, window};
use crate::{host, log, thread};

thread_local! {
    /// Every visit that isn't over, also those that left the screen: a film still closes, and the TV's mode is still restored.
    static VISITS: RefCell<HashMap<u64, Weak<Player>>> = RefCell::default();
}

/// None: its visit is over.
pub fn with_number(number: u64) -> Option<Rc<Player>> {
    VISITS.with_borrow(|visits| visits.get(&number).and_then(Weak::upgrade))
}

/// The one on screen, and those that still fade out.
pub fn on_screen() -> Vec<Rc<Player>> {
    let Some(window) = window() else {
        return Vec::new();
    };
    let current = window.current_player.borrow().clone();
    let left = window.fading_players.borrow().iter().cloned().collect();
    [left, current.into_iter().collect::<Vec<_>>()].concat()
}

fn current() -> Option<Rc<Player>> {
    window().and_then(|window| window.current_player.borrow().clone())
}

// ---- Coming and going

pub fn comes(window: &Rc<Window>) {
    let made = Player::new(window).and_then(|player| {
        window.player.Children()?.InsertAtTop(&player.visual)?;
        Ok(Rc::new(player))
    });
    let opened = made.map_err(|error| error.code().0).and_then(|player| {
        // It has the place even when nothing opens in it: the window takes it away again.
        window.current_player.replace(Some(Rc::clone(&player)));
        open(window, &player)
    });
    match opened {
        Ok(Some(number)) => {
            window.focus.borrow_mut().player_comes(number);
            // Whatever the window still says in this turn comes first.
            thread::post("the player", move || is_there(number));
        }
        Ok(None) => {
            log::write("the window: player: no player was made ready");
            tell(Event::PlayerLeft);
        }
        Err(hr) => {
            log::failed_with("the window: player", hr);
            tell(Event::PlayerLeft);
        }
    }
}

fn open(window: &Window, player: &Rc<Player>) -> Result<Option<u64>, i32> {
    let size = window.size();
    if let Some(size) = size {
        player.lay_out(size);
    }
    let opening = Opening {
        clock: console::clock(),
    };
    let host: Rc<Player> = Rc::clone(player);
    let subtitles = player.part(Part::Subtitles).clone();
    let size = size.map_or_else(Default::default, panel);
    let number = visits::open(opening, host, subtitles, size)?;
    if let Some(number) = number {
        player.opened(number);
        VISITS.with_borrow_mut(|visits| {
            visits.retain(|_, player| player.strong_count() > 0);
            visits.insert(number, Rc::downgrade(player));
        });
    }
    Ok(number)
}

/// The place is laid out: the film starts, and the place fades in.
fn is_there(number: u64) {
    let is_current = || current().filter(|player| player.number() == Some(number));
    let (Some(window), Some(player)) = (window(), is_current()) else {
        return;
    };
    window.focus.borrow_mut().player_is_there();
    host::settle_focus(&window);
    _ = visits::loaded(number);
    // It may have failed at once, and be gone again.
    if is_current().is_none() {
        return;
    }
    if let Some(visual) = log::or_say("the window: player", player.visual.cast())
        && let Err(hr) = pages::player_is_there(visual)
    {
        log::failed_with("the window: player", hr);
    }
}

/// Something else is on screen from now on, and it fades out under that.
pub fn leaves(window: &Window) {
    let Some(player) = window.current_player.take() else {
        return;
    };
    player.is_left.set(true);
    window.focus.borrow_mut().player_leaves();
    let moved = || {
        window.player.Children()?.Remove(&player.visual)?;
        window.left_players.Children()?.InsertAtTop(&player.visual)
    };
    log::or_say("the window: the player leaves", moved());
    window.fading_players.borrow_mut().push_back(player);
}

/// The first to be left has faded out.
pub fn is_gone(window: &Rc<Window>) {
    let Some(player) = window.fading_players.borrow_mut().pop_front() else {
        return;
    };
    let removed = window
        .left_players
        .Children()
        .and_then(|left| left.Remove(&player.visual));
    log::or_say("the window: the player is gone", removed);
    if let Some(number) = player.number() {
        window.focus.borrow_mut().player_is_gone(number);
        host::settle_focus(window);
        _ = visits::left(number);
    }
}

pub fn resized(size: Size) {
    for player in on_screen() {
        player.resize(size);
    }
}

// ---- The keys

/// For the player on screen, whatever has the focus.
pub fn key(key: Key) -> bool {
    let number = current().and_then(|player| player.number());
    number.is_some_and(|number| {
        visits::key(number, press(key), has_modifier()) || is_for_statistics(number, key)
    })
}

#[cfg(feature = "debug-probes")]
use bale_native::program::debug::pane_key as is_for_statistics;

#[cfg(not(feature = "debug-probes"))]
fn is_for_statistics(_: u64, _: Key) -> bool {
    false
}

/// For its controls, which have the focus.
pub fn key_in_controls(player: u64, key: Key) -> bool {
    visits::key_in_controls(player, press(key))
}

fn press(key: Key) -> Press {
    Press {
        key: key.key,
        original: key.original,
        is_down: key.is_down,
        is_first: key.is_down && !key.is_repeat,
    }
}

/// Control, Alt or the Windows key is held.
fn has_modifier() -> bool {
    let Ok(core) = CoreWindow::GetForCurrentThread() else {
        return false;
    };
    let keys = [
        VirtualKey::Control,
        VirtualKey::Menu,
        VirtualKey::LeftWindows,
        VirtualKey::RightWindows,
    ];
    keys.into_iter().any(|key| {
        core.GetKeyState(key)
            .is_ok_and(|state| state.contains(CoreVirtualKeyStates::Down))
    })
}

// ---- The app's life

/// The film closes first; `waiting` goes when it has, or now when there is none.
pub fn suspending(waiting: Waiting) {
    let Some(player) = current() else {
        return;
    };
    let Some(number) = player.number() else {
        return;
    };
    player.waits.borrow_mut().push(waiting);
    if visits::suspend(number).is_err() {
        player.finish_suspends();
    }
}

pub fn resuming() {
    if let Some(number) = current().and_then(|player| player.number()) {
        _ = visits::resume(number, pages::is_away());
    }
}
