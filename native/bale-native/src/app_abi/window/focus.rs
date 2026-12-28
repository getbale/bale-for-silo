//! Who has the focus. The host has one element for everything that is drawn here: what comes to it goes on to the page, to the
//! shell's bar, or to what is open over them ([`bale_app::window::focus`]).

use bale_app::host::Told;
use bale_app::navigation::target::Target;
use bale_app::overlays::host::Ask as LayerAsk;
use bale_app::shell::root::Entry;
use bale_app::window::focus::Moved;
use bale_app::window::host::{Ask, Holder};

use super::{ask, later, way, with};
use crate::abi::app_abi::{overlays, run, tell};
use crate::abi::bale_ui_focus;

/// The host's element got the window's focus or lost it.
pub fn element_changed(has_focus: bool) {
    let is_layer_open = with(|window| {
        window.focus.element_changed(has_focus);
        window.focus.is_layer_open()
    });
    #[cfg(feature = "debug-probes")]
    crate::abi::debug_server::notes::element_changed(has_focus);
    if is_layer_open == Some(true) {
        // It may be in the middle of opening or closing.
        later(false, "the layer's focus", settle);
    } else {
        settle();
    }
}

/// What was on screen is about to go.
pub fn screen_leaves() {
    with(|window| window.focus.screen_leaves());
    settle();
}

/// A page has just been drawn, which begins as if it had the focus. One that places it itself has none before it says so.
pub fn page_opened(app: u64, handle: u64) {
    with(|window| window.focus.page_opened());
    if way(|way| way.target(app).is_some_and(Target::places_focus)) == Some(true) {
        run::show_focus(handle);
    }
}

/// The page under the bar goes.
pub fn page_goes() {
    with(|window| window.focus.page_goes());
    settle();
}

/// Something else is on screen, and this of it has the focus. None: the player has its own.
pub fn screen_comes(holder: Option<Holder>) {
    with(|window| {
        window.focus.screen_comes(holder);
        window.keys.page_comes();
    });
    hold_element();
    settle();
}

/// The page or the bar takes the focus, unless something else keeps it.
pub fn take(holder: Holder) {
    if with(|window| window.focus.take(holder)) == Some(true) {
        hold_element();
        settle();
    }
}

/// The same for whichever of the two this is, if it is on screen.
pub fn of(app: u64) {
    if let Some(holder) = holder_of(app) {
        take(holder);
    }
}

fn holder_of(app: u64) -> Option<Holder> {
    let on_screen = with(|window| {
        let is_shell = window.stage.shell().is_some_and(|shell| shell.app == app);
        let is_page = window.stage.page().is_some_and(|page| page.app == app);
        (is_shell, is_page)
    });
    match on_screen? {
        (true, _) => Some(Holder::Bar),
        (_, true) => Some(Holder::Page),
        _ => None,
    }
}

/// Focus comes to a page, which may choose the place for itself.
pub fn enter(app: u64, entry: Entry) {
    let is_again = match entry {
        Entry::Again => Some(false),
        Entry::AgainAsFallback => Some(true),
        Entry::Down | Entry::Restore => None,
    };
    if let Some(fallback) = is_again {
        tell(app, Told::Reenter { fallback });
    }
    let places_focus = way(|way| way.target(app).is_some_and(Target::places_focus));
    if places_focus != Some(true) {
        of(app);
    } else if with(|window| window.focus.is_layer_open()) == Some(false) {
        tell(
            app,
            match entry {
                Entry::Down => Told::Entered,
                _ => Told::RestoreFocus,
            },
        );
    }
}

/// The host's element has the window's focus from now on, unless it has it or the player is to keep it.
fn hold_element() {
    let is_elsewhere =
        with(|window| window.focus.holder().is_some() && !window.focus.has_element());
    if is_elsewhere == Some(true) {
        ask(&Ask::TakeFocus);
    }
}

/// Tells whoever has the focus now, after whoever had it.
fn settle() {
    let moved = with(|window| {
        let holder = window.focus.holder();
        let is_read = holder.is_some() && window.reads != holder;
        if is_read {
            window.reads = holder;
        }
        (window.focus.settle(), holder.filter(|_| is_read))
    });
    let Some((Moved { from, to }, reads)) = moved else {
        return;
    };
    if let Some(whose) = reads {
        ask(&Ask::Reads { whose });
    }
    if let Some(from) = from {
        hears(from, false);
    }
    if let Some(to) = to {
        hears(to, true);
    }
}

fn hears(holder: Holder, has_focus: bool) {
    let handle = with(|window| match holder {
        Holder::Page => window.stage.page()?.handle,
        // Also as it fades out: it goes to rest.
        Holder::Bar => {
            window
                .stage
                .shell()
                .or(window.stage.leaving_shell())?
                .handle
        }
        Holder::Layer => None,
    });
    match (holder, handle.flatten()) {
        (Holder::Layer, _) => {
            overlays::guarded(|| overlays::ask(LayerAsk::HasFocus { has_focus }));
        }
        (_, Some(handle)) => _ = bale_ui_focus(handle, i32::from(has_focus)),
        _ => {}
    }
}

// ---- What is open over the pages

/// It has the focus and every key from now on. The host has heard of it.
pub fn layer_opens() {
    if with(|window| window.focus.open_layer()).is_some() {
        hold_element();
        // It is in the middle of opening.
        later(false, "the layer's focus", settle);
    }
}

/// What had the focus before has it again.
pub fn layer_closes() {
    if with(|window| window.focus.close_layer()) != Some(true) {
        return;
    }
    if with(|window| window.focus.holder()).flatten() == Some(Holder::Bar) {
        // The shell hears first what became of its question, which says where in the bar the focus goes.
        later(false, "the bar's focus", settle);
    } else {
        settle();
    }
}

pub fn is_on_page() -> bool {
    with(|window| window.focus.owner()) == Some(Some(Holder::Page))
}
