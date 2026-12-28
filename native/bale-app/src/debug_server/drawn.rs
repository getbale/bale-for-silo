//! What Rust draws and how: the `rust-…` readings, their switches that have something fail to open, and `rust-ui-trueline`.

use std::fmt::Write;

use serde_json::{Value, json};

use super::answer::{Answer, NOT_FOUND};
use super::request::{Query, Request};
use super::screen::Place;
use super::stage::{Drawn, Part, Stage, Staged};
use crate::host::Told;
use crate::overlays::host::Ask;

const PLAYER_USAGE: &str = "usage: GET /rust-player or POST /rust-player?mode={fail-on|fail-off}\n";
const DIALOGS_USAGE: &str = "usage: GET /rust-dialogs or POST /rust-dialogs?fail={on|off}\n";
const PAGES_USAGE: &str = "usage: GET /rust-pages or POST /rust-pages?fail={on|off}\n";
const SHELL_USAGE: &str =
    "usage: GET /rust-shell or POST /rust-shell?fail={on|off} or ?offline={on|off}\n";

const BYTES_IN_MIB: f64 = 1024.0 * 1024.0;

/// What a reading has between its first line and the measurements.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Between {
    Nothing,
    /// Why the page couldn't be opened, if it couldn't.
    Failure,
    /// What the page says of itself.
    Page,
    /// The failure, and what the page of a requested title says of itself.
    FailureAndRequest,
}

/// The same measurements under every name: each is from the time when its page came to Rust, and scripts read its first line.
const READINGS: &[(&str, &str, Between)] = &[
    (
        "grid",
        "every grid page is RustAppPage (no switch)",
        Between::Page,
    ),
    (
        "landing",
        "Home, Recommended and For You are RustAppPage (the only landing page)",
        Between::Nothing,
    ),
    (
        "detail",
        "every title's Detail is a page of native/bale-app (RustAppPage)",
        Between::Nothing,
    ),
    (
        "search",
        "the top bar's Search is a page of native/bale-app",
        Between::Nothing,
    ),
    (
        "calendar",
        "the Calendar and its month picker are drawn by native/bale-ui (no switch)",
        Between::Failure,
    ),
    (
        "home-sections",
        "Customize Home is drawn by native/bale-ui (no switch)",
        Between::Failure,
    ),
    (
        "requests",
        "Requests and Request detail are drawn by native/bale-ui (no switch)",
        Between::FailureAndRequest,
    ),
    (
        "profile-editor",
        "New/Edit profile and Choose a picture are drawn by native/bale-ui (no switch)",
        Between::Failure,
    ),
    (
        "signin",
        "the sign-in pages are drawn by native/bale-ui (no switch)",
        Between::Failure,
    ),
    (
        "profiles",
        "Who's watching and Manage profiles are drawn by native/bale-ui (no switch)",
        Between::Nothing,
    ),
    (
        "settings",
        "Settings, Accounts and Change account are drawn by native/bale-ui (no switch)",
        Between::Failure,
    ),
];

/// `name`: what follows `/rust-`. None: there is no such command.
pub fn answer(name: &str, request: &Request, around: &impl Staged) -> Option<Answer> {
    let query = &request.query;
    let is_get = match request.method.as_str() {
        "GET" => true,
        "POST" => false,
        _ => return Some(Answer::text(NOT_FOUND, "")),
    };
    Some(match name {
        "ui-trueline" if is_get => trueline(query, around),
        "player" => player(is_get, query, around),
        "dialogs" => dialogs(is_get, query, around),
        "pages" => pages(is_get, query, around),
        "shell" => shell(is_get, query, around),
        _ => {
            let reading = READINGS.iter().find(|(known, ..)| *known == name)?;
            if !is_get {
                return Some(Answer::text(NOT_FOUND, ""));
            }
            if !query.is_empty() {
                return Some(Answer::bad(format!("usage: GET /rust-{name}\n")));
            }
            around.on_stage(move |stage| Answer::ok(read(*reading, stage)))
        }
    })
}

/// "on" or "off" under the one key there is. None: something else was asked.
fn is_on(query: &Query, key: &str) -> Option<bool> {
    match query.get(key).filter(|_| query.len() == 1)? {
        "on" => Some(true),
        "off" => Some(false),
        _ => None,
    }
}

// ---- The readings

fn read((name, says, between): (&str, &str, Between), stage: &dyn Stage) -> String {
    let line = |text: String| {
        if text.is_empty() { text } else { text + "\n" }
    };
    let between = match between {
        Between::Nothing => String::new(),
        Between::Failure => failure(stage),
        Between::Page => line(stage.page()),
        Between::FailureAndRequest => {
            let page = Some(stage.page()).filter(|page| page.starts_with("Request detail:"));
            failure(stage) + &line(page.unwrap_or_default())
        }
    };
    format!("rust-{name}: {says}\n{between}{}", measurements(stage))
}

/// Why what is on screen couldn't be opened, as a line of its own; empty when it could.
fn failure(stage: &dyn Stage) -> String {
    let failure = stage.open_failure();
    failure.map_or_else(String::new, |why| format!("last open failure: {why}\n"))
}

/// The measurements, what is open over the page or the player, and what the program takes.
pub fn measurements(stage: &dyn Stage) -> String {
    let drawn = stage.drawn();
    let mut text = drawn.stats.to_string();
    if let Some(layer) = stage.layer() {
        text += &layer_lines(&layer);
    }
    match stage.place() {
        Place::Player => {
            let says = |field, says: &Option<String>| says.as_ref().map(|says| said(field, says));
            text.extend(says("error", &drawn.error));
            text.extend(says("stats_pane", &drawn.pane));
        }
        Place::Page => text += &over_page_lines(&drawn),
        _ => {}
    }
    let memory = drawn.app_memory.map(|bytes| bytes as f64 / BYTES_IN_MIB);
    let memory = memory.map(|size| format!("{size:.1} MiB"));
    let handles = drawn.handles.map(|count| count.to_string());
    let or_not = |number: Option<String>| number.unwrap_or_else(|| "unavailable".to_owned());
    _ = write!(text, "\nApp memory: {}", or_not(memory));
    _ = writeln!(text, "\nHandles: {}", or_not(handles));
    text
}

/// The open menu, the toast with its place, and the line in a card's menu.
fn layer_lines(layer: &Value) -> String {
    let mut lines = String::new();
    if let Some(why) = layer["last_menu_failure"].as_str() {
        _ = write!(lines, "\nPanel last open failure: {why}");
    }
    if layer["menu"].is_object() {
        _ = write!(lines, "\nPanel: {}", layer["menu"]);
    }
    _ = write!(lines, "\n{}", json!({ "toast": layer["toast"] }));
    if layer["card_status"].is_object() {
        let status = json!({ "card_status": layer["card_status"] });
        _ = write!(lines, "\n{status}");
    }
    lines
}

/// What stands over the page, in the words that the player's error has.
fn over_page_lines(drawn: &Drawn) -> String {
    let over = &drawn.stats["over_page"];
    let texts = ["error", "notice"].map(|name| over[name].as_str());
    let lines = texts.iter().flatten().map(|text| said("error", text));
    lines.collect()
}

fn said(field: &str, text: &str) -> String {
    format!(
        "\n{}",
        json!({ field: { "renderer": "rust", "text": text } })
    )
}

fn trueline(query: &Query, around: &impl Staged) -> Answer {
    if !query.is_empty() {
        return Answer::bad("usage: GET /rust-ui-trueline\n");
    }
    around.on_stage(|stage| match stage.trueline() {
        Ok(json) => Answer::ok(json + "\n"),
        Err(why) => Answer::conflict(why + "\n"),
    })
}

// ---- What fails to open

fn player(is_get: bool, query: &Query, around: &impl Staged) -> Answer {
    let fails = match query.get("mode").filter(|_| query.len() == 1 && !is_get) {
        Some("fail-on") => Some(true),
        Some("fail-off") => Some(false),
        None if is_get && query.is_empty() => None,
        _ => return Answer::bad(PLAYER_USAGE),
    };
    around.on_stage(move |stage| {
        if let Some(fails) = fails {
            stage.fails(Part::Player, fails);
        }
        let word = if stage.is_failing(Part::Player) {
            "fail-on"
        } else {
            "fail-off"
        };
        Answer::ok(format!(
            "rust-player: {word}\n{}{}",
            failure(stage),
            measurements(stage)
        ))
    })
}

fn dialogs(is_get: bool, query: &Query, around: &impl Staged) -> Answer {
    let fails = is_on(query, "fail").filter(|_| !is_get);
    if fails.is_none() && !(is_get && query.is_empty()) {
        return Answer::bad(DIALOGS_USAGE);
    }
    around.on_stage(move |stage| {
        if let Some(is_on) = fails {
            stage.asks_layer(Ask::FailDialogs { is_on });
        }
        Answer::ok(stage.layer().map_or_else(
            || "rust-dialogs: the layer over the pages isn't there\n".to_owned(),
            |layer| dialog_lines(&layer),
        ))
    })
}

fn dialog_lines(layer: &Value) -> String {
    let forced = on_or_off(layer["dialogs_fail"] == true);
    let failure = layer["last_dialog_failure"].as_str();
    let failure = failure.map_or_else(String::new, |why| format!("last open failure: {why}\n"));
    format!(
        "rust-dialogs: drawn by native/bale-ui (no switch); forced failure {forced}\n{failure}{}\n",
        layer["dialog"]
    )
}

fn pages(is_get: bool, query: &Query, around: &impl Staged) -> Answer {
    let fails = is_on(query, "fail").filter(|_| !is_get);
    if fails.is_none() && !(is_get && query.is_empty()) {
        return Answer::bad(PAGES_USAGE);
    }
    around.on_stage(move |stage| {
        if let Some(is_on) = fails {
            stage.fails(Part::Pages, is_on);
        }
        let forced = on_or_off(stage.is_failing(Part::Pages));
        Answer::ok(format!(
            "rust-pages: forced failure {forced}\n{}",
            failure(stage)
        ))
    })
}

fn on_or_off(is_on: bool) -> &'static str {
    if is_on { "on" } else { "off" }
}

/// The bar fails, or says that there is no connection although the server answers.
fn shell(is_get: bool, query: &Query, around: &impl Staged) -> Answer {
    if is_get {
        if !query.is_empty() {
            return Answer::bad(SHELL_USAGE);
        }
        return around.on_stage(|stage| Answer::ok(stage.shell_stats()));
    }
    let (fails, is_offline) = (is_on(query, "fail"), is_on(query, "offline"));
    if fails.is_none() && is_offline.is_none() {
        return Answer::bad(SHELL_USAGE);
    }
    around.on_stage(move |stage| {
        if let Some(is_on) = fails {
            stage.fails(Part::Shell, is_on);
            // It may open again, as after any page.
            if !is_on && stage.has_shell() {
                stage.tells_shell(Told::PageShown);
            }
        }
        if let Some(is_offline) = is_offline {
            stage.tells_shell(Told::Reachability { is_offline });
        }
        Answer::ok(stage.shell_stats())
    })
}
