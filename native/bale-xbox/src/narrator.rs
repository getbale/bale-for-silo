//! What Narrator finds in the window, and what it hears. Which, `bale_app::program::narrator` says; `ui::win::narrator` has the
//! calls of UI Automation. Nothing is done here before a screen reader asks.

use std::cell::RefCell;

use bale_app::program::narrator::{Hears, Narrator, Said, can_focus};
use bale_native::program::window as pages;
use ui::win::narrator::{self as system, Drawer, Event};
use windows::UI::Core::CoreWindow;
use windows_core::{Error, IInspectable, Result};

use crate::thread;

thread_local! {
    static NARRATOR: RefCell<Narrator> = RefCell::default();
}

const DRAWN: Drawer = Drawer {
    publish: publish_now,
    can_focus,
    // The keys do that, as in the app in C#.
    can_press: |_| false,
    go_to: |_, _| {},
    set_text: |_, text| {
        if let Some(page) = pages::read(|reading| reading.page()).flatten() {
            pages::type_in_page(page, text.to_owned());
        }
    },
};

/// For the window's `AutomationProviderRequested`.
pub fn provider(core: &CoreWindow) -> Result<IInspectable> {
    let ui = thread::ui().ok_or_else(Error::empty)?;
    system::provider(core, &ui, DRAWN)
}

fn publish_now() {
    let tree = pages::read(|reading| NARRATOR.with_borrow(|narrator| narrator.tree(reading)));
    if let Some(tree) = tree {
        system::replace(tree);
    }
}

/// After [`bale_app::reading`] heard it, and before anything is done about it.
pub fn hears(said: Said<'_>) {
    if !system::wanted() || !Narrator::follows(said) {
        return;
    }
    let heard = pages::read(|reading| {
        NARRATOR.with_borrow_mut(|narrator| (narrator.hear(reading, said), narrator.tree(reading)))
    });
    let Some((heard, tree)) = heard else {
        return;
    };
    system::replace(tree);
    let events: Vec<_> = heard.into_iter().map(event).collect();
    system::tell(&events);
}

fn event(heard: Hears) -> Event {
    match heard {
        Hears::Focus(id) => Event::Focus(id),
        Hears::Text { id, before, after } => Event::Text { id, before, after },
        Hears::Live(id) => Event::Live(id),
    }
}
