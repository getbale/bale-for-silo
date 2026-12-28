//! Keys and Back, for whoever has the focus ([`bale_app::window::keys`]).

use bale_app::navigation::host::Taken;
use bale_app::overlays::host::Ask as LayerAsk;
use bale_app::window::host::Holder;
use bale_app::window::keys::{Goes, Key, is_shoulder};
use ui::input::Press;

use super::{focus, now, with};
use crate::abi::app_abi::{overlays, run};
use crate::abi::{Reply, bale_ui_key};

const ESCAPE: i32 = 27;

/// What became of a key, and with whom.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Done {
    pub whose: Option<Holder>,
    pub reply: Reply,
    /// The page had no use for a release whose press went elsewhere, and didn't get it.
    pub is_dropped: bool,
}

impl Done {
    fn new(whose: Holder, reply: Reply) -> Self {
        Self {
            whose: Some(whose),
            reply,
            is_dropped: false,
        }
    }
}

pub fn key(key: Key) -> Done {
    let nothing = Done {
        whose: None,
        reply: Reply::NotHandled,
        is_dropped: false,
    };
    let goes = with(|window| {
        let holder = window.focus.holder()?;
        Some((holder, window.keys.route(key, holder)))
    });
    let Some((holder, goes)) = goes.flatten() else {
        return nothing;
    };
    match goes {
        Goes::To(press) => match holder {
            Holder::Layer => key_of_layer(press),
            Holder::Bar => key_of_bar(press),
            Holder::Page => key_of_page(press),
        },
        Goes::PressedElsewhere => Done {
            is_dropped: true,
            ..Done::new(holder, Reply::NotHandled)
        },
        Goes::NotTheBars => Done::new(holder, Reply::NotHandled),
    }
}

fn key_of_layer(press: Press) -> Done {
    let is_taken = overlays::guarded(|| overlays::key(press)) == Some(true);
    if is_taken && !is_layer_open() {
        with(|window| window.keys.layer_closed(press, now()));
    }
    let reply = if is_taken {
        Reply::Handled
    } else {
        Reply::NotHandled
    };
    Done::new(Holder::Layer, reply)
}

/// The bar keeps its keys, whatever it does with them.
fn key_of_bar(press: Press) -> Done {
    let handle = with(|window| window.stage.shell()?.handle).flatten();
    if let Some(handle) = handle {
        give(handle, press);
    }
    Done::new(Holder::Bar, Reply::Handled)
}

fn key_of_page(press: Press) -> Done {
    let handle = with(|window| window.stage.page()?.handle).flatten();
    let Some(handle) = handle else {
        return Done::new(Holder::Page, Reply::NotHandled);
    };
    let reply = give(handle, press);
    if matches!(reply, Reply::Handled | Reply::LeaveBack) {
        let is_taken = reply == Reply::Handled;
        with(|window| window.keys.page_did(press, is_taken, now()));
    }
    let reply = match reply {
        Reply::GoBack => {
            super::back();
            Reply::GoBack
        }
        Reply::NotHandled if press.is_down && is_shoulder(press.key) => Reply::Handled,
        reply => reply,
    };
    Done::new(Holder::Page, reply)
}

fn give(handle: u64, press: Press) -> Reply {
    let (is_down, is_repeat) = (i32::from(press.is_down), i32::from(press.is_repeat));
    Reply::of(bale_ui_key(handle, press.key, is_down, is_repeat))
}

// ---- Back without a key, such as a TV remote's

fn is_layer_open() -> bool {
    overlays::guarded(|| overlays::ask(LayerAsk::IsOpen)).is_some_and(|open| open != 0)
}

pub fn layer_takes_back() -> bool {
    overlays::guarded(|| overlays::ask(LayerAsk::Back)).is_some_and(|taken| taken != 0)
        || with(|window| window.keys.layer_used_back(now())) == Some(true)
}

pub fn page_takes_back(app: u64) -> Taken {
    if with(|window| window.keys.page_used_back(now())) == Some(true) {
        return Taken::Yes;
    }
    let handle = with(|window| {
        let page = window.stage.page().filter(|page| page.app == app)?;
        page.handle
    });
    let Some(handle) = handle.flatten().filter(|_| !run::is_failed(app)) else {
        return Taken::IsNotDrawn;
    };
    if with(|window| window.keys.is_leaving()) == Some(true) {
        return Taken::No;
    }
    let press = Press {
        key: ESCAPE,
        is_down: true,
        is_repeat: false,
    };
    if give(handle, press) == Reply::Handled {
        Taken::Yes
    } else {
        Taken::No
    }
}

pub fn page_has_focus() -> bool {
    focus::is_on_page()
}
