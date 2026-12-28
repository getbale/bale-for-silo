//! From one screen to the next, and from one page under the shell's bar to the next (behavior-spec TM-6). Before what comes is
//! seen, focus is where it is to be: a turn of this thread after it was opened, when what it asked for in opening is done. What
//! the viewer comes back to waits a moment longer for its pictures.

use std::time::Duration;

use bale_app::host::Told;
use bale_app::navigation::Event;
use bale_app::navigation::target::Target;
use bale_app::shell::root::Entry;
#[cfg(feature = "debug-probes")]
use bale_app::window::host::Ask;
use bale_app::window::host::Holder;
use ui::win::page_fade;
use windows::UI::Composition::CompositionScopedBatch;

#[cfg(feature = "debug-probes")]
use super::ask;
use super::{focus, ground, happen, is_failure, later, now, screens, way, with};
use crate::abi::app_abi::{tell, timers::Waiting};
use crate::abi::{is_artwork_pending, player};

/// How long what comes back may wait for its pictures, in milliseconds, and how often they are looked at.
const PICTURES: u64 = 500;
const LOOK_AGAIN: Duration = Duration::from_millis(16);

#[derive(Default)]
struct Fade {
    /// Counts them: what an earlier one still had to do counts for nothing.
    number: u64,
    is_on: bool,
    batch: Option<CompositionScopedBatch>,
    /// The next look at the pictures.
    waiting: Option<Waiting>,
}

#[derive(Default)]
pub struct Fades {
    screen: Fade,
    page: Fade,
}

impl Fades {
    fn of(&mut self, is_under_bar: bool) -> &mut Fade {
        if is_under_bar {
            &mut self.page
        } else {
            &mut self.screen
        }
    }
}

fn is_on(is_under_bar: bool, number: u64) -> bool {
    let is_on = with(|window| {
        let fade = window.fades.of(is_under_bar);
        fade.is_on && fade.number == number
    });
    is_on == Some(true)
}

fn start(is_under_bar: bool) -> Option<u64> {
    with(|window| {
        let fade = window.fades.of(is_under_bar);
        fade.number += 1;
        fade.is_on = true;
        fade.number
    })
}

// ---- What is done before it is seen

/// What is on screen now fades in, and the screen before out.
pub fn begin(is_under_bar: bool, is_back: bool) {
    let Some(number) = start(is_under_bar) else {
        return;
    };
    // The player says itself when it can be seen (`player_is_there`).
    if with(|window| window.stage.has_player()) == Some(true) {
        return;
    }
    later(true, "a page that comes", move || {
        if !is_on(is_under_bar, number) {
            return;
        }
        if is_back {
            restore_focus();
        }
        later(true, "a page that comes", move || {
            see(is_under_bar, number, is_back.then(now));
        });
    });
}

/// The same for the page under the bar. It takes the focus from the bar as it comes, after what the shell asked for beside it.
/// `has_fade` false: there was no page before it.
pub fn begin_under_bar(has_fade: bool) {
    let page = with(|window| window.stage.page().map(|page| page.app)).flatten();
    let number = if has_fade { start(true) } else { None };
    later(true, "a page under the bar", move || {
        let is_there = with(|window| window.stage.page().map(|page| page.app)).flatten() == page;
        if let Some(app) = page.filter(|_| is_there) {
            arrive(app);
        }
        if let Some(number) = number {
            later(true, "a page under the bar", move || {
                see(true, number, None)
            });
        }
    });
}

fn arrive(app: u64) {
    let places_focus = way(|way| way.target(app).is_some_and(Target::places_focus));
    let is_nobodys = with(|window| window.focus.holder().is_none()) == Some(true);
    if places_focus != Some(true) || is_nobodys {
        focus::take(Holder::Page);
    }
}

/// Focus goes where it was when the viewer left what is on screen now.
fn restore_focus() {
    let on_screen = with(|window| {
        let shell = window.stage.shell().map(|shell| shell.app);
        (shell, window.stage.page().map(|page| page.app))
    });
    match on_screen {
        Some((Some(shell), _)) => tell(shell, Told::RestoreFocus),
        Some((None, Some(page))) => focus::enter(page, Entry::Restore),
        _ => {}
    }
}

/// `since`: when the viewer came back to it, if that is what it is.
fn see(is_under_bar: bool, number: u64, since: Option<u64>) {
    if !is_on(is_under_bar, number) {
        return;
    }
    if since.is_some_and(|since| now() - since < PICTURES) && has_pending_pictures() {
        let waits = with(|window| {
            let fade = window.fades.of(is_under_bar);
            let again = move || _ = super::guarded("a fade", || see(is_under_bar, number, since));
            let mut waiting = match fade.waiting.take() {
                Some(waiting) => waiting,
                None => Waiting::new(again)?,
            };
            waiting.start(number, LOOK_AGAIN)?;
            fade.waiting = Some(waiting);
            windows_core::Result::Ok(())
        });
        if waits.is_some_and(|waits| !is_failure("a fade doesn't wait", waits)) {
            return;
        }
    }
    let begun = with(|window| {
        let (incoming, outgoing) = window.stage.fading(is_under_bar);
        let over = move || _ = super::guarded("a fade's end", || is_over(is_under_bar, number));
        let compositor = &window.compositor;
        let batch = page_fade::start(compositor, incoming.as_ref(), outgoing.as_ref(), over)?;
        window.fades.of(is_under_bar).batch = Some(batch);
        windows_core::Result::Ok(())
    });
    if begun.is_some_and(|begun| is_failure("no fade", begun)) {
        is_over(is_under_bar, number);
    }
}

fn has_pending_pictures() -> bool {
    let page = with(|window| window.stage.page()?.handle).flatten();
    page.is_some_and(is_artwork_pending)
}

/// The player that was opened can be seen: what the host draws it in fades with the rest.
pub fn player_is_there(visual: windows::UI::Composition::Visual) {
    let number = with(|window| {
        let is_there = window.stage.set_player(visual);
        (is_there && window.fades.screen.is_on).then_some(window.fades.screen.number)
    });
    if let Some(number) = number.flatten() {
        later(true, "the player", move || see(false, number, None));
    }
}

// ---- Its end

fn is_over(is_under_bar: bool, number: u64) {
    if is_on(is_under_bar, number) {
        end(is_under_bar);
        happen(Event::Faded { is_under_bar });
    }
}

/// What came is there, and what left is gone, whether or not the fade was over.
pub fn end(is_under_bar: bool) {
    let was_on = with(|window| {
        let fade = window.fades.of(is_under_bar);
        fade.batch = None;
        fade.waiting = None;
        std::mem::take(&mut fade.is_on)
    });
    if is_under_bar {
        let ended = with(|window| match window.stage.shell_mut() {
            Some(shell) => shell.end_leaving().map(drop),
            None => Ok(()),
        });
        is_failure("the end of a page", ended.unwrap_or(Ok(())));
    } else {
        let ended = with(|window| window.stage.end_leaving());
        match ended {
            Some(Ok(Some(left))) => screens::end(left),
            Some(Err(error)) => _ = is_failure("the end of a screen", Err(error)),
            _ => {}
        }
    }
    ground::show();
    let is_settled = with(|window| !window.fades.screen.is_on && !window.fades.page.is_on);
    if was_on == Some(true) && is_settled == Some(true) {
        player::settled();
        #[cfg(feature = "debug-probes")]
        ask(&Ask::Settled);
    }
}

pub fn end_all() {
    end(true);
    end(false);
}

/// The app leaves the foreground: nothing is left half way.
pub fn cut_short() {
    for is_under_bar in [true, false] {
        let is_on = with(|window| window.fades.of(is_under_bar).is_on);
        if is_on == Some(true) {
            end(is_under_bar);
            happen(Event::Faded { is_under_bar });
        }
    }
}
