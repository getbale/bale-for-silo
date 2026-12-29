//! What the window and the player do, for the history ([`bale_app::debug_server::notes`]) and for the count of the pages' pictures.
//! On the window's thread.

use std::cell::RefCell;

use bale_app::debug_server::artwork_loads::ArtworkLoads;
use bale_app::debug_server::notes::{self, KeyNote, Notes, PageNote};
use bale_app::host::Request;
use bale_app::program::narrator::{Narrator, Said};
use bale_app::reading::Part;
use bale_app::window::host::{Ask, Holder};
use bale_app::window::keys::Key;
use bale_core::picture_folder;
use ui::win::ms_since_process_start;

use super::{note, screen};
use crate::app_log;
use crate::pages::window::reads;
use crate::pages::window::shown;
use crate::player::prepared;

thread_local! {
    static NOTES: RefCell<Notes> = RefCell::default();
    static LOADS: RefCell<ArtworkLoads> = RefCell::default();
    /// Hears what the program's own hears, whether Narrator is on or not.
    static NARRATOR: RefCell<Narrator> = RefCell::default();
}

fn now() -> u64 {
    ms_since_process_start() as u64
}

/// Before the host hears of it.
pub fn window_asks(ask: &Ask) {
    match ask {
        Ask::Attach { page, kind } => {
            let description = if *kind == "title" {
                screen::description(*page)
            } else {
                String::new()
            };
            let page = |notes: &mut Notes| notes.page(*page, kind, &description, now());
            comes(NOTES.with_borrow_mut(page));
        }
        Ask::PlayerComes => {
            if let Some(page) = prepared::plays(notes::player) {
                comes(page);
            }
        }
        Ask::Reads { whose } => focus(*whose == Holder::Bar, "RustGridHost"),
        Ask::Request {
            page,
            is_on_screen: true,
            request: Request::Focused { .. } | Request::FocusedCard { .. },
            ..
        } => settings_focus(*page),
        _ => {}
    }
}

/// The fade that was going on is over.
pub fn settled() {
    if let Some(line) = NOTES.with_borrow_mut(|notes| notes.settled(now())) {
        app_log::info(&line);
    }
}

fn comes(page: PageNote) {
    let stats = picture_folder::stats();
    LOADS.with_borrow_mut(|loads| loads.begin(page.load, stats.as_deref()));
    note("page", &page.entry);
}

/// Where pages with rows put the focus, which is worth following.
fn settings_focus(page: u64) {
    let kind = shown::shown().and_then(|shown| shown.kind);
    if matches!(
        kind.as_deref(),
        Some("settings" | "home-sections" | "accounts")
    ) {
        let description = screen::description(page);
        note("focus", &description);
        app_log::info(&format!("Focus: {description}"));
    }
}

/// The element that has the pages got the window's focus, or lost it.
pub fn element_changed(has_focus: bool) {
    let part = reads::read(|reading| reading.part());
    if has_focus {
        if part == Some(Part::Bar) {
            focus(true, "");
        }
        return;
    }
    focus(
        false,
        match part {
            Some(Part::Player) => "PlayerPage",
            Some(Part::Controls) => "RustGridHost",
            _ => "nothing",
        },
    );
}

/// What Narrator would hear, once the window's [`Reading`](bale_app::reading::Reading) knows of it.
pub fn narrator_hears(said: Said<'_>) {
    if !Narrator::follows(said) {
        return;
    }
    let heard = reads::read(|reading| {
        NARRATOR.with_borrow_mut(|narrator| {
            let heard = narrator.hear(reading, said);
            notes::narrator(&narrator.tree(reading), &heard)
        })
    });
    for entry in heard.into_iter().flatten() {
        note("narrator", &entry);
    }
}

fn focus(is_in_bar: bool, element: &str) {
    if let Some(entry) = NOTES.with_borrow_mut(|notes| notes.focus(is_in_bar, element)) {
        note("focus", &entry);
    }
}

/// A key and what became of it.
pub fn key(key: Key, whose: Option<Holder>, reply: i32, was_dropped: bool) {
    if key.is_repeat {
        return;
    }
    let shell = shown::shown().and_then(|shown| shown.shell);
    let shell = shell.map(screen::description).unwrap_or_default();
    let entry = notes::key(KeyNote {
        whose,
        key: key.key,
        original: key.original,
        is_down: key.is_down,
        was_dropped,
        reply,
        bar: &screen::shell_focus(&shell),
    });
    if let Some(entry) = entry {
        note("key", &entry);
    }
}

/// A key that came to the player's controls.
pub fn controls_key(original: i32, is_down: bool, is_taken: bool) {
    note("key", &notes::controls_key(original, is_down, is_taken));
}

/// Back. `how`: from the system, or by which key.
pub fn back(how: &str) {
    note(
        "back",
        &format!("{how} page={}", screen::look(false).name()),
    );
}

pub fn artwork_loads(clears: bool) -> String {
    if clears {
        picture_folder::clear();
        return LOADS.with_borrow_mut(ArtworkLoads::clear).to_owned();
    }
    let stats = picture_folder::stats();
    LOADS.with_borrow(|loads| loads.describe(stats.as_deref()))
}
