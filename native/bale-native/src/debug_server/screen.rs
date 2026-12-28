//! What is on screen now ([`bale_app::debug_server::screen`]), from the window, what is open over it and the player. On the
//! window's thread.

use bale_app::debug_server::screen::{Focus, Open, Place, Screen};
use bale_app::reading::{Part, Reading, lines};
use bale_core::app_session;
use serde_json::Value;

use crate::abi::app_abi::window::reads;
use crate::abi::app_abi::window::shown::{self, Shown};
use crate::abi::app_abi::{overlays, run};
use crate::abi::player;

pub fn look(with_rows: bool) -> Screen {
    Screen {
        player: player::shown(with_rows),
        names: reads::read(|reading| lines(&reading.tree())).unwrap_or_default(),
        ..outline()
    }
}

/// Without what the player says and the names of what is on screen, which take more to read.
pub fn outline() -> Screen {
    let window = shown::shown().unwrap_or_default();
    let shell = window.shell.map(description);
    let place = place(&window);
    let focus = |reading: &Reading| focus(reading, place, window.has_focus, shell.as_deref());
    Screen {
        place,
        page: window.page.map(description).unwrap_or_default(),
        is_home: window.kind.as_deref() == Some("home"),
        is_fading: window.is_fading,
        server_version: app_session::here().and_then(|app| app.known().server_version),
        open: open(&serde_json::from_str(&overlays::describe()).unwrap_or_default()),
        focus: reads::read(focus).unwrap_or_default(),
        shell,
        ..Screen::default()
    }
}

pub fn place(window: &Shown) -> Place {
    if window.has_player {
        if player::is_there() {
            Place::Player
        } else {
            Place::SampleHome
        }
    } else if window.page.is_some() {
        Place::Page
    } else if window.shell.is_some() {
        Place::Shell
    } else {
        Place::Nothing
    }
}

/// What a page says of itself; nothing while it is at work.
pub fn description(app: u64) -> String {
    run::with(app, |page| page.description()).unwrap_or_default()
}

fn focus(reading: &Reading, place: Place, has_focus: bool, shell: Option<&str>) -> Focus {
    let name = reading.focused_name().to_owned();
    match reading.part() {
        // It has an element of its own, as the controls have.
        Part::Player if place == Place::SampleHome => Focus::Controls(String::new()),
        Part::Player => Focus::Player(name),
        Part::Controls => Focus::Controls(name),
        _ if !has_focus => Focus::Nothing,
        Part::Bar => Focus::Bar(shell_focus(shell.unwrap_or_default())),
        Part::Page | Part::Layer => Focus::Drawn(name),
    }
}

/// Where the focus is in the bar, from what the shell says of itself.
pub fn shell_focus(shell: &str) -> String {
    shell.lines().next().unwrap_or_default().to_owned()
}

/// From what the layer over the pages says of itself.
fn open(layer: &Value) -> Vec<Open> {
    let is_open = |kind: &str| {
        let word = if kind == "toast" { "shown" } else { "open" };
        layer[kind][word] == true
    };
    ["toast", "menu", "dialog"]
        .into_iter()
        .filter(|kind| is_open(kind))
        .map(|kind| Open {
            kind,
            title: layer[kind]["title"].as_str().unwrap_or_default().to_owned(),
        })
        .collect()
}
