use std::cell::{Cell, RefCell};

use super::*;
use crate::debug_server;
use crate::debug_server::answer::{BAD_REQUEST, CONFLICT, NOT_FOUND, OK};
use crate::debug_server::history::History;
use crate::debug_server::keys::Input;
use crate::debug_server::network_limits::NetworkLimits;
use crate::debug_server::player_switches::PlayerSwitches;
use crate::debug_server::playing::{Playing, Reads, Said};
use crate::debug_server::screen::{self, Focus, Open, Place};
use crate::debug_server::stage::Staged;
use crate::debug_server::suboverlay::{Drawn, Subtitles};

const FILM: &str = "movie-1";
const PAGE: u64 = 7;
const PLAYER: u64 = 3;

type Later = Box<dyn FnOnce(&mut Stage)>;

/// A window, with a page, a player and a server. An act does at once what it is for, unless a field says otherwise.
struct Stage {
    viewer: Option<Viewer>,
    title: Option<u64>,
    state: &'static str,
    content: &'static str,
    play: &'static str,
    file: Option<String>,
    picks: u32,
    is_opening: bool,
    is_fading: bool,
    open: Vec<Open>,
    home: Option<&'static str>,
    player: Option<Player>,
    diagnostics: String,
    did: Vec<Act>,
    commands: Vec<(u64, Command)>,
    asked: Vec<String>,
    /// What a title's page or a player does with an act.
    ignores_acts: bool,
    ignores_files: bool,
    /// Who opens has this player.
    comes: Option<Comes>,
    /// The server's versions of the film.
    versions: Vec<&'static str>,
    answers: Option<(&'static str, &'static str)>,
    fails: Option<NoTitle>,
    /// What changes while the server is asked, or while a player stops.
    meanwhile: Option<Later>,
}

impl Default for Stage {
    fn default() -> Self {
        Self {
            viewer: Some(viewer("profile")),
            title: None,
            state: "loaded",
            content: FILM,
            play: FILM,
            file: None,
            picks: 0,
            is_opening: false,
            is_fading: false,
            open: Vec::new(),
            home: None,
            player: None,
            diagnostics: String::new(),
            did: Vec::new(),
            commands: Vec::new(),
            asked: Vec::new(),
            ignores_acts: false,
            ignores_files: false,
            comes: Some(Comes::IsThere),
            versions: vec!["file-hd", "file-uhd"],
            answers: None,
            fails: None,
            meanwhile: None,
        }
    }
}

fn viewer(profile: &str) -> Viewer {
    Viewer {
        session: 1,
        profile: Some(profile.to_owned()),
    }
}

fn player(number: u64, comes: Comes) -> Player {
    Player {
        number,
        comes,
        failure: (CONFLICT, "it can't be played\n".to_owned()),
    }
}

impl Stage {
    fn act(&mut self, act: Act) {
        self.did.push(act.clone());
        if self.ignores_acts {
            return;
        }
        match act {
            Act::OpenHome => {
                (self.home, self.title, self.player) = (Some("content"), None, None);
            }
            Act::OpenTitle(_) => (self.home, self.title, self.player) = (None, Some(PAGE), None),
            Act::OpenFile(_) => self.opens(),
            Act::PickFile { file, .. } if !self.ignores_files => self.file = Some(file),
            Act::Play { .. } => self.opens(),
            _ => {}
        }
    }

    fn opens(&mut self) {
        self.player = self.comes.map(|comes| player(PLAYER + 1, comes));
    }

    fn screen(&self) -> Screen {
        let description = format!(
            "Detail: state={} content={} episode=none library=none play={} file={} cast=false picks={} opening={}",
            self.state,
            self.content,
            self.play,
            self.file.as_deref().unwrap_or("auto"),
            self.picks,
            self.is_opening
        );
        let home = self.home.map(|state| format!("landing=home state={state}"));
        let shell = home
            .as_ref()
            .map(|_| "\ntab=Home tabs=5 root=home".to_owned());
        Screen {
            place: match (&self.player, self.title) {
                (Some(_), _) => Place::Player,
                _ => Place::Page,
            },
            is_home: home.is_some(),
            page: home.unwrap_or(if self.player.is_some() {
                String::new()
            } else {
                description
            }),
            shell,
            is_fading: self.is_fading,
            open: self.open.clone(),
            player: self.player.as_ref().map(|_| screen::Player {
                playback: "state=playing".into(),
                delivery: Some("original_http".into()),
                diagnostics: self.diagnostics.clone(),
                ..screen::Player::default()
            }),
            focus: Focus::Drawn("Play".into()),
            ..Screen::default()
        }
    }

    fn read(&mut self, id: &str) -> Result<Arc<Title>, NoTitle> {
        self.asked.push(id.to_owned());
        if let Some(change) = self.meanwhile.take() {
            change(self);
        }
        if let Some(why) = self.fails {
            return Err(why);
        }
        let (id, kind) = self.answers.unwrap_or((self.play, "movie"));
        let version = |file: &&str| serde_json::json!({ "file_id": file });
        let versions: Vec<_> = self.versions.iter().map(version).collect();
        let answer = serde_json::json!({ "content_id": id, "type": kind, "versions": versions });
        Ok(Arc::new(
            Title::read(answer.to_string().as_bytes(), "").unwrap(),
        ))
    }
}

#[derive(Default)]
struct Fake {
    stage: RefCell<Stage>,
    /// What changes at a time.
    later: RefCell<Vec<(u64, Later)>>,
    way: Mutex<()>,
    limits: NetworkLimits,
    history: History,
    clock: Cell<u64>,
    /// The window's thread has no time until then.
    busy_until: Cell<u64>,
}

impl Fake {
    fn with(change: impl FnOnce(&mut Stage)) -> Self {
        let around = Self::default();
        change(&mut around.stage.borrow_mut());
        around
    }

    fn at(self, ms: u64, change: impl FnOnce(&mut Stage) + 'static) -> Self {
        self.later.borrow_mut().push((ms, Box::new(change)));
        self
    }

    /// What was due by now has happened.
    fn window(&self, limit_ms: u64) -> Result<(), Answer> {
        if self.busy_until.get() > self.clock.get() {
            self.clock.set(
                self.busy_until
                    .get()
                    .min(self.clock.get().saturating_add(limit_ms)),
            );
            if self.busy_until.get() > self.clock.get() {
                return Err(Answer::text(UNAVAILABLE, "busy\n"));
            }
        }
        let later = std::mem::take(&mut *self.later.borrow_mut());
        for (at, change) in later {
            if at <= self.clock.get() {
                change(&mut self.stage.borrow_mut());
            } else {
                self.later.borrow_mut().push((at, change));
            }
        }
        Ok(())
    }

    fn did(&self) -> Vec<Act> {
        self.stage.borrow().did.clone()
    }
}

impl Window for Fake {
    fn way(&self) -> &Mutex<()> {
        &self.way
    }

    fn scene(&self, limit_ms: u64) -> Result<Scene, Answer> {
        self.window(limit_ms)?;
        let stage = self.stage.borrow();
        Ok(Scene {
            viewer: stage.viewer.clone(),
            title: stage.title.filter(|_| stage.player.is_none()),
            player: stage.player.clone(),
            screen: Screen {
                player: None,
                ..stage.screen()
            },
        })
    }

    fn act(&self, act: Act, limit_ms: u64) -> Result<(), Answer> {
        self.window(limit_ms)?;
        self.stage.borrow_mut().act(act);
        Ok(())
    }

    fn command_player(&self, player: u64, command: Command, _: u64) -> Option<Answer> {
        let mut stage = self.stage.borrow_mut();
        stage.commands.push((player, command));
        if let Some(change) = stage.meanwhile.take() {
            change(&mut stage);
        }
        (!stage.ignores_acts).then(|| Answer::ok(""))
    }

    fn read_title(&self, page: u64, id: &str, _: u64) -> Result<Arc<Title>, NoTitle> {
        assert_eq!(page, PAGE);
        self.stage.borrow_mut().read(id)
    }
}

impl Playing for Fake {
    fn read_player(&self, _: Reads) -> Result<Said, Answer> {
        panic!("going somewhere reads the scene")
    }

    fn order_player(&self, _: Command) -> Result<Option<Answer>, Answer> {
        panic!("going somewhere knows which player it is")
    }

    fn player_rows(&self) -> Result<Option<Vec<(String, String)>>, Answer> {
        panic!("going somewhere reads the scene")
    }

    fn show_other_rows(&self) -> Result<(), Answer> {
        panic!("going somewhere hides no rows")
    }

    fn frame_trace(&self, _: bool) -> Result<Option<String>, Answer> {
        panic!("going somewhere reads the scene")
    }

    fn draw_subtitles(&self, _: Option<Subtitles>) -> Result<Option<Drawn>, Answer> {
        panic!("going somewhere draws nothing")
    }
}

impl Staged for Fake {
    fn on_stage(
        &self,
        _: impl FnOnce(&mut dyn debug_server::stage::Stage) -> Answer + Send + 'static,
    ) -> Answer {
        panic!("going somewhere has a way of its own")
    }
}

impl Around for Fake {
    fn log(&self, _: &str) {}

    fn log_since(&self, _: i64) -> (Vec<String>, i64) {
        (Vec::new(), 0)
    }

    fn history(&self) -> &History {
        &self.history
    }

    fn note(&self, _: &str, _: &str) {}

    fn screen(&self, _: bool) -> Result<Screen, Answer> {
        self.window(4000)?;
        Ok(self.stage.borrow().screen())
    }

    fn press(&self, _: Input) -> Result<bool, Answer> {
        panic!("going somewhere presses nothing")
    }

    fn artwork_loads(&self, _: bool) -> Result<String, Answer> {
        Ok(String::new())
    }

    fn network_limits(&self) -> &NetworkLimits {
        &self.limits
    }

    fn switches(&self) -> &PlayerSwitches {
        panic!("going somewhere sets nothing")
    }

    fn media(&self) -> &dyn debug_server::media::Media {
        panic!("going somewhere uses no tool")
    }

    fn packet_library(&self) -> String {
        String::new()
    }

    fn connection(&self) -> Result<String, Answer> {
        Ok(String::new())
    }

    fn check_connection(&self) {}

    fn test_connection(&self) -> bool {
        false
    }

    fn fail_next_call(&self, _: &str, _: bool) {}

    fn now_ms(&self) -> u64 {
        self.clock.get()
    }

    fn sleep(&self, ms: u64) {
        self.clock.set(self.clock.get() + ms);
    }

    fn ask_host(&self, _: &Request) -> Option<Answer> {
        None
    }
}

fn ask(around: &Fake, target: &str) -> (String, String) {
    let request = Request::read(&format!("POST {target} HTTP/1.1")).unwrap();
    let answer = match request.path.as_str() {
        "/home" => home(&request.query, around),
        "/play-url" => file(&request.query, around),
        _ => title(&request, around),
    };
    let (status, text) = answer.read();
    (status.to_owned(), text.to_owned())
}

fn said(status: &str, text: &str) -> (String, String) {
    (status.to_owned(), text.to_owned())
}

const DETAIL: &str =
    "Page: RustAppPage Detail: state=loaded content=movie-1 episode=none library=none play=movie-1";
const FOCUS: &str = "Focus: RustGridHost#Host (focused) text=\"\"\n";
const PLAYS: &str = "Page: PlayerPage\nPlayer: state=playing\nPlan: delivery=original_http\n";

// ---- Before anything happens

#[test]
fn a_request_that_is_wrong_does_nothing() {
    let around = Fake::default();
    let refused = |target: &str, usage: &str| {
        assert_eq!(ask(&around, target), said(BAD_REQUEST, usage), "{target}");
    };
    refused("/home?x=1", "home takes no arguments\n");
    refused("/open?id=a&start=0", TITLE_USAGE);
    refused("/play?id=a%2Fb", TITLE_USAGE);
    refused("/play-url?url=file:///x", FILE_USAGE);
    assert!(around.did().is_empty() && !around.limits.are_ignored());
}

#[test]
fn nobody_is_chosen_for_somebody_who_has_no_profile() {
    let nobody = |viewer: Option<Viewer>| {
        let around = Fake::with(|stage| stage.viewer = viewer);
        for target in ["/home", "/open?id=movie-1", "/play-url?url=http://a/b"] {
            let refused = said(CONFLICT, "no profile selected\n");
            assert_eq!(ask(&around, target), refused);
        }
        assert!(around.did().is_empty());
    };
    nobody(None);
    nobody(Some(viewer("")));
    nobody(Some(Viewer {
        session: 1,
        profile: None,
    }));
}

#[test]
fn one_command_at_a_time_is_on_its_way() {
    let around = Fake::default();
    let held = around.way.lock().unwrap();
    let refused = said(CONFLICT, "another debug navigation is in progress\n");
    assert_eq!(ask(&around, "/home"), refused);
    assert_eq!(ask(&around, "/play-url?url=http://a/b"), refused);
    drop(held);
    assert_eq!(ask(&around, "/home").0, OK);
    // It is free again, whatever became of the last one.
    assert_eq!(ask(&around, "/home").0, OK);
}

#[test]
fn a_command_that_panicked_keeps_the_way_for_nobody() {
    let around = Fake::default();
    let panics = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _held = around.way.lock();
        panic!("a command");
    }));
    assert!(panics.is_err());
    assert_eq!(ask(&around, "/home").0, OK);
}

// ---- A player that is on screen

#[test]
fn a_player_is_stopped_before_anything_else_opens() {
    for target in ["/home", "/open?id=movie-1", "/play-url?url=http://a/b"] {
        let around = Fake::with(|stage| stage.player = Some(player(PLAYER, Comes::IsThere)));
        assert_eq!(ask(&around, target).0, OK);
        assert_eq!(around.stage.borrow().commands, [(PLAYER, Command::Stop)]);
    }
}

#[test]
fn whoever_changes_something_while_the_player_stops_wins() {
    let changes: [fn(&mut Stage); 3] = [
        |stage| stage.player = None,
        |stage| stage.player = Some(player(PLAYER + 1, Comes::NotYet)),
        |stage| stage.viewer = Some(viewer("other")),
    ];
    for change in changes {
        let around = Fake::with(|stage| {
            stage.player = Some(player(PLAYER, Comes::IsThere));
            stage.meanwhile = Some(Box::new(change));
        });
        let text = "navigation or profile changed while stopping the player\n";
        assert_eq!(ask(&around, "/home"), said(CONFLICT, text));
        assert!(around.did().is_empty());
    }
}

#[test]
fn a_player_that_never_stops_is_waited_for_until_the_end() {
    let around = Fake::with(|stage| {
        stage.player = Some(player(PLAYER, Comes::IsThere));
        stage.ignores_acts = true;
    });
    let text = format!("debug navigation timed out\n{PLAYS}");
    assert_eq!(ask(&around, "/home"), said(TIMEOUT, &text));
}

// ---- Home

#[test]
fn home_is_there_once_it_is_read_and_has_come_in() {
    let around = Fake::with(|stage| stage.is_fading = true)
        .at(100, |stage| stage.home = Some("loading"))
        .at(400, |stage| stage.home = Some("content"))
        .at(700, |stage| stage.is_fading = false);
    around.clock.set(100);
    let text = format!(
        "Page: RustAppPage tab=Home landing=home state=content\n{FOCUS}Back stack: empty\n"
    );
    assert_eq!(ask(&around, "/home"), said(OK, &text));
    assert_eq!(around.did(), [Act::OpenHome]);
    assert_eq!(around.clock.get(), 700);
}

#[test]
fn a_home_that_does_not_come_is_a_failure() {
    let around = Fake::with(|stage| stage.ignores_acts = true);
    assert_eq!(
        ask(&around, "/home"),
        said(FAILED, "Home navigation failed\n")
    );
}

#[test]
fn a_home_that_is_left_is_no_answer() {
    let changes: [fn(&mut Stage); 2] = [
        |stage| stage.home = None,
        |stage| stage.viewer = Some(viewer("other")),
    ];
    for change in changes {
        let around = Fake::with(|stage| stage.is_fading = true).at(200, change);
        let superseded = said(CONFLICT, "Home navigation was superseded\n");
        assert_eq!(ask(&around, "/home"), superseded);
    }
}

#[test]
fn a_home_that_takes_too_long_is_told_as_it_is() {
    let around = Fake::with(|stage| stage.is_fading = true);
    let text = format!(
        "debug navigation timed out\nPage: RustAppPage tab=Home landing=home state=content\n{FOCUS}"
    );
    assert_eq!(ask(&around, "/home"), said(TIMEOUT, &text));
    assert_eq!(around.clock.get(), 30_000);
}

#[test]
fn a_window_that_is_busy_only_takes_longer() {
    let around = Fake::default();
    around.busy_until.set(10_000);
    assert_eq!(ask(&around, "/home").0, OK);
    let around = Fake::default();
    around.busy_until.set(60_000);
    let text = "debug navigation timed out\nbusy\n";
    assert_eq!(ask(&around, "/home"), said(TIMEOUT, text));
    assert!(around.did().is_empty());
}

// ---- A title

#[test]
fn a_title_opens_as_it_is_with_the_focus_on_play() {
    let around =
        Fake::with(|stage| stage.state = "loading").at(500, |stage| stage.state = "loaded");
    let text = format!(
        "{DETAIL} file=auto cast=false picks=0 opening=false\n{FOCUS}Status: loaded\nSelection: content=movie-1 file=auto\n"
    );
    assert_eq!(ask(&around, "/open?id=movie-1"), said(OK, &text));
    let focus = Act::FocusPlay { page: PAGE };
    assert_eq!(around.did(), [Act::OpenTitle(FILM.into()), focus]);
    // The page's own title is good enough.
    assert!(around.stage.borrow().asked.is_empty());
    assert!(!around.limits.are_ignored());
}

#[test]
fn a_title_that_does_not_come_is_told() {
    let open = |around: &Fake| ask(around, "/open?id=movie-1");
    let around = Fake::with(|stage| stage.ignores_acts = true);
    assert_eq!(open(&around), said(FAILED, "Detail navigation failed\n"));
    let around = Fake::with(|stage| stage.state = "not-found");
    assert_eq!(open(&around), said(NOT_FOUND, "unknown content id\n"));
    let around = Fake::with(|stage| stage.state = "failed");
    assert_eq!(open(&around), said(FAILED, "Detail load failed\n"));
    let superseded = said(CONFLICT, "Detail navigation was superseded\n");
    let around = Fake::with(|stage| stage.state = "loading").at(90, |stage| stage.title = Some(8));
    assert_eq!(open(&around), superseded);
    let around = Fake::with(|stage| stage.is_fading = true).at(90, |stage| stage.viewer = None);
    assert_eq!(open(&around), superseded);
}

#[test]
fn a_title_without_play_has_nothing_to_start() {
    let around = Fake::with(|stage| stage.play = "none");
    let refused = said(CONFLICT, "Detail has no Play\n");
    assert_eq!(ask(&around, "/open?id=movie-1"), refused);
    let around = Fake::with(|stage| stage.play = "none");
    let refused = said(CONFLICT, "Detail Play target is not ready\n");
    assert_eq!(ask(&around, "/open?id=movie-1&file=file-hd"), refused);
    assert!(around.stage.borrow().asked.is_empty());
    assert_eq!(around.did(), [Act::OpenTitle(FILM.into())]);
}

#[test]
fn the_page_of_something_else_is_no_answer() {
    let around = Fake::default();
    let refused = said(
        CONFLICT,
        "requested content is not the Detail Play target\n",
    );
    assert_eq!(ask(&around, "/play?id=other"), refused);
    assert_eq!(around.did(), [Act::OpenTitle("other".into())]);
}

// ---- An exact version

fn picks(around: &Fake) -> (String, String) {
    ask(around, "/open?id=movie-1&file=file-uhd")
}

/// Nothing was picked, and the focus stays where it was.
fn assert_untouched(around: &Fake) {
    assert_eq!(around.did(), [Act::OpenTitle(FILM.into())]);
}

#[test]
fn a_version_is_looked_for_among_those_of_now() {
    let around = Fake::default();
    let (status, text) = picks(&around);
    assert_eq!(status, OK);
    assert!(text.ends_with("Status: loaded\nSelection: content=movie-1 file=file-uhd\n"));
    assert_eq!(around.stage.borrow().asked, [FILM]);
    let pick = Act::PickFile {
        page: PAGE,
        file: "file-uhd".into(),
    };
    let focus = Act::FocusPlay { page: PAGE };
    assert_eq!(around.did(), [Act::OpenTitle(FILM.into()), pick, focus]);
}

#[test]
fn a_version_that_is_unknown_now_is_never_replaced_by_another() {
    let around = Fake::with(|stage| stage.versions = vec!["file-hd"]);
    let text = "unknown file id for the Detail Play target (checked fresh server detail)\n";
    assert_eq!(picks(&around), said(NOT_FOUND, text));
    assert_untouched(&around);
}

#[test]
fn a_title_that_is_gone_from_the_server_is_told() {
    let around = Fake::with(|stage| stage.fails = Some(NoTitle::Gone));
    let text = "Detail Play target no longer exists on the server\n";
    assert_eq!(picks(&around), said(NOT_FOUND, text));
    assert_untouched(&around);
}

#[test]
fn a_server_that_does_not_answer_is_told_without_its_words() {
    let around = Fake::with(|stage| stage.fails = Some(NoTitle::Failed));
    let text = "debug navigation failed hr=0x80004005\n";
    assert_eq!(picks(&around), said(FAILED, text));
    let around = Fake::with(|stage| stage.fails = Some(NoTitle::TimedOut));
    let (status, text) = picks(&around);
    assert_eq!(status, TIMEOUT);
    assert!(text.starts_with("debug navigation timed out\nPage: RustAppPage Detail: "));
    assert_untouched(&around);
}

#[test]
fn no_version_comes_from_the_answer_about_something_else() {
    for answers in [("other-content", "movie"), (FILM, "series")] {
        let around = Fake::with(|stage| stage.answers = Some(answers));
        let text = "server detail does not describe the Detail Play target\n";
        assert_eq!(picks(&around), said(CONFLICT, text));
        assert_untouched(&around);
    }
}

#[test]
fn only_the_episode_that_plays_is_read_again() {
    for id in ["show", "1-1"] {
        let around = Fake::with(|stage| {
            (stage.content, stage.play) = ("show", "1-1");
            stage.answers = Some(("1-1", "episode"));
        });
        let target = format!("/open?id={id}&file=file-hd");
        assert_eq!(ask(&around, &target).0, OK);
        assert_eq!(around.stage.borrow().asked, ["1-1"]);
    }
}

#[test]
fn a_page_that_changed_while_the_server_was_asked_keeps_what_it_has() {
    let changed = "Detail target, playback choices or profile changed during file refresh\n";
    let elsewhere = "navigation or profile changed during file selection\n";
    type Change = fn(&mut Stage);
    let changes: [(Change, &str); 5] = [
        (|stage| stage.title = Some(8), elsewhere),
        (|stage| stage.viewer = Some(viewer("other")), elsewhere),
        (|stage| stage.play = "other", changed),
        (|stage| stage.state = "loading", changed),
        (|stage| stage.picks += 1, changed),
    ];
    for (change, text) in changes {
        // Whether the server still has it or not.
        for fails in [None, Some(NoTitle::Gone)] {
            let around = Fake::with(|stage| {
                stage.meanwhile = Some(Box::new(change));
                stage.fails = fails;
            });
            assert_eq!(picks(&around), said(CONFLICT, text));
            assert_untouched(&around);
        }
    }
}

#[test]
fn a_page_has_to_take_the_version() {
    let around = Fake::with(|stage| stage.ignores_files = true)
        .at(300, |stage| stage.file = Some("file-uhd".into()));
    assert_eq!(picks(&around).0, OK);
    assert_eq!(around.clock.get(), 300);
    let around = Fake::with(|stage| stage.ignores_files = true).at(300, |stage| stage.picks = 1);
    assert_eq!(picks(&around).0, CONFLICT);
    let did = around.did();
    assert!(!did.contains(&Act::FocusPlay { page: PAGE }));
}

// ---- Play

#[test]
fn play_is_pressed_and_the_film_waited_for() {
    for (query, start) in [
        ("", None),
        ("&start=0", Some(0.0)),
        ("&start=12.5", Some(12.5)),
    ] {
        let around = Fake::with(|stage| stage.comes = Some(Comes::NotYet))
            .at(20_000, |stage| {
                stage.player = Some(player(PLAYER + 1, Comes::IsThere));
                stage.is_fading = true;
            })
            .at(40_000, |stage| stage.is_fading = false);
        let played = ask(&around, &format!("/play?id=movie-1{query}"));
        assert_eq!(played, said(OK, PLAYS));
        assert_eq!(around.did().last(), Some(&Act::Play { page: PAGE, start }));
        assert_eq!(around.clock.get(), 40_000);
        // From now on the server's limits don't count.
        assert!(around.limits.are_ignored());
    }
}

#[test]
fn a_page_may_take_its_time_to_open_the_player() {
    let slow = || {
        Fake::with(|stage| {
            stage.comes = None;
            stage.is_opening = true;
        })
    };
    let around = slow().at(600, |stage| {
        stage.player = Some(player(PLAYER + 1, Comes::IsThere));
    });
    assert_eq!(ask(&around, "/play?id=movie-1"), said(OK, PLAYS));
    let around = slow().at(600, |stage| stage.is_opening = false);
    let text = "Detail Play handoff failed; no player opened\n";
    assert_eq!(ask(&around, "/play?id=movie-1"), said(CONFLICT, text));
    let around = slow().at(600, |stage| stage.viewer = None);
    let text = "profile changed during playback handoff\n";
    assert_eq!(ask(&around, "/play?id=movie-1"), said(CONFLICT, text));
}

#[test]
fn nothing_plays_behind_what_is_open() {
    let open = |kind| Open {
        kind,
        title: "One".into(),
    };
    let targets = ["/play?id=movie-1", "/play-url?url=http://a/b"];
    for target in targets {
        for kind in ["menu", "dialog"] {
            let around = Fake::with(|stage| stage.open = vec![open(kind)]);
            let text = "dismiss the open overlay before playback\n";
            assert_eq!(ask(&around, target), said(CONFLICT, text));
        }
        let around = Fake::with(|stage| stage.open = vec![open("toast")]);
        assert_eq!(ask(&around, target).0, OK);
    }
}

#[test]
fn a_film_that_fails_says_why() {
    let around = Fake::with(|stage| stage.comes = Some(Comes::Failed));
    let text = format!("it can't be played\n{PLAYS}");
    assert_eq!(ask(&around, "/play?id=movie-1"), said(CONFLICT, &text));
}

#[test]
fn a_player_that_is_left_is_no_answer() {
    let changes: [fn(&mut Stage); 3] = [
        |stage| stage.player = None,
        |stage| stage.player = Some(player(PLAYER + 2, Comes::IsThere)),
        |stage| stage.viewer = Some(viewer("other")),
    ];
    for change in changes {
        let around = Fake::with(|stage| stage.comes = Some(Comes::NotYet)).at(500, change);
        let superseded = said(CONFLICT, "player navigation was superseded\n");
        assert_eq!(ask(&around, "/play?id=movie-1"), superseded);
    }
}

#[test]
fn a_play_has_a_minute_and_a_half() {
    let around = Fake::with(|stage| stage.comes = Some(Comes::NotYet));
    let text = format!("debug navigation timed out\n{PLAYS}");
    assert_eq!(ask(&around, "/play?id=movie-1"), said(TIMEOUT, &text));
    assert_eq!(around.clock.get(), 90_000);
}

// ---- A file without a server

#[test]
fn a_file_plays_over_whatever_is_on_screen() {
    let around = Fake::with(|stage| {
        stage.home = Some("content");
        stage.diagnostics = "Debug file: [redacted-url]\n".into();
    });
    let played = ask(&around, "/play-url?url=http://a/b.mkv&start=4&sub=2");
    let text = format!("{PLAYS}Debug file: [redacted-url]\n").replace(
        "PlayerPage\n",
        "PlayerPage tab=Home landing=home state=content\n",
    );
    assert_eq!(played, said(OK, &text));
    let file = AskedFile {
        address: "http://a/b.mkv".into(),
        start: Some(4.0),
        subtitle: Some(2),
    };
    assert_eq!(around.did(), [Act::OpenFile(file)]);
    // No server plays it.
    assert!(!around.limits.are_ignored());
}

#[test]
fn a_file_that_gets_no_player_is_a_failure() {
    let around = Fake::with(|stage| stage.comes = None);
    let text = "Player navigation failed\n";
    assert_eq!(ask(&around, "/play-url?url=http://a/b"), said(FAILED, text));
    let around = Fake::with(|stage| stage.comes = Some(Comes::NotYet));
    let text = format!("debug file navigation timed out\n{PLAYS}");
    assert_eq!(
        ask(&around, "/play-url?url=http://a/b"),
        said(TIMEOUT, &text)
    );
}

// ---- The history

#[test]
fn the_history_has_the_command_without_an_address() {
    let noted = |line: &str| noted_as(&Request::read(line).unwrap());
    let play = noted("POST /play?id=movie-1&start=4").unwrap();
    assert_eq!(play, "play content=movie-1");
    assert_eq!(noted("POST /open?id=a/b").unwrap(), "open content=redacted");
    let file = noted("POST /play-url?url=http://example.invalid/x").unwrap();
    assert_eq!(file, "play-url [redacted-url]");
    assert_eq!(noted("POST /home").unwrap(), "home");
    assert_eq!(noted("GET /where"), None);
}
