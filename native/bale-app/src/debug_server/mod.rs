//! The debug server (docs/debug-tools.md, `scripts/bale-debug.sh`): what it is asked and what it says, without the sockets, the
//! window and the threads, which native/bale-native/src/debug_server has ([`Around`]). Only in builds with the feature
//! `debug-probes`.

pub mod answer;
pub mod artwork_loads;
pub mod audio_out;
pub mod audio_probe;
pub mod audio_tap;
pub mod av1;
pub mod badges;
pub mod caps;
mod connection;
pub mod decoder_log;
pub mod drawn;
mod faults;
mod ffmpeg_tune;
pub mod film_switches;
pub mod going;
pub mod history;
pub mod ids;
pub mod keys;
mod look;
pub mod media;
pub mod memory;
pub mod memory_pressure;
mod memory_split;
mod memprobe;
pub mod network_limits;
pub mod notes;
pub mod player_switches;
pub mod playing;
mod press;
pub mod probe_gate;
mod rav1g_tune;
mod readings;
pub mod request;
mod routes;
mod samples;
pub mod screen;
pub mod sound;
pub mod stage;
pub mod stage_probes;
pub mod stats;
pub mod stats_rows;
pub mod suboverlay;
#[cfg(test)]
mod tests;
pub mod threads;
pub mod ui_delay;

use std::panic::{AssertUnwindSafe, catch_unwind};

use self::answer::{Answer, NOT_FOUND, UNAVAILABLE};
use self::going::Window;
use self::history::History;
use self::ids::identity;
use self::keys::Input;
use self::media::Media;
use self::network_limits::NetworkLimits;
use self::player_switches::PlayerSwitches;
use self::playing::Playing;
use self::request::Request;
use self::screen::Screen;
use self::stage::Staged;

/// What the server has around it.
pub trait Around: Window + Playing + Staged {
    /// A line for the app's log.
    fn log(&self, line: &str);
    /// The log's lines after number `since`, and the number to ask from next.
    fn log_since(&self, since: i64) -> (Vec<String>, i64);
    fn history(&self) -> &History;
    /// An entry for the history, now.
    fn note(&self, kind: &str, detail: &str);
    /// What is on screen, or an answer that says why nobody knows. The player's rows take a reading of the whole film: they are
    /// there only `with_rows`.
    fn screen(&self, with_rows: bool) -> Result<Screen, Answer>;
    /// Presses and lets go. False: this program can't.
    fn press(&self, input: Input) -> Result<bool, Answer>;
    /// What the pictures of the last pages took, and with `clears` an end to it and to the pictures on this Xbox.
    fn artwork_loads(&self, clears: bool) -> Result<String, Answer>;
    fn network_limits(&self) -> &NetworkLimits;
    fn switches(&self) -> &PlayerSwitches;
    /// For the tools that are about films, sound and memory.
    fn media(&self) -> &dyn Media;
    /// The library that `packet-source` has the player use: its file, and whether it can be. It is loaded for that.
    fn packet_library(&self) -> String;
    /// What is known of the connection to the server, line by line.
    fn connection(&self) -> Result<String, Answer>;
    /// Has the connection read.
    fn check_connection(&self);
    /// Tests its speed and waits for the end. False: there was no test.
    fn test_connection(&self) -> bool;
    /// The next call with this name that a page makes gets no answer, or an empty one.
    fn fail_next_call(&self, name: &str, is_empty: bool);
    /// A clock that only goes forward.
    fn now_ms(&self) -> u64;
    fn sleep(&self, ms: u64);
    /// What isn't answered here goes to the program's host. None: it has none.
    fn ask_host(&self, request: &Request) -> Option<Answer>;
}

const PRESS: &str = "/press/";
const KEY: &str = "/key/";
const FAULT: &str = "/fault/";
const SHOW: &str = "/show/";
/// What Rust draws.
const RUST: &str = "/rust-";

/// The answer to a request's first line. A command that panics has failed, and the server goes on.
pub fn answer(line: &str, around: &impl Around) -> Answer {
    let Some(request) = Request::read(line) else {
        return Answer::bad("bad request\n");
    };
    let answer = catch_unwind(AssertUnwindSafe(|| route(&request, around)));
    let answer = answer.unwrap_or_else(|_| Answer::panicked());
    if let Some(command) = noted_as(&request) {
        // A window that is busy now would be so again.
        let is_busy = answer.status == UNAVAILABLE;
        let screen = (!is_busy).then(|| around.screen(false).ok()).flatten();
        let focus = screen.unwrap_or_default().focus.element();
        around.note(
            "command",
            &format!("{command} HTTP={} focus={focus}", answer.code()),
        );
    }
    if answer.is_unknown() {
        return Answer::text(NOT_FOUND, routes::unknown());
    }
    answer
}

fn route(request: &Request, around: &impl Around) -> Answer {
    if request.query.has_repeats() && routes::takes_keys_once(&request.path) {
        return Answer::bad("query keys must appear at most once\n");
    }
    let nobodys = || Answer::text(NOT_FOUND, "");
    match (request.method.as_str(), request.path.as_str()) {
        ("GET", "/log") => readings::log(&request.query, around),
        ("GET", "/navlog") => readings::navlog(&request.query, around.history()),
        ("GET", "/where") => look::describe(around),
        ("GET", "/focus") => look::focus(around),
        ("GET", "/targets") => look::targets(around),
        ("GET", "/wait") => look::wait(&request.query, around),
        ("GET" | "POST", "/artwork-loads") => readings::artwork_loads(request, around),
        ("POST", "/home") => going::home(&request.query, around),
        ("POST", "/open" | "/play") => going::title(request, around),
        ("POST", "/play-url") => going::file(&request.query, around),
        (_, "/network-limits") => network_limits::answer(request, around),
        ("GET" | "POST", "/delivery") => player_switches::delivery(request, around),
        ("GET" | "POST", "/packet-source") => player_switches::packet_source(request, around),
        ("GET" | "POST", "/start-budget") => player_switches::start_budget(request, around),
        ("GET" | "POST", "/seek-watchdog") => player_switches::seek_watchdog(request, around),
        ("GET" | "POST", "/ffmpeg-tune") => ffmpeg_tune::answer(request, around),
        ("GET" | "POST", "/rav1g-tune") => rav1g_tune::answer(request, around),
        ("GET" | "POST", "/av1-decoder") => av1::decoder(request, around),
        ("GET" | "POST", "/av1-claim") => av1::claim(request, around),
        ("GET" | "POST", "/display-match") => film_switches::display_match(request, around),
        ("GET" | "POST", "/hdr") => film_switches::hdr(request, around),
        ("GET" | "POST", "/frame-log") => film_switches::frame_log(request, around),
        ("GET", "/engine-events") => film_switches::engine_events(request, around),
        ("GET" | "POST", "/engine-target") => film_switches::engine_target(request, around),
        ("GET" | "POST", "/output-depth") => film_switches::output_depth(request, around),
        ("GET" | "POST", "/mem") => memory::answer(request, around),
        ("GET" | "POST", "/mem-pressure") => memory_pressure::answer(request, around),
        ("GET", "/caps") => caps::answer(&request.query, around),
        ("GET", "/audio-probe") => audio_probe::answer(request, around),
        ("GET", "/audio-out-test") => audio_out::answer(request, around),
        ("GET" | "POST", "/audio-tap") => audio_tap::answer(request, around),
        ("GET", "/threads") => threads::answer(&request.query, around),
        ("GET", "/ui-delay") => ui_delay::answer(&request.query, around),
        ("GET", "/stats") => stats::answer(around),
        ("GET" | "POST", "/stats-rows") => stats_rows::answer(request, around),
        ("GET" | "POST", "/frame-trace") => playing::frame_trace(request, around),
        ("GET", "/memprobe") => memprobe::answer(request, around),
        ("GET" | "POST", "/suboverlay") => suboverlay::answer(request, around),
        ("GET" | "POST", "/gpu-timing") => stage_probes::timing(request, around),
        ("POST", "/tonemap-bench") => stage_probes::bench(request, around),
        ("POST", "/seek") => playing::seek(&request.query, around),
        ("POST", "/playback") => playing::playback(&request.query, around),
        ("GET" | "POST", "/captions") => playing::captions(request, around),
        ("GET", "/audio-track") => playing::audio_track(&request.query, around),
        ("GET" | "POST", "/buffering") => playing::buffering(request, around),
        ("POST", "/fault/playback") => playing::fault(around),
        ("POST", "/fault/change-account") => samples::fail_account_change(around),
        ("GET" | "POST", "/media-fault") => faults::media(request, around),
        ("POST", "/toast") => samples::toast(&request.query, around),
        (_, "/speed") => connection::answer(request, around),
        ("GET", "/storage") => readings::storage(&request.query),
        ("GET", "/overlays") => badges::answer(&request.query, around),
        ("GET", "/tree") => look::is_gone("tree"),
        ("POST", "/goto") => look::is_gone("goto"),
        ("POST", "/type") => press::text(request.query.get("text").unwrap_or_default(), around),
        ("POST", path) if path.starts_with(PRESS) => press::button(&path[PRESS.len()..], around),
        ("POST", path) if path.starts_with(KEY) => press::key(&path[KEY.len()..], around),
        (method, path) if routes::is_hosts(path) => {
            let answer = match (method, path) {
                ("POST", "/rust-home") => going::sample_of_home(request, around),
                _ => around.ask_host(request),
            };
            answer.unwrap_or_else(|| Answer::text(NOT_FOUND, routes::without_host(path)))
        }
        ("POST", path) if path.starts_with(FAULT) => {
            faults::next_call(&path[FAULT.len()..], &request.query, around).unwrap_or_else(nobodys)
        }
        ("POST", path) if path.starts_with(SHOW) => {
            samples::show(&path[SHOW.len()..], around).unwrap_or_else(nobodys)
        }
        (_, path) if path.starts_with(RUST) => {
            drawn::answer(&path[RUST.len()..], request, around).unwrap_or_else(nobodys)
        }
        _ => nobodys(),
    }
}

/// How the history has a command that does something to what is on screen. Never with what was typed.
fn noted_as(request: &Request) -> Option<String> {
    let path = request.path.as_str();
    if path == "/type" {
        let text = request.query.get("text").unwrap_or_default();
        return Some(format!("type characters={}", text.encode_utf16().count()));
    }
    let named = |kind: &str| {
        let name = path.strip_prefix(kind)?;
        Some(format!(
            "{} {}",
            kind.trim_matches('/'),
            identity(Some(name))
        ))
    };
    named(PRESS)
        .or_else(|| named(KEY))
        .or_else(|| going::noted_as(request))
}
