//! What the drawn shell says of itself, for the debug server's `rust-shell`. Scripts read these words.

use std::cell::{Cell, RefCell};

use windows::Win32::Foundation::E_FAIL;

use super::shell::{self, ShellView};
use super::system::Memory;
use super::{backbar, live_surfaces, pieces, profilemenu, shared_counts, topbar};
use crate::cascade::{self, Metrics};
use crate::shell_content;

thread_local! {
    /// No bar opens.
    static IS_FAILING: Cell<bool> = const { Cell::new(false) };
    /// Why the last bar didn't open; None after one that did.
    static FAILURE: RefCell<Option<String>> = const { RefCell::new(None) };
    /// The bar failed, and wasn't tried again yet.
    static IS_DOWN: Cell<bool> = const { Cell::new(false) };
}

/// From now on no bar opens, and the one that is open ends as if it had failed; or bars open again.
pub fn set_failing(is_on: bool) {
    IS_FAILING.set(is_on);
    if is_on && shell::installed() {
        shell::with("forced failure", |view| {
            view.fail_bar();
            Ok(())
        });
    }
}

pub fn is_failing() -> bool {
    IS_FAILING.get()
}

pub(super) fn refuse() -> windows_core::Result<()> {
    if is_failing() {
        let why = "forced by rust-shell?fail=on";
        return Err(windows_core::Error::new(E_FAIL, why));
    }
    Ok(())
}

pub(super) fn opened() {
    FAILURE.take();
    IS_DOWN.set(false);
}

pub(super) fn failed(why: String) {
    FAILURE.set(Some(why));
}

pub(super) fn is_down() {
    IS_DOWN.set(true);
}

/// `keys`: where focus is, in the shell's words; empty when there is no bar to have it.
pub fn stats(keys: &str) -> String {
    let state = if IS_DOWN.get() {
        "down (the Rust bar failed to open; the next page or app resume tries again)"
    } else {
        "rust"
    };
    let forced = if is_failing() {
        " (forced failure on)"
    } else {
        ""
    };
    let failure = FAILURE.with_borrow(|failure| match failure {
        Some(why) => format!("last open failure: {why}\n"),
        None => String::new(),
    });
    let shown = shell::installed().then(|| shell::with("stats", |view| Ok(parts(view))));
    let [bar, menu, cascade] = shown.flatten().unwrap_or_else(|| {
        let nothing = [None, None, None];
        words(nothing)
    });
    let keys = if keys.is_empty() {
        "none (no bar)"
    } else {
        keys
    };
    let drawing = if topbar::installed() {
        memory()
    } else {
        "bar closed".to_owned()
    };
    format!(
        "rust-shell: {state}{forced}\n{failure}bar open: {bar}\nmenu open: {menu}\ncascade: {cascade}\nkeys: {keys}\ndrawing: {drawing}\n"
    )
}

fn parts(view: &ShellView) -> [String; 3] {
    words([bar(view), profile(view), menu(view)])
}

fn words([bar, profile, menu]: [Option<String>; 3]) -> [String; 3] {
    let no = || "no".to_owned();
    [
        bar.unwrap_or_else(no),
        profile.unwrap_or_else(no),
        menu.unwrap_or_else(|| "none".to_owned()),
    ]
}

fn bar(view: &ShellView) -> Option<String> {
    let shown = view.bar()?;
    let ((width, height), scale) = topbar::with("bar size", |bar| Ok(bar.size()))?;
    let mut tabs = shown.tabs.iter().enumerate();
    let focused = tabs.clone().find(|(_, tab)| tab.has_focus);
    let focused = focused.map_or_else(none, |(place, tab)| format!("{place} {}", tab.title));
    let expanded = tabs.find(|(_, tab)| tab.is_expanded);
    let expanded = expanded.map_or_else(none, |(place, tab)| {
        let outline = if tab.has_focus {
            "outlined"
        } else {
            "no outline"
        };
        format!("{place} {} ({outline})", tab.title)
    });
    Some(format!(
        "yes\nbar size: {}x{} epx at scale {}\ntabs: {}, focused {focused}, expanded {expanded}",
        width / scale,
        height / scale,
        short(scale),
        shown.tabs.len(),
    ))
}

fn profile(view: &ShellView) -> Option<String> {
    let shown = view.profile()?;
    let model = view.profile_model(shown);
    let row = shown.focus.and_then(|at| Some((at, shown.rows.get(at)?)));
    let focused = row.map_or_else(none, |(at, row)| format!("{at} {}", row.label));
    Some(format!(
        "yes\nmenu size: {}x{} epx at scale {}\nmenu rows: {}, focused {focused}; label line {}",
        model.style.width,
        model.height(),
        short(view.scale()),
        shown.rows.len(),
        short(model.style.label_line),
    ))
}

fn menu(view: &ShellView) -> Option<String> {
    let shown = view.menu()?;
    let (name, columns) = match &shown.menu {
        cascade::Menu::None => return None,
        cascade::Menu::Library {
            libraries,
            sections,
            ..
        } => {
            let libraries: Vec<_> = libraries.iter().map(|one| one.name.as_str()).collect();
            let sections: Vec<_> = sections.iter().map(|one| one.title.as_str()).collect();
            // The sections of the only library are the first column.
            let columns = if libraries.is_empty() {
                [sections, libraries]
            } else {
                [libraries, sections]
            };
            ("library", columns)
        }
        cascade::Menu::ForYou { rows, .. } => {
            let rows = rows.iter().map(|one| one.title.as_str()).collect();
            ("for-you", [rows, Vec::new()])
        }
    };
    let label = |(column, row): (usize, usize)| {
        let label = columns.get(column)?.get(row)?;
        Some(format!("column {column} row {row} {label}"))
    };
    let focused = shown.focus.and_then(label).unwrap_or_else(none);
    let Metrics {
        row_line,
        header_line,
        trailing_width,
    } = shell_content::METRICS;
    Some(format!(
        "{name} (drawn from the model)\ncascade rows: {}, focused {focused}; lines row {} header {} trailing {}",
        columns[0].len() + columns[1].len(),
        short(row_line),
        short(header_line),
        short(trailing_width),
    ))
}

fn none() -> String {
    "none".to_owned()
}

/// With two decimals at most.
fn short(number: f32) -> f32 {
    (number * 100.0).round() / 100.0
}

/// The thread's shared device and text engine counts, then each slot's surfaces and shadows.
fn memory() -> String {
    let (contexts, devices, engines) = shared_counts();
    let line = |name: &str, memory: Option<Memory>| match memory {
        Some(memory) => format!(
            "{name} {} surfaces {} KiB, {} shadows ~{} KiB",
            memory.surfaces,
            memory.surface_bytes / 1024,
            memory.shadows,
            memory.shadow_bytes / 1024
        ),
        None => format!("{name} closed"),
    };
    let (live, bytes) = live_surfaces();
    format!(
        "{contexts} drawing contexts on {devices} device(s) ever made, {engines} text engine(s), {live} surfaces {} KiB live in all; {}; {}; {}; {}",
        bytes / 1024,
        line("bar", topbar::with("bar memory", |v| Ok(v.memory()))),
        line(
            "back bar",
            backbar::with("back bar memory", |v| Ok(v.memory()))
        ),
        line(
            "profile menu",
            profilemenu::with("menu memory", |v| Ok(v.memory()))
        ),
        line("menus", pieces::with("pieces memory", |v| Ok(v.memory()))),
    )
}
