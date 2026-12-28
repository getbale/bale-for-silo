//! `home`, `open`, `play` and `play-url`: goes there as the pages themselves do, and answers once what was asked for is there.
//! It never picks a profile, and whatever the viewer does meanwhile wins.

mod asked;
#[cfg(test)]
mod tests;
mod title;

use std::sync::{Arc, Mutex, MutexGuard, TryLockError};

use bale_core::catalog::title::Title;

pub use self::asked::AskedFile;
use self::asked::{AskedTitle, FILE_USAGE, TITLE_USAGE};
use super::Around;
use super::answer::{Answer, FAILED, TIMEOUT, UNAVAILABLE};
use super::ids::identity;
use super::request::{Query, Request};
use super::screen::Screen;
use crate::navigation::host::Viewer;
use crate::player_flow::debug::Command;
use crate::player_flow::described::Comes;

const OPENS_MS: u64 = 30_000;
/// A film may have to be asked for twice, and to wait for a transcode.
const PLAYS_MS: u64 = 90_000;
/// Between two looks.
const PAUSE_MS: u64 = 50;
/// `E_FAIL`: a failure's own text may have an address in it.
const FAIL: u32 = 0x8000_4005;

/// What the window shows, as far as it matters for getting somewhere.
#[derive(Clone, Debug, Default)]
pub struct Scene {
    /// None: nobody is signed in.
    pub viewer: Option<Viewer>,
    /// The page on screen if it is a title's.
    pub title: Option<u64>,
    pub player: Option<Player>,
    /// Without the names of what is on it, and without what the player says.
    pub screen: Screen,
}

/// The player on screen.
#[derive(Clone, Debug, PartialEq)]
pub struct Player {
    /// Another visit has another one.
    pub number: u64,
    pub comes: Comes,
    /// Why it failed: a status and a text.
    pub failure: (&'static str, String),
}

/// What is done on the way.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    /// A new shell: a Home that is there from before must not count.
    OpenHome,
    OpenTitle(String),
    /// Back leads from it to the page below, never to a player that was stopped.
    OpenFile(AskedFile),
    /// The title's page plays this version of its title from now on.
    PickFile {
        page: u64,
        file: String,
    },
    /// Its Play is pressed.
    Play {
        page: u64,
        start: Option<f64>,
    },
    /// The focus goes to its first button, which is Play where there is one.
    FocusPlay {
        page: u64,
    },
}

/// Why there is no title.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoTitle {
    /// The server has none.
    Gone,
    Failed,
    TimedOut,
}

/// The window and the player, for whoever goes somewhere in them. What the window's thread doesn't begin within the time that is
/// left it never does; the refusal then has the status [`UNAVAILABLE`].
pub trait Window {
    /// Held by the one command that is on its way.
    fn way(&self) -> &Mutex<()>;
    fn scene(&self, limit_ms: u64) -> Result<Scene, Answer>;
    fn act(&self, act: Act, limit_ms: u64) -> Result<(), Answer>;
    /// The player's answer to a command. None: it has none in time.
    fn command_player(&self, player: u64, command: Command, limit_ms: u64) -> Option<Answer>;
    /// A title as the server has it now, read for this page: it then has it at hand too.
    fn read_title(&self, page: u64, id: &str, limit_ms: u64) -> Result<Arc<Title>, NoTitle>;
}

// ---- The commands

pub fn home(query: &Query, around: &impl Around) -> Answer {
    if !query.is_empty() {
        return Answer::bad("home takes no arguments\n");
    }
    go(around, "debug navigation", OPENS_MS, Trip::home)
}

pub fn title(request: &Request, around: &impl Around) -> Answer {
    let plays = request.path == "/play";
    let Some(asked) = AskedTitle::read(&request.query, plays) else {
        return Answer::bad(TITLE_USAGE);
    };
    if plays {
        around.network_limits().debugs();
    }
    let limit = if plays { PLAYS_MS } else { OPENS_MS };
    go(around, "debug navigation", limit, |trip| {
        trip.title(&asked, plays)
    })
}

pub fn file(query: &Query, around: &impl Around) -> Answer {
    let Some(asked) = AskedFile::read(query) else {
        return Answer::bad(FILE_USAGE);
    };
    go(around, "debug file navigation", PLAYS_MS, |trip| {
        trip.file(asked)
    })
}

/// How the history has the command. Never with an address.
pub fn noted_as(request: &Request) -> Option<String> {
    let path = request.path.as_str();
    match path {
        "/open" | "/play" => {
            let content = identity(request.query.get("id"));
            Some(format!("{} content={content}", &path[1..]))
        }
        "/play-url" => Some("play-url [redacted-url]".to_owned()),
        "/home" => Some("home".to_owned()),
        _ => None,
    }
}

/// The sample of Home comes and goes as the host has it, but not while another command is on its way, nor another while it is.
pub fn sample_of_home(request: &Request, around: &impl Around) -> Option<Answer> {
    let held = hold(around.way());
    let action = request.query.get("action");
    let goes = request.query.has_only(&["action"]) && matches!(action, Some("open" | "close"));
    if goes && held.is_none() {
        return Some(Answer::conflict(ON_ITS_WAY));
    }
    around.ask_host(request)
}

// ---- On the way

const ON_ITS_WAY: &str = "another debug navigation is in progress\n";

/// Why a command doesn't get there.
#[derive(Debug)]
enum Halt {
    Says(Answer),
    TimedOut,
    Failed,
}

impl From<Answer> for Halt {
    fn from(refused: Answer) -> Self {
        // A window that had no time until the end.
        if refused.status == UNAVAILABLE {
            Self::TimedOut
        } else {
            Self::Says(refused)
        }
    }
}

fn conflict(text: &str) -> Halt {
    Halt::Says(Answer::conflict(text))
}

fn failed(text: &str) -> Halt {
    Halt::Says(Answer::text(FAILED, text))
}

struct Trip<'a, A> {
    around: &'a A,
    until_ms: u64,
    /// Who was there when it began.
    viewer: Viewer,
}

fn go<'a, A: Around>(
    around: &'a A,
    what: &str,
    limit_ms: u64,
    goes: impl FnOnce(&Trip<'a, A>) -> Result<Answer, Halt>,
) -> Answer {
    let Some(_held) = hold(around.way()) else {
        return Answer::conflict(ON_ITS_WAY);
    };
    let until_ms = around.now_ms() + limit_ms;
    match Trip::begin(around, until_ms).and_then(|trip| goes(&trip)) {
        Ok(answer) | Err(Halt::Says(answer)) => answer,
        Err(Halt::TimedOut) => {
            Answer::text(TIMEOUT, format!("{what} timed out\n{}", summary(around)))
        }
        Err(Halt::Failed) => Answer::text(FAILED, format!("{what} failed hr=0x{FAIL:08X}\n")),
    }
}

/// None: another command has it.
fn hold(way: &Mutex<()>) -> Option<MutexGuard<'_, ()>> {
    match way.try_lock() {
        Ok(held) => Some(held),
        // The command that had it panicked.
        Err(TryLockError::Poisoned(held)) => Some(held.into_inner()),
        Err(TryLockError::WouldBlock) => None,
    }
}

/// What is on screen, at the end of an answer.
fn summary(around: &impl Around) -> String {
    match around.screen(false) {
        Ok(screen) => describe(&screen),
        Err(refused) => String::from_utf8_lossy(&refused.body).into_owned(),
    }
}

fn describe(screen: &Screen) -> String {
    let page = screen.page_line();
    let Some(player) = &screen.player else {
        return format!("Page: {page}\nFocus: {}\n", screen.focus.describe());
    };
    let delivery = identity(Some(player.delivery.as_deref().unwrap_or("none")));
    format!(
        "Page: {page}\nPlayer: {}\nPlan: delivery={delivery}\n{}",
        player.playback, player.diagnostics
    )
}

impl<'a, A: Around> Trip<'a, A> {
    /// A player on screen is stopped first, as with Back: no decoder and no session may live on behind another page.
    fn begin(around: &'a A, until_ms: u64) -> Result<Self, Halt> {
        let limit_ms = until_ms.saturating_sub(around.now_ms());
        let scene = around.scene(limit_ms)?;
        let has_profile = |viewer: &Viewer| {
            let profile = viewer.profile.as_deref();
            profile.is_some_and(|profile| !profile.is_empty())
        };
        let Some(viewer) = scene.viewer.filter(has_profile) else {
            return Err(conflict("no profile selected\n"));
        };
        let trip = Self {
            around,
            until_ms,
            viewer,
        };
        if let Some(player) = scene.player {
            trip.stop(player.number)?;
        }
        Ok(trip)
    }

    fn stop(&self, player: u64) -> Result<(), Halt> {
        let left = self.time_left()?;
        // Whatever it answers, it has stopped by then.
        let stopped = self.around.command_player(player, Command::Stop, left);
        stopped.ok_or(Halt::TimedOut)?;
        let scene = self.scene()?;
        let is_there = scene
            .player
            .as_ref()
            .is_some_and(|now| now.number == player);
        if self.is_same_viewer(&scene) && is_there {
            return Ok(());
        }
        Err(conflict(
            "navigation or profile changed while stopping the player\n",
        ))
    }

    // ---- The clock and the window

    fn time_left(&self) -> Result<u64, Halt> {
        let left = self.until_ms.saturating_sub(self.around.now_ms());
        Some(left).filter(|left| *left > 0).ok_or(Halt::TimedOut)
    }

    fn scene(&self) -> Result<Scene, Halt> {
        Ok(self.around.scene(self.time_left()?)?)
    }

    fn act(&self, act: Act) -> Result<(), Halt> {
        Ok(self.around.act(act, self.time_left()?)?)
    }

    fn is_same_viewer(&self, scene: &Scene) -> bool {
        scene.viewer.as_ref() == Some(&self.viewer)
    }

    /// Looks until there is something to say.
    fn watch<T>(&self, mut look: impl FnMut(&Scene) -> Option<T>) -> Result<T, Halt> {
        loop {
            if let Some(seen) = look(&self.scene()?) {
                return Ok(seen);
            }
            self.around.sleep(self.time_left()?.min(PAUSE_MS));
        }
    }

    // ---- Home and the player

    fn home(&self) -> Result<Answer, Halt> {
        self.act(Act::OpenHome)?;
        if self.scene()?.screen.shell.is_none() {
            return Err(failed("Home navigation failed\n"));
        }
        let is_there = self.watch(|scene| {
            if !self.is_same_viewer(scene) || scene.screen.shell.is_none() {
                return Some(false);
            }
            (scene.screen.is_home_ready() && !scene.screen.is_fading).then_some(true)
        })?;
        if !is_there {
            return Err(conflict("Home navigation was superseded\n"));
        }
        let summary = summary(self.around);
        Ok(Answer::ok(format!("{summary}Back stack: empty\n")))
    }

    fn file(&self, asked: AskedFile) -> Result<Answer, Halt> {
        self.check_nothing_is_open(&self.scene()?)?;
        self.act(Act::OpenFile(asked))?;
        match self.scene()?.player {
            Some(player) => self.play(player.number),
            None => Err(failed("Player navigation failed\n")),
        }
    }

    /// A menu or a dialog would stand over the film.
    fn check_nothing_is_open(&self, scene: &Scene) -> Result<(), Halt> {
        let is_over = |open: &super::screen::Open| open.kind != "toast";
        if scene.screen.open.iter().any(is_over) {
            return Err(conflict("dismiss the open overlay before playback\n"));
        }
        Ok(())
    }

    /// Until this player plays, or has failed.
    fn play(&self, player: u64) -> Result<Answer, Halt> {
        let ended = self.watch(|scene| {
            let shown = scene.player.as_ref().filter(|now| now.number == player);
            let Some(shown) = shown.filter(|_| self.is_same_viewer(scene)) else {
                return Some(None);
            };
            let is_over = match shown.comes {
                Comes::NotYet => false,
                Comes::IsThere => !scene.screen.is_fading,
                Comes::Failed => true,
            };
            is_over.then(|| Some(shown.clone()))
        })?;
        let Some(player) = ended else {
            return Err(conflict("player navigation was superseded\n"));
        };
        let summary = summary(self.around);
        if player.comes == Comes::Failed {
            let (status, why) = player.failure;
            return Ok(Answer::text(status, why + &summary));
        }
        Ok(Answer::ok(summary))
    }
}
