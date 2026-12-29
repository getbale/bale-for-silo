//! What is above the page on screen: its own bar with Back (`bale_app::back_bar`), or the shell's bar. The page has the host's
//! focus for both, and hears that it went while Back has it.

use std::path::Path;

use bale_app::back_bar::{BackBar, Taken};
use bale_app::host::{Attach, Request, Told};
use bale_app::overlays::{Bar, Room};
use ui::bar_content;
use ui::input::Action;
use ui::win::{backbar, shell};
use windows::UI::Composition::ContainerVisual;

use super::over_page;
use super::run::{self, Common, Shown};
use crate::Reply;
use crate::app_log;
use crate::drawn_page::Place;

/// Gives a page that has just come on screen its bar, unless the shell's is over it. `place`: over the page, for the bar.
pub fn give_bar(
    app: u64,
    attach: &Attach,
    place: &ContainerVisual,
    window: (f32, f32),
    fonts: &Path,
) {
    let own = run::with(app, |page| page.own_bar()).flatten();
    let bar = match own {
        Some(has_back) => BackBar::of_its_own(has_back),
        None if attach.is_under_shell => return,
        None => BackBar::over_the_shell(),
    };
    run::shown(app, |shown| shown.bar = Some(bar));
    // Without a drawn bar, Back works all the same (ST-6). The page's next visit tries again.
    if let Err(error) = backbar::open(place, window, fonts) {
        app_log::failed("no back bar", &error);
    }
    backbar::set(bar.drawn());
}

/// Changes the bar of the page on screen, if it has one, and draws what became of it.
fn change<T>(app: u64, change: impl FnOnce(&mut BackBar) -> T) -> Option<T> {
    let (done, bar) = run::shown(app, |shown| {
        let bar = shown.bar.as_mut()?;
        let done = change(bar);
        Some((done, *bar))
    })??;
    backbar::set(bar.drawn());
    Some(done)
}

/// The page says whether it has Back ([`Request::BackButton`]).
pub fn show_back(app: u64, is_shown: bool) {
    if change(app, |bar| bar.show_back(is_shown)) == Some(true) {
        focus_page(app);
    }
}

/// The viewer goes up from the top of the page, or nothing on it takes the focus. False: it isn't one of the app's pages.
pub fn go_above(handle: u64) -> bool {
    let Some(app) = run::app_of(handle) else {
        return false;
    };
    run::guarded(app, || of_page(app));
    true
}

/// [`go_above`] for a page by its number.
pub fn of_page(app: u64) {
    let has_bar = run::shown(app, |shown| {
        let is_open_page = shown.place == Place::Page && !shown.is_left;
        is_open_page.then_some(shown.bar.is_some())
    });
    match has_bar.flatten() {
        Some(true) => {
            if change(app, BackBar::enter) == Some(true) {
                run::focus_moved(app, false);
                if !run::has_host_focus(app) {
                    run::say(app, Request::FocusPage);
                }
                say_back(app);
            }
        }
        Some(false) => leave_for_the_shell(),
        None => {}
    }
}

/// For a screen reader.
fn say_back(app: u64) {
    let name = bar_content::BACK.to_owned();
    run::say(app, Request::Focused { index: None, name });
}

fn leave_for_the_shell() {
    if let Some(shell) = on_screen(Place::Shell) {
        run::tell(shell, Common::Told(Told::LeftUp));
    }
}

/// What is on screen at a place, unless the viewer has left it.
fn on_screen(place: Place) -> Option<u64> {
    run::first_shown(|shown| shown.place == place && !shown.is_left)
}

/// The page has the focus again, where it had it before Back.
fn focus_page(app: u64) {
    if over_page::takes_focus(app) {
        return;
    }
    run::focus_moved(app, true);
    run::repeat_focus(app);
}

/// The host's focus came or went. True: that is about Back or a Retry over the page alone, and the page hears nothing.
pub fn takes_focus_of_host(app: u64, has_focus: bool) -> bool {
    if !has_focus {
        // The page knows already that it has none.
        let had_focus = [leave_back(app), over_page::loses_focus(app)];
        return had_focus.contains(&true);
    }
    // It was on the way here as the viewer went up.
    let is_on_back = run::shown(app, |shown| shown.bar.is_some_and(|bar| bar.has_focus()));
    if is_on_back != Some(true) {
        return over_page::takes_focus(app);
    }
    say_back(app);
    true
}

/// The page takes the focus, wherever it is. False: Back didn't have it.
pub fn leave_back(app: u64) -> bool {
    change(app, BackBar::leave) == Some(true)
}

/// A key while Back has the focus. None: it doesn't, or the key is the page's.
pub fn key_of_back(handle: u64, key: i32, is_down: bool, is_repeat: bool) -> Option<Reply> {
    let app = run::app_of(handle)?;
    let has_focus = |shown: &mut Shown| shown.bar.is_some_and(|bar| bar.has_focus());
    if run::shown(app, has_focus) != Some(true) {
        return None;
    }
    let action = Action::from_key(key);
    if !is_down {
        // Its press wasn't the page's, or began there and is over with the focus.
        return (action != Some(Action::Back)).then_some(Reply::Handled);
    }
    let Some(action) = action else {
        return Some(Reply::NotHandled);
    };
    match change(app, |bar| bar.key(action, is_repeat))? {
        Taken::Nothing => Some(Reply::Handled),
        Taken::ToPage => {
            run::guarded(app, || focus_page(app));
            Some(Reply::Handled)
        }
        Taken::GoesBack => Some(Reply::GoBack),
        Taken::Pages => None,
    }
}

/// Where a toast goes: beside the bar of what the viewer looks at. None: it has none.
pub fn toast_room() -> Option<Room> {
    let own = on_screen(Place::Page).and_then(|app| run::shown(app, |shown| shown.bar)?);
    let (bar, (control, limit)) = match own {
        Some(bar) => (Bar::Back, backbar::toast_room().filter(|_| bar.has_room())?),
        None => {
            on_screen(Place::Shell)?;
            let room = shell::with("toast room", |view| Ok(view.toast_room()));
            (Bar::Shell, room.flatten()?)
        }
    };
    Some(Room {
        bar,
        control,
        limit,
    })
}
