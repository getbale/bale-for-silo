//! When Bale reads and tests the connection to the server (silo-server's buffering-quality design, "When to test"): as a
//! profile is opened, when Bale is back on screen, and when the network is another one.
//!
//! Each of these reads at once what the server offers and what it knows of this connection. A quick test follows a few seconds
//! later, if the server allows it, nothing current says enough of the connection, no film loads or plays, Bale is on screen, the
//! network isn't metered, and the server didn't want to be left alone. Nothing is tested from time to time. Settings has an
//! exact test, and reads whenever it is opened.
//!
//! What waits for the server runs on the caller's thread, which is one of its own for each check, read and test.

#[cfg(any(test, feature = "debug-probes"))]
mod describing;
mod reading;
#[cfg(test)]
mod tests;

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use serde::{Deserialize, Serialize};

pub use self::reading::{ConnectionState, Schedule, at_start, read};
use crate::api::{ApiError, Stop};
use crate::api_session::ApiSession;
use crate::connection_settings::{ConnectionSpeedNoticeKind, format_rate};
use crate::http::since_1970;
use crate::meters::{ACCURATE_BYTES, QUICK_BYTES};
use crate::playback_calls::connection::{
    self, ReportArguments, SpeedTestAnswer, SpeedTestArguments,
};
use crate::sign_in::Viewer;

/// The patience before a test of Bale's own.
const SETTLE: Duration = Duration::from_secs(4);
/// How long a busy server is left alone that doesn't say for how long.
const USUAL_WAIT_MS: i64 = 30_000;

/// What the system says of the network at the moment.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Network {
    /// What is sent costs money, or may.
    pub is_metered: bool,
    pub transport: Transport,
}

/// What Windows says of the connection to the internet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Link {
    /// Its cost is a fixed or a variable one.
    pub is_limited: bool,
    pub is_roaming: bool,
    pub is_over_limit: bool,
    pub is_wifi: bool,
    pub is_cellular: bool,
    /// The adapter's kind, by IANA's number. None: it has no adapter.
    pub adapter: Option<u32>,
}

impl From<Link> for Network {
    fn from(link: Link) -> Self {
        /// IANA's `ethernetCsmacd`.
        const ETHERNET: u32 = 6;
        let transport = if link.is_wifi {
            Transport::Wifi
        } else if link.is_cellular {
            Transport::Cellular
        } else if link.adapter == Some(ETHERNET) {
            Transport::Ethernet
        } else {
            Transport::Other
        };
        Self {
            is_metered: link.is_limited
                || link.is_roaming
                || link.is_over_limit
                || link.is_cellular,
            transport,
        }
    }
}

/// As the server gets it with a result.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Transport {
    Wifi,
    Ethernet,
    Cellular,
    #[default]
    Other,
}

impl Transport {
    fn text(self) -> &'static str {
        match self {
            Self::Wifi => "wifi",
            Self::Ethernet => "ethernet",
            Self::Cellular => "cellular",
            Self::Other => "other",
        }
    }
}

/// Why the connection is read, for the log.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    SignIn,
    Foreground,
    Network,
    Debug,
}

impl Why {
    fn text(self) -> &'static str {
        match self {
            Self::SignIn => "sign-in",
            Self::Foreground => "foreground",
            Self::Network => "network",
            Self::Debug => "debug",
        }
    }
}

/// What is around the connection: the app. It is asked and told on any thread.
pub trait App: Send + Sync {
    /// Another app is in front.
    fn is_away(&self) -> bool;
    /// Something is new in [`ConnectionSpeed::known`].
    fn changed(&self);
    fn log(&self, line: &str);
    /// The same for something that failed.
    fn failed(&self, line: &str);
}

/// The login and who acts with it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Whose {
    session: u64,
    viewer: Viewer,
    profile: Option<String>,
}

impl Whose {
    /// None: nobody is signed in with it.
    pub fn of(session: &ApiSession) -> Option<Self> {
        let known = session.sign_in()?.known();
        Some(Self {
            session: session.id(),
            viewer: known.viewer,
            profile: known.profile,
        })
    }
}

/// What is known of the connection: the player goes by it, and Settings shows it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Known {
    pub whose: Option<Whose>,
    /// None: the server has no test, or wasn't asked yet.
    pub schedule: Option<Schedule>,
    pub state: Option<ConnectionState>,
    pub is_metered: bool,
    /// Settings' test runs, also when it began in an earlier visit.
    pub is_testing: bool,
    /// The server wants no test before this, in 100 ns since 1970.
    pub held_until: Option<i64>,
    /// What came of the last test, for the debug server.
    pub last_test: String,
}

#[derive(Default)]
struct State {
    known: Known,
    /// Films that load or play.
    films: u32,
    /// Ends the test that runs.
    test: Option<Arc<Stop>>,
}

/// Downloads the probe and measures it.
type Download = fn(&ApiSession, &Stop, &SpeedTestArguments) -> Result<SpeedTestAnswer, ApiError>;

pub struct ConnectionSpeed {
    state: Mutex<State>,
    app: Box<dyn App>,
    settle: Duration,
    download: Download,
}

/// Somebody else is here now, or another login is open: what the server said is not theirs.
const NOT_THEIRS: ApiError = ApiError::Stopped;

/// Why Settings' test has no result to show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Notice {
    pub kind: ConnectionSpeedNoticeKind,
    /// How long the server wants to be left alone.
    pub retry_after_ms: Option<i64>,
}

/// What a test came to.
#[derive(Debug, PartialEq)]
enum Tested {
    /// A film or another test ended it.
    Cancelled,
    /// The server is busy, and wants to be left alone this long.
    Busy {
        wait_ms: i64,
    },
    Nothing,
    Measured(Taken),
}

/// A test that somebody asked for.
#[derive(Debug, PartialEq)]
struct Asked {
    /// None: there was none.
    tested: Option<Tested>,
    has_film: bool,
}

/// How the server took a result.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Taken {
    Accepted,
    /// It doesn't count.
    Refused,
    /// The server may have it.
    TransportFailure,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Quick,
    Accurate,
}

/// speed_test.rs's report.
#[derive(Deserialize)]
struct Report {
    result: Option<Measured>,
}

#[derive(Deserialize)]
struct Measured {
    kbps: i32,
    lower_bound: bool,
    bytes: i64,
    duration_ms: i32,
}

/// What the server gets of a test.
#[derive(Serialize)]
struct Reading {
    kbps: i32,
    bytes: i64,
    duration_ms: i32,
    transport: Transport,
    lower_bound: bool,
    manual: bool,
}

impl ConnectionSpeed {
    pub fn new(app: Box<dyn App>) -> Self {
        Self {
            state: Mutex::default(),
            app,
            settle: SETTLE,
            download,
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn known(&self) -> Known {
        self.state().known.clone()
    }

    // ---- What a test makes way for

    /// A film loads: no test begins, and one that runs measures nothing any more.
    pub fn film_starts(&self) {
        self.state().films += 1;
        self.end_test();
    }

    pub fn film_ends(&self) {
        let mut state = self.state();
        state.films = state.films.saturating_sub(1);
    }

    pub fn end_test(&self) {
        if let Some(test) = &self.state().test {
            test.stop();
        }
    }

    // ---- What is asked for

    /// Reads the connection, and tests it if that is due. For a profile that is open.
    pub fn check(&self, session: &ApiSession, network: Network, why: Why) {
        if let Err(error) = self.try_check(session, network, why) {
            let kind = failure(&error);
            self.fail(&format!("{} check failed ({kind})", why.text()));
        }
    }

    fn try_check(&self, session: &ApiSession, network: Network, why: Why) -> Result<(), ApiError> {
        let Some(whose) = self.begin(session).filter(|whose| whose.profile.is_some()) else {
            return Ok(());
        };
        self.learn(session, &whose, |known| {
            known.is_metered = network.is_metered;
        })?;
        let reason = why.text();
        if network.is_metered {
            self.app.changed();
            self.log(&format!("{reason} skipped (metered)"));
            return Ok(());
        }
        let read = self.read_for(session, &whose)?;
        self.app.changed();
        let (Some(schedule), Some(state)) = read else {
            self.log(&format!(
                "{reason} no reading (server feature off or read failed)"
            ));
            return Ok(());
        };
        std::thread::sleep(self.settle);
        if self.app.is_away() || self.state().films > 0 {
            return Ok(());
        }
        if Whose::of(session).as_ref() != Some(&whose) {
            return Err(NOT_THEIRS);
        }
        if !schedule.is_test_due(&state, now(), self.state().known.held_until) {
            self.log(&format!("{reason} current reading proves the link"));
            return Ok(());
        }
        self.run(session, &whose, &schedule, Kind::Quick, network.transport)
            .map(drop)
    }

    /// Settings: reads the connection, metered or not, since the learned limit has a row too.
    pub fn read(&self, session: &ApiSession, network: Network) {
        let read = || {
            let whose = self.begin(session).ok_or(NOT_THEIRS)?;
            self.learn(session, &whose, |known| {
                known.is_metered = network.is_metered;
            })?;
            self.read_for(session, &whose)
        };
        if let Err(error) = read() {
            self.fail(&format!("Settings read failed ({})", failure(&error)));
        }
        self.app.changed();
    }

    /// Settings: the exact test. None: its result is in what is known.
    pub fn test_for_settings(&self, session: &ApiSession, network: Network) -> Option<Notice> {
        self.state().known.is_testing = true;
        let asked = self.test(session, network);
        self.state().known.is_testing = false;
        self.app.changed();
        asked.notice()
    }

    /// The same, without Settings knowing of it. False: there was no test.
    pub fn test_for_debugging(&self, session: &ApiSession, network: Network) -> bool {
        let asked = self.test(session, network);
        self.app.changed();
        !matches!(asked.tested, None | Some(Tested::Cancelled))
    }

    fn test(&self, session: &ApiSession, network: Network) -> Asked {
        let none = |has_film| Asked {
            tested: None,
            has_film,
        };
        if self.state().films > 0 {
            return none(true);
        }
        let test = || {
            let whose = self.begin(session).ok_or(NOT_THEIRS)?;
            let (Some(schedule), _) = self.read_for(session, &whose)? else {
                return Ok(None);
            };
            let transport = network.transport;
            self.run(session, &whose, &schedule, Kind::Accurate, transport)
                .map(Some)
        };
        match test() {
            Ok(tested) => Asked {
                // A film that began meanwhile has ended it.
                has_film: tested == Some(Tested::Cancelled) && self.state().films > 0,
                tested,
            },
            Err(error) => {
                self.fail(&format!("Test speed failed ({})", failure(&error)));
                none(false)
            }
        }
    }

    /// Settings: the server forgets the limit it learned. False: it didn't.
    pub fn reset_limit(&self, session: &ApiSession) -> bool {
        let reset = || {
            let whose = self.begin(session).ok_or(NOT_THEIRS)?;
            session.with_login(&Stop::default(), connection::reset_limit)?;
            // Also when the next read fails.
            self.learn(session, &whose, |known| {
                if let Some(state) = &mut known.state {
                    state.learned_limit = None;
                }
            })
        };
        reset()
            .inspect_err(|error| self.fail(&format!("reset failed ({})", failure(error))))
            .is_ok()
    }

    // ---- How it is done

    /// What is known of another profile's connection isn't this one's: the server keeps them apart. How long the server wants
    /// to be left alone is the same for every profile.
    fn begin(&self, session: &ApiSession) -> Option<Whose> {
        let whose = Whose::of(session)?;
        let mut state = self.state();
        let known = &mut state.known;
        let before = known.whose.replace(whose.clone());
        let before = before.filter(|before| before.session == whose.session);
        if before.is_none() {
            *known = Known {
                whose: known.whose.take(),
                is_testing: known.is_testing,
                last_test: std::mem::take(&mut known.last_test),
                ..Known::default()
            };
        } else if before.is_some_and(|before| before.profile != whose.profile) {
            known.schedule = None;
            known.state = None;
            drop(state);
            // The player doesn't go by it any longer either, also when nothing can be read now.
            self.app.changed();
        }
        Some(whose)
    }

    /// Changes what is known, if that is still about this viewer.
    fn learn(
        &self,
        session: &ApiSession,
        whose: &Whose,
        change: impl FnOnce(&mut Known),
    ) -> Result<(), ApiError> {
        let is_here = Whose::of(session).as_ref() == Some(whose);
        let mut state = self.state();
        if !is_here || state.known.whose.as_ref() != Some(whose) {
            return Err(NOT_THEIRS);
        }
        change(&mut state.known);
        Ok(())
    }

    /// What the server said. A read without a state changes nothing about the last one.
    fn read_for(
        &self,
        session: &ApiSession,
        whose: &Whose,
    ) -> Result<(Option<Schedule>, Option<ConnectionState>), ApiError> {
        let (schedule, state) = reading::read(session)?;
        self.learn(session, whose, |known| {
            known.schedule.clone_from(&schedule);
            if state.is_some() {
                known.state.clone_from(&state);
            }
        })?;
        Ok((schedule, state))
    }

    /// Takes the place of the test that runs. None: a film came first, or Bale has left the screen.
    fn take_place(&self, kind: Kind) -> Option<Arc<Stop>> {
        let mut state = self.state();
        if state.films > 0 || (kind == Kind::Quick && self.app.is_away()) {
            return None;
        }
        let test = Arc::<Stop>::default();
        if let Some(earlier) = state.test.replace(test.clone()) {
            earlier.stop();
        }
        Some(test)
    }

    fn run(
        &self,
        session: &ApiSession,
        whose: &Whose,
        schedule: &Schedule,
        kind: Kind,
        transport: Transport,
    ) -> Result<Tested, ApiError> {
        let tested = match self.take_place(kind) {
            Some(test) => {
                let answer = (self.download)(session, &test, &arguments(schedule, kind));
                let mut state = self.state();
                state.test.take_if(|running| Arc::ptr_eq(running, &test));
                drop(state);
                measured(answer, &test)?
            }
            None => Err(Tested::Cancelled),
        };
        match tested {
            Ok(measured) => self.report(session, whose, &measured, kind, transport),
            Err(tested) => {
                self.note_without_result(&tested, kind);
                Ok(tested)
            }
        }
    }

    fn note_without_result(&self, tested: &Tested, kind: Kind) {
        let mut state = self.state();
        let known = &mut state.known;
        let (outcome, line) = match tested {
            Tested::Busy { wait_ms } => {
                let until = now().saturating_add(wait_ms.saturating_mul(10_000));
                known.held_until = known.held_until.max(Some(until));
                let seconds = wait_ms.saturating_add(999) / 1000;
                (
                    format!("rate-limited {seconds}s"),
                    format!("rate-limited for {seconds} s"),
                )
            }
            Tested::Cancelled => ("cancelled".into(), "cancelled".into()),
            Tested::Nothing | Tested::Measured(_) => {
                ("measured nothing".into(), "measured nothing".into())
            }
        };
        known.last_test = outcome;
        drop(state);
        self.log(&format!("{kind:?} test {line}"));
    }

    /// The server gets the result, whatever happens meanwhile. What it then knows is read back, because a play sends that.
    fn report(
        &self,
        session: &ApiSession,
        whose: &Whose,
        measured: &Measured,
        kind: Kind,
        transport: Transport,
    ) -> Result<Tested, ApiError> {
        let Measured {
            kbps,
            lower_bound,
            bytes,
            duration_ms,
        } = *measured;
        let reading = Reading {
            kbps,
            bytes,
            duration_ms,
            transport,
            lower_bound,
            manual: kind == Kind::Accurate,
        };
        let body = serde_json::to_string(&reading).map_err(|_| ApiError::Unreadable)?;
        let report = ReportArguments::new(body);
        let told = session.with_login(&Stop::default(), |api| {
            connection::report_speed(api, &report)
        });
        let taken = match told {
            Ok(()) => Taken::Accepted,
            Err(ApiError::Refused(refusal)) if refusal.status < 500 => Taken::Refused,
            Err(_) => Taken::TransportFailure,
        };
        let at_least = if lower_bound { " (at least)" } else { "" };
        self.state().known.last_test = format!("{}{at_least} {taken:?}", format_rate(kbps));
        self.log(&format!(
            "{kind:?} test {kbps} kbps lower_bound={lower_bound} bytes={bytes} ms={duration_ms} \
             transport={} report={taken:?}",
            transport.text()
        ));
        // A result that the server refused is never kept.
        if taken != Taken::Refused {
            self.read_for(session, whose)?;
        }
        self.app.changed();
        Ok(Tested::Measured(taken))
    }

    fn log(&self, line: &str) {
        self.app.log(&format!("connection speed: {line}"));
    }

    fn fail(&self, line: &str) {
        self.app.failed(&format!("connection speed: {line}"));
    }
}

fn download(
    session: &ApiSession,
    test: &Stop,
    arguments: &SpeedTestArguments,
) -> Result<SpeedTestAnswer, ApiError> {
    session.with_login(test, |api| connection::speed_test(api, arguments))
}

fn arguments(schedule: &Schedule, kind: Kind) -> SpeedTestArguments {
    let is_quick = kind == Kind::Quick;
    let bytes = if is_quick {
        QUICK_BYTES
    } else {
        ACCURATE_BYTES
    };
    SpeedTestArguments {
        address: schedule.address(bytes),
        quick: is_quick,
        // The exact test goes on beyond it.
        target_kbps: schedule.target_kbps.filter(|_| is_quick),
    }
}

/// What a download came to. An inner error is a test without a result.
fn measured(
    answer: Result<SpeedTestAnswer, ApiError>,
    test: &Stop,
) -> Result<Result<Measured, Tested>, ApiError> {
    Ok(match answer {
        Ok(answer) => result_of(&answer),
        Err(_) if test.is_stopped() => Err(Tested::Cancelled),
        Err(ApiError::Refused(_) | ApiError::NoAnswer(_) | ApiError::Unreadable) => {
            Err(Tested::Nothing)
        }
        Err(error) => return Err(error),
    })
}

fn result_of(answer: &SpeedTestAnswer) -> Result<Measured, Tested> {
    let Some(report) = &answer.report else {
        // More seconds than 32 bits hold are none.
        let most = i64::from(i32::MAX) * 1000;
        let wait = answer.retry_after_ms.filter(|wait| *wait <= most);
        let wait_ms = wait.map_or(USUAL_WAIT_MS, |wait| wait.max(1000));
        return Err(Tested::Busy { wait_ms });
    };
    let report: Option<Report> = serde_json::from_str(report.get()).ok();
    report
        .and_then(|report| report.result)
        .ok_or(Tested::Nothing)
}

impl Asked {
    /// A result that the server keeps needs no words: its row shows it.
    fn notice(&self) -> Option<Notice> {
        use ConnectionSpeedNoticeKind::{Failed, NotSaved, StopPlayback, TryAgain};
        let (kind, retry_after_ms) = match self.tested {
            _ if self.has_film => (StopPlayback, None),
            Some(Tested::Measured(Taken::Accepted)) => return None,
            Some(Tested::Measured(_)) => (NotSaved, None),
            Some(Tested::Busy { wait_ms }) => (TryAgain, Some(wait_ms)),
            Some(Tested::Cancelled | Tested::Nothing) | None => (Failed, None),
        };
        Some(Notice {
            kind,
            retry_after_ms,
        })
    }
}

/// In 100 ns since 1970, as the server's times.
pub fn now() -> i64 {
    i64::try_from(since_1970().as_nanos() / 100).unwrap_or(i64::MAX)
}

/// For the log, without the server's words.
pub fn failure(error: &ApiError) -> &'static str {
    match error {
        ApiError::Stopped => "stopped",
        ApiError::NoAnswer(_) => "no answer",
        ApiError::Refused(_) => "refused",
        ApiError::Unreadable => "unreadable",
        ApiError::Invalid(_) | ApiError::OtherQuery => "not asked",
    }
}
