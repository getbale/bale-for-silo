use std::cell::{Cell, RefCell};
use std::sync::{Arc, Mutex};

use bale_core::app_log::Moment;
use bale_core::catalog::title::Title;

use self::media::FakeMedia;
use self::stage::FakeStage;
use super::answer::{BAD_REQUEST, FAILED, OK, TIMEOUT};
use super::going::{Act, NoTitle, Scene};
use super::keys::{Button, Key};
use super::playing::{Reads, Said};
use super::screen::{Focus, Place};
use super::stage::Stage;
use super::suboverlay::{Drawn, Subtitles};
use super::*;
use crate::player_flow::debug::Command;

mod badges;
mod caps;
mod drawn;
mod film_switches;
mod film_tools;
mod media;
mod memory;
mod player;
mod samples;
mod sound;
mod stage;

const NOW: Moment = Moment {
    ticks: 0,
    offset_minutes: 0,
};

#[derive(Default)]
struct Fake {
    way: Mutex<()>,
    limits: NetworkLimits,
    history: History,
    asked: RefCell<Vec<String>>,
    has_no_host: bool,
    /// Its screen from its beginning on, and from these times on.
    screens: RefCell<Vec<(u64, Screen)>>,
    pressed: RefCell<Vec<Input>>,
    cannot_press: bool,
    /// The window's thread never answers.
    is_busy: bool,
    /// Nor before this time.
    busy_until: u64,
    clock: Cell<u64>,
    /// How often the player's rows were read.
    rows_read: Cell<u32>,
    log: RefCell<Vec<String>>,
    switches: PlayerSwitches,
    media: FakeMedia,
    /// What the player on screen says of itself. None: there is no player.
    player: Option<Said>,
    /// What it answers to a command.
    obeys: Option<Answer>,
    ordered: RefCell<Vec<Command>>,
    /// What was drawn over the film, and what the layer says of it.
    drawn: RefCell<Vec<Option<Subtitles>>>,
    draws: i32,
    /// What was done with the connection and with the pages' calls.
    done: RefCell<Vec<String>>,
    cannot_test: bool,
    stage: RefCell<FakeStage>,
}

impl Fake {
    fn did(&self, what: &str) {
        self.done.borrow_mut().push(what.to_owned());
    }
}

impl Playing for Fake {
    fn read_player(&self, _: Reads) -> Result<Said, Answer> {
        if self.is_busy {
            return Err(Answer::text(UNAVAILABLE, "busy\n"));
        }
        Ok(self.player.clone().unwrap_or(Said::NoPlayer))
    }

    fn order_player(&self, command: Command) -> Result<Option<Answer>, Answer> {
        if self.is_busy {
            return Err(Answer::text(UNAVAILABLE, "busy\n"));
        }
        self.ordered.borrow_mut().push(command);
        Ok(self.obeys.clone())
    }

    fn player_rows(&self) -> Result<Option<Vec<(String, String)>>, Answer> {
        let said = self.read_player(Reads::Buffering)?;
        let row = |value| {
            vec![
                ("Video".to_owned(), value),
                ("CPU".to_owned(), "1".to_owned()),
            ]
        };
        Ok(match said {
            Said::NoPlayer => None,
            said => Some(row(said.or(""))),
        })
    }

    fn show_other_rows(&self) -> Result<(), Answer> {
        self.did("other rows");
        Ok(())
    }

    fn frame_trace(&self, resets: bool) -> Result<Option<String>, Answer> {
        self.did(&format!("frame trace {resets}"));
        Ok(self.read_player(Reads::Buffering)?.or_empty())
    }

    fn draw_subtitles(&self, subtitles: Option<Subtitles>) -> Result<Option<Drawn>, Answer> {
        if self.is_busy {
            return Err(Answer::text(UNAVAILABLE, "busy\n"));
        }
        self.drawn.borrow_mut().push(subtitles);
        let report = self.player.clone().map(|said| said.or(""));
        Ok(report.map(|report| Drawn {
            hresult: self.draws,
            report,
        }))
    }
}

/// Going somewhere has tests of its own (going/tests.rs).
impl Window for Fake {
    fn way(&self) -> &Mutex<()> {
        &self.way
    }

    fn scene(&self, _: u64) -> Result<Scene, Answer> {
        Ok(Scene::default())
    }

    fn act(&self, _: Act, _: u64) -> Result<(), Answer> {
        Ok(())
    }

    fn command_player(&self, _: u64, _: Command, _: u64) -> Option<Answer> {
        None
    }

    fn read_title(&self, _: u64, _: &str, _: u64) -> Result<Arc<Title>, NoTitle> {
        Err(NoTitle::Failed)
    }
}

impl Staged for Fake {
    fn on_stage(&self, work: impl FnOnce(&mut dyn Stage) -> Answer + Send + 'static) -> Answer {
        if self.is_busy {
            return Answer::text(UNAVAILABLE, "busy\n");
        }
        work(&mut *self.stage.borrow_mut())
    }
}

impl Around for Fake {
    fn log(&self, line: &str) {
        self.log.borrow_mut().push(line.to_owned());
    }

    fn log_since(&self, since: i64) -> (Vec<String>, i64) {
        let lines = (since + 1..=3).map(|n| format!("line {n}")).collect();
        (lines, 3)
    }

    fn history(&self) -> &History {
        &self.history
    }

    fn note(&self, kind: &str, detail: &str) {
        self.history.add(NOW, kind, detail);
    }

    fn screen(&self, with_rows: bool) -> Result<Screen, Answer> {
        if self.is_busy || self.clock.get() < self.busy_until {
            return Err(Answer::text(UNAVAILABLE, "busy\n"));
        }
        self.rows_read
            .set(self.rows_read.get() + u32::from(with_rows));
        let screens = self.screens.borrow();
        let now = screens.iter().rev().find(|(at, _)| *at <= self.clock.get());
        Ok(now.map(|(_, screen)| screen.clone()).unwrap_or_default())
    }

    fn press(&self, input: Input) -> Result<bool, Answer> {
        if self.is_busy {
            return Err(Answer::text(UNAVAILABLE, "busy\n"));
        }
        self.pressed.borrow_mut().push(input);
        Ok(!self.cannot_press)
    }

    fn artwork_loads(&self, clears: bool) -> Result<String, Answer> {
        Ok(format!("clears={clears}\n"))
    }

    fn network_limits(&self) -> &NetworkLimits {
        &self.limits
    }

    fn switches(&self) -> &PlayerSwitches {
        &self.switches
    }

    fn packet_library(&self) -> String {
        "library.dll not packaged".to_owned()
    }

    fn connection(&self) -> Result<String, Answer> {
        if self.is_busy {
            return Err(Answer::text(UNAVAILABLE, "busy\n"));
        }
        self.did(&format!("read at {}", self.clock.get()));
        Ok("connection\n".to_owned())
    }

    fn check_connection(&self) {
        self.did("check");
    }

    fn test_connection(&self) -> bool {
        self.did("test");
        !self.cannot_test
    }

    fn fail_next_call(&self, name: &str, is_empty: bool) {
        self.did(&format!("fail {name} empty={is_empty}"));
    }

    fn now_ms(&self) -> u64 {
        self.clock.get()
    }

    fn sleep(&self, ms: u64) {
        self.clock.set(self.clock.get() + ms);
    }

    fn media(&self) -> &dyn Media {
        &self.media
    }

    fn ask_host(&self, request: &Request) -> Option<Answer> {
        if self.has_no_host {
            return None;
        }
        self.asked.borrow_mut().push(request.json().to_string());
        Some(match request.method.as_str() {
            "PANIC" => panic!("a command"),
            "GET" => Answer::ok("host\n"),
            _ => Answer::text(NOT_FOUND, ""),
        })
    }
}

fn ask(around: &Fake, line: &str) -> (String, String) {
    let answer = answer(&format!("{line} HTTP/1.1"), around);
    let (status, text) = answer.read();
    (status.to_owned(), text.to_owned())
}

/// With this in the page's focus, and something else from 1000 ms on.
fn on_a_page() -> Fake {
    let screen = |name: &str, is_fading| Screen {
        place: Place::Page,
        page: "grid state=content".into(),
        is_fading,
        focus: Focus::Drawn(name.into()),
        names: vec![format!("* Item \"{name}\"")],
        ..Screen::default()
    };
    Fake {
        screens: vec![(0, screen("One", true)), (1000, screen("Two", false))].into(),
        ..Fake::default()
    }
}

fn noted(around: &Fake) -> Vec<String> {
    let entries = around.history.last(50);
    let entry = |line: &str| line.split_once(' ').unwrap().1.to_owned();
    entries.lines().map(entry).collect()
}

fn said(status: &str, text: &str) -> (String, String) {
    (status.to_owned(), text.to_owned())
}

#[test]
fn a_line_without_an_address_is_no_request() {
    let answer = answer("GET", &Fake::default());
    assert_eq!(answer.read(), (BAD_REQUEST, "bad request\n"));
}

#[test]
fn the_log_is_read_from_a_number_on() {
    let around = Fake::default();
    let all = said(OK, "3\nline 1\nline 2\nline 3\n");
    assert_eq!(ask(&around, "GET /log"), all);
    assert_eq!(ask(&around, "GET /log?since=x"), all);
    assert_eq!(ask(&around, "GET /log?since=2"), said(OK, "3\nline 3\n"));
    assert_eq!(ask(&around, "GET /log/?since=3"), said(OK, "3\n"));
}

#[test]
fn the_history_is_read_by_count() {
    let around = Fake::default();
    assert_eq!(ask(&around, "GET /navlog"), said(OK, ""));
    for n in 0..60 {
        around.history.add(NOW, "page", &n.to_string());
    }
    let lines = |line: &str| ask(&around, line).1.lines().count();
    assert_eq!(lines("GET /navlog"), 50);
    assert_eq!(lines("GET /navlog?n=1"), 1);
    assert_eq!(lines("GET /navlog?n=200"), 60);
    let refused = said(BAD_REQUEST, "navlog n must be 1 to 200 (default 50)\n");
    for query in [
        "n=0", "n=201", "n=-1", "n=", "n=%202", "n=+2", "n=1&x=1", "x=1",
    ] {
        assert_eq!(ask(&around, &format!("GET /navlog?{query}")), refused);
    }
}

#[test]
fn what_is_not_answered_here_goes_to_the_host() {
    let around = Fake::default();
    assert_eq!(ask(&around, "GET /layout?only=gpu"), said(OK, "host\n"));
    assert_eq!(
        *around.asked.borrow(),
        [r#"{"method":"GET","path":"/layout","query":{"only":"gpu"},"raw":"only=gpu"}"#]
    );
    let routes = said(NOT_FOUND, &routes::unknown());
    // The host doesn't know it either.
    assert_eq!(ask(&around, "PUT /layout"), routes);
    assert_eq!(ask(&around, "GET /nothing"), routes);
    assert_eq!(ask(&around, "GET /"), routes);
    assert_eq!(around.asked.borrow().len(), 2);
}

#[test]
fn a_program_without_a_host_says_what_it_lacks() {
    let around = Fake {
        has_no_host: true,
        ..Fake::default()
    };
    let lacks = said(NOT_FOUND, "this build doesn't have /layout\n");
    assert_eq!(ask(&around, "GET /layout"), lacks);
    let routes = said(NOT_FOUND, &routes::unknown());
    assert_eq!(ask(&around, "GET /nothing"), routes);
}

#[test]
fn a_key_that_comes_twice_does_nothing() {
    let around = Fake::default();
    let refused = said(BAD_REQUEST, "query keys must appear at most once\n");
    assert_eq!(ask(&around, "POST /ffmpeg-tune?a=1&a=1"), refused);
    assert_eq!(ask(&around, "GET /navlog?n=1&n=2"), refused);
    assert!(around.asked.borrow().is_empty());
    // Where it did no harm it does none now.
    assert_eq!(ask(&around, "GET /playtest?a=1&a=2"), said(OK, "host\n"));
}

#[test]
fn a_panic_is_a_failed_command() {
    let failed = said(FAILED, "debug command failed hr=0x8000FFFF\n");
    assert_eq!(ask(&Fake::default(), "PANIC /layout"), failed);
}

const ELEMENT: &str = "RustGridHost#Host (focused) text=\"\"";

#[test]
fn what_is_on_screen_can_be_asked_for() {
    let around = on_a_page();
    let (status, where_) = ask(&around, "GET /where");
    assert_eq!(status, OK);
    assert!(where_.starts_with("Page: RustAppPage grid state=content\n"));
    assert!(where_.contains(&format!("\nFocus: {ELEMENT} rust=\"One\"\n")));
    assert_eq!(around.rows_read.get(), 1);
    assert_eq!(
        ask(&around, "GET /focus"),
        said(OK, &format!("{ELEMENT}\n"))
    );
    assert_eq!(ask(&around, "GET /targets"), said(OK, "* Item \"One\"\n"));
    assert_eq!(around.rows_read.get(), 1);
    assert!(noted(&around).is_empty() && around.asked.borrow().is_empty());
}

#[test]
fn what_walked_through_xaml_names_what_there_is_instead() {
    for line in ["GET /tree", "POST /goto?target=Play"] {
        let (status, text) = ask(&on_a_page(), line);
        assert_eq!(status, NOT_FOUND);
        assert!(text.contains(" is gone: targets "), "{text}");
    }
}

#[test]
fn a_wait_looks_again_until_it_is_met() {
    let around = on_a_page();
    let (status, text) = ask(&around, "GET /wait?for=loaded");
    assert_eq!(status, OK);
    assert!(text.contains("rust=\"Two\""));
    assert_eq!(around.clock.get(), 1000);
    // The whole film is only read for the answer.
    assert_eq!(around.rows_read.get(), 1);
}

#[test]
fn a_wait_that_ends_says_what_there_is() {
    let around = on_a_page();
    let (status, text) = ask(&around, "GET /wait?for=text%20Two&timeout=250");
    assert_eq!(status, TIMEOUT);
    assert!(text.contains("rust=\"One\""));
    assert_eq!(around.clock.get(), 250);
    // One look, whatever comes of it.
    let around = on_a_page();
    assert_eq!(ask(&around, "GET /wait?for=loaded&timeout=0").0, TIMEOUT);
    assert_eq!(around.clock.get(), 0);
    let refused = "for must be loaded, page <substring>, text <substring>, or focus <substring>\n";
    assert_eq!(ask(&around, "GET /wait"), said(BAD_REQUEST, refused));
    let refused = "timeout must be an integer from 0 to 15000 ms\n";
    assert_eq!(
        ask(&around, "GET /wait?for=loaded&timeout=x"),
        said(BAD_REQUEST, refused)
    );
}

#[test]
fn a_press_says_where_the_focus_is_then() {
    let around = on_a_page();
    let focus = said(OK, &format!("{ELEMENT}\n"));
    assert_eq!(ask(&around, "POST /press/Down"), focus);
    assert_eq!(around.clock.get(), 150);
    // It says nothing of a button that there isn't.
    assert_eq!(ask(&around, "POST /press/x"), focus);
    assert_eq!(*around.pressed.borrow(), [Input::Button(Button::Down)]);
    assert_eq!(
        noted(&around),
        [
            "command press Down HTTP=200 focus=RustGridHost#Host",
            "command press x HTTP=200 focus=RustGridHost#Host"
        ]
    );
}

#[test]
fn a_key_and_a_text_say_what_was_pressed() {
    let around = on_a_page();
    let then = |text: &str| said(OK, &format!("{text}; {ELEMENT}\n"));
    assert_eq!(ask(&around, "POST /key/enter"), then("key Enter"));
    assert_eq!(
        ask(&around, "POST /key/nothing"),
        then("unknown key nothing")
    );
    assert_eq!(
        ask(&around, "POST /type?text=a+b"),
        then("typed 3 characters")
    );
    assert_eq!(ask(&around, "POST /type"), then("typed 0 characters"));
    let typed = vec![Key::Character(97), Key::Virtual(32), Key::Character(98)];
    assert_eq!(
        *around.pressed.borrow(),
        [
            Input::Keys(vec![Key::Virtual(13)]),
            Input::Keys(typed),
            Input::Keys(vec![])
        ]
    );
    // Never what was typed.
    assert_eq!(
        noted(&around)[..3],
        [
            "command key enter HTTP=200 focus=RustGridHost#Host",
            "command key nothing HTTP=200 focus=RustGridHost#Host",
            "command type characters=3 HTTP=200 focus=RustGridHost#Host"
        ]
    );
}

#[test]
fn a_program_that_cannot_press_says_so() {
    let around = Fake {
        cannot_press: true,
        ..on_a_page()
    };
    let then = said(OK, &format!("input injection unavailable; {ELEMENT}\n"));
    assert_eq!(ask(&around, "POST /key/enter"), then);
    assert_eq!(ask(&around, "POST /type?text=a"), then);
    let focus = said(OK, &format!("{ELEMENT}\n"));
    assert_eq!(ask(&around, "POST /press/a"), focus);
}

#[test]
fn a_wait_outlasts_a_busy_window() {
    let around = |busy_until| Fake {
        busy_until,
        ..Fake::default()
    };
    let opens = around(5000);
    assert_eq!(ask(&opens, "GET /wait?for=loaded&timeout=15000").0, OK);
    assert_eq!(opens.clock.get(), 5000);
    // Until its own limit.
    let never = around(20_000);
    let refused = ask(&never, "GET /wait?for=loaded&timeout=15000");
    assert_eq!(refused, said(UNAVAILABLE, "busy\n"));
    assert_eq!(never.clock.get(), 15_000);
}

#[test]
fn a_busy_window_gives_an_answer_too() {
    let around = Fake {
        is_busy: true,
        ..Fake::default()
    };
    let busy = said(UNAVAILABLE, "busy\n");
    for line in [
        "GET /where",
        "GET /wait?for=loaded",
        "POST /key/enter",
        "POST /press/x",
    ] {
        assert_eq!(ask(&around, line), busy, "{line}");
    }
    let noted = noted(&around);
    assert_eq!(noted[0], "command key enter HTTP=503 focus=none");
}

#[test]
fn the_pictures_of_the_last_pages_are_read_and_cleared() {
    let around = Fake::default();
    assert_eq!(
        ask(&around, "GET /artwork-loads"),
        said(OK, "clears=false\n")
    );
    assert_eq!(
        ask(&around, "POST /artwork-loads"),
        said(OK, "clears=true\n")
    );
    let refused = said(BAD_REQUEST, "usage: POST /artwork-loads\n");
    assert_eq!(ask(&around, "POST /artwork-loads?x=1"), refused);
}

#[test]
fn the_commands_that_go_somewhere_are_answered_here() {
    let around = Fake::default();
    let nobody = said("409 Conflict", "no profile selected\n");
    for target in ["home", "open?id=a", "play?id=a", "play-url?url=http://a/b"] {
        assert_eq!(ask(&around, &format!("POST /{target}")), nobody);
    }
    assert_eq!(
        noted(&around),
        [
            "command home HTTP=409 focus=none",
            "command open content=a HTTP=409 focus=none",
            "command play content=a HTTP=409 focus=none",
            "command play-url [redacted-url] HTTP=409 focus=none",
        ]
    );
    let routes = said(NOT_FOUND, &routes::unknown());
    assert_eq!(ask(&around, "GET /home"), routes);
    assert!(around.asked.borrow().is_empty());
}

#[test]
fn the_network_limits_are_read_and_set() {
    let around = Fake::default();
    let mode = |mode: &str| {
        let text = format!("Network limits: {mode}; applies to the next playback attempt\n");
        said(OK, &text)
    };
    assert_eq!(ask(&around, "GET /network-limits"), mode("on"));
    let refused = said(BAD_REQUEST, "network-limits requires mode=on|off|default\n");
    for query in ["", "?mode=x", "?mode=", "?on=1", "?mode=off&x=1"] {
        assert_eq!(
            ask(&around, &format!("POST /network-limits{query}")),
            refused
        );
    }
    assert_eq!(ask(&around, "POST /network-limits?mode=off"), mode("off"));
    assert_eq!(ask(&around, "GET /network-limits"), mode("off"));
    assert_eq!(
        ask(&around, "POST /network-limits?mode=default"),
        mode("on")
    );
    ask(&around, "POST /play?id=a");
    assert_eq!(ask(&around, "GET /network-limits"), mode("off"));
    assert_eq!(
        ask(&around, "PUT /network-limits"),
        said(NOT_FOUND, &routes::unknown())
    );
}
