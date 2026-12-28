//! Leaving Bale and coming back: what the system says goes in ([`Event`]), what is to be done comes out ([`Step`]).
//!
//! The system waits for Bale each time it leaves the screen, and once more before it suspends it; each of these has a number
//! (`leave`) and ends with [`Step::Left`]. What takes long runs beside the window and says when it is done, so that the thread on
//! which the system says "suspending" is never blocked: the player needs it to close.
//!
//! A viewer who is back quickly finds everything as it was. Whatever frees memory looks first whether they are.

use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

/// What the system says, and what became of a step.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Event {
    /// Another app is in front, or the Xbox's Home.
    EnteredBackground { leave: u64 },
    /// Nothing of Bale runs any more after this many milliseconds, or as soon as [`Step::Left`] is done.
    Suspending { leave: u64, time_left_ms: u64 },
    /// It runs again. It can still be off screen.
    Resuming { is_visible: bool },
    /// It is in front again.
    LeftBackground,
    /// The window can be seen, or can't: also behind the Xbox's Guide, and at the start.
    Visible { is_visible: bool },
    /// [`Step::ClosePlayer`] is done.
    #[serde(skip)]
    PlayerClosed { leave: u64 },
    /// [`Step::SaveFilmServers`] is done.
    #[serde(skip)]
    FilmServersSaved { leave: u64 },
    /// [`Step::Collect`] is done, or took too long.
    Collected { leave: u64 },
}

/// What is to be done, in this order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// A test of the connection that runs measures nothing any more.
    EndSpeedTest,
    /// The pages give back what the driver caches and follow nothing on the server, or do so again.
    Power {
        is_on: bool,
    },
    /// The way between the pages hears that nobody looks: a profile that was closed can't be opened again without its PIN.
    NobodyLooks,
    /// MainTvActivity.kt looks for a server that doesn't answer only while the app can be seen.
    SearchForServer {
        is_on: bool,
    },
    /// Nothing is animated off screen: fades end now, and the player's closing doesn't wait for one.
    PagesRest,
    /// What the pages show is drawn again, and what they follow is read.
    PagesWake,
    ClosePlayer {
        leave: u64,
    },
    /// Which servers have HTTP/3. Windows may end the app without another word.
    SaveFilmServers {
        leave: u64,
    },
    /// What the last film left behind is freed: at most this long.
    Collect {
        leave: u64,
        wait: Duration,
    },
    /// The graphics devices that nobody uses go.
    ReleaseIdle {
        why: Why,
    },
    /// The system needn't wait any longer.
    Left {
        leave: u64,
    },
    ReadConnection,
    /// The Xbox's sound settings may have changed.
    ReadAudioOutput,
    /// A player that was closed goes back to the page it was opened from (behavior-spec PL-8).
    PlayerGoesBack,
}

/// Why Bale left, for the log.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Why {
    Background,
    Suspend,
}

/// How long the freeing of memory may take when the system sets no limit.
const LONGEST_COLLECTION: Duration = Duration::from_secs(3);
/// What a suspend's limit leaves for the steps after it.
const AFTER_COLLECTION: Duration = Duration::from_millis(250);

/// One time that the system waits for Bale.
#[derive(Debug)]
struct Leave {
    number: u64,
    why: Why,
    /// When the system stops waiting.
    deadline: Option<Instant>,
    /// [`ComingBack::returns`] when it began.
    returns: u64,
}

#[derive(Debug)]
pub struct ComingBack {
    is_visible: bool,
    is_away: bool,
    /// How often the viewer came back.
    returns: u64,
    leaves: Vec<Leave>,
}

impl Default for ComingBack {
    fn default() -> Self {
        Self {
            is_visible: true,
            is_away: false,
            returns: 0,
            leaves: Vec::new(),
        }
    }
}

impl ComingBack {
    /// Another app is in front, or Bale is suspended.
    pub fn is_away(&self) -> bool {
        self.is_away
    }

    pub fn step(&mut self, event: Event, now: Instant) -> Vec<Step> {
        match event {
            Event::EnteredBackground { leave } => {
                let mut steps = vec![Step::EndSpeedTest];
                self.leave(leave, Why::Background, None, &mut steps);
                steps
            }
            Event::Suspending {
                leave,
                time_left_ms,
            } => {
                let mut steps = vec![Step::Power { is_on: false }];
                let deadline = now.checked_add(Duration::from_millis(time_left_ms));
                self.leave(leave, Why::Suspend, deadline, &mut steps);
                steps
            }
            Event::Resuming { is_visible } => {
                let mut steps = vec![Step::Power { is_on: true }];
                self.set_visible(is_visible, &mut steps);
                if is_visible {
                    self.is_back();
                }
                steps
            }
            Event::LeftBackground => {
                self.is_back();
                vec![
                    Step::ReadConnection,
                    Step::ReadAudioOutput,
                    Step::PagesWake,
                    Step::PlayerGoesBack,
                ]
            }
            Event::Visible { is_visible } => {
                let mut steps = Vec::new();
                self.set_visible(is_visible, &mut steps);
                steps
            }
            Event::PlayerClosed { leave } => match self.find(leave) {
                Some(_) => vec![Step::SaveFilmServers { leave }],
                None => Vec::new(),
            },
            Event::FilmServersSaved { leave } => match self.find(leave) {
                Some(found) if self.is_still_away(found) => {
                    let wait = collection_time(found.deadline, now);
                    vec![Step::Collect { leave, wait }]
                }
                Some(_) => self.end(leave, None),
                None => Vec::new(),
            },
            Event::Collected { leave } => match self.find(leave) {
                Some(found) => {
                    let why = self.is_still_away(found).then_some(found.why);
                    self.end(leave, why)
                }
                None => Vec::new(),
            },
        }
    }

    fn leave(&mut self, number: u64, why: Why, deadline: Option<Instant>, steps: &mut Vec<Step>) {
        self.is_away = true;
        self.set_visible(false, steps);
        self.leaves.push(Leave {
            number,
            why,
            deadline,
            returns: self.returns,
        });
        steps.extend([Step::PagesRest, Step::ClosePlayer { leave: number }]);
    }

    fn set_visible(&mut self, is_visible: bool, steps: &mut Vec<Step>) {
        if std::mem::replace(&mut self.is_visible, is_visible) == is_visible {
            return;
        }
        if !is_visible {
            steps.push(Step::NobodyLooks);
        }
        steps.push(Step::SearchForServer { is_on: is_visible });
    }

    fn is_back(&mut self) {
        if std::mem::replace(&mut self.is_away, false) {
            self.returns += 1;
        }
    }

    fn find(&self, leave: u64) -> Option<&Leave> {
        self.leaves.iter().find(|one| one.number == leave)
    }

    /// Whether the viewer hasn't been back since: they may have left again meanwhile, which is another leave's.
    fn is_still_away(&self, leave: &Leave) -> bool {
        self.is_away && self.returns == leave.returns
    }

    fn end(&mut self, leave: u64, idle: Option<Why>) -> Vec<Step> {
        self.leaves.retain(|one| one.number != leave);
        let release = idle.map(|why| Step::ReleaseIdle { why });
        release.into_iter().chain([Step::Left { leave }]).collect()
    }
}

/// Closing the player may have used most of the system's time already, and the steps after this need some too.
fn collection_time(deadline: Option<Instant>, now: Instant) -> Duration {
    let Some(deadline) = deadline else {
        return LONGEST_COLLECTION;
    };
    deadline
        .saturating_duration_since(now)
        .saturating_sub(AFTER_COLLECTION)
        .min(LONGEST_COLLECTION)
}

#[cfg(test)]
mod tests;
