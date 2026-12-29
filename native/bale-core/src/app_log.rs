//! `bale.log`, the app's log in LocalState (scripts/xbox-logs.sh reads it), in every build. A debug build also keeps the newest
//! lines in memory for the debug server (`scripts/bale-debug.sh log`).
//!
//! Every line passes the redaction here (`log_redaction.rs`): credentials are masked in every build, and a release build also
//! drops addresses, URLs and query strings. AGENTS.md's rule stands: code logs only fixed diagnostics, ids and HRESULTs. This is
//! the safety net for the text of failures and of server answers.

#[cfg(any(test, feature = "debug-probes"))]
mod recent;
mod repeats;
#[cfg(test)]
mod tests;

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::panic::catch_unwind;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError, TryLockError};
use std::thread;
use std::time::Duration;

pub use self::repeats::Repeats;
use crate::calendar_view::civil;
use crate::log_redaction::{for_production, mask_credentials};

const FILE: &str = "bale.log";
const PREVIOUS_FILE: &str = "bale.1.log";
/// Past this the file starts again.
const MAX_BYTES: u64 = 1024 * 1024;
const NEW_LINE: &str = "\r\n";
/// How often, and how long, a panic's line waits for another thread's.
const PANIC_TRIES: u32 = 50;
const PANIC_WAIT: Duration = Duration::from_millis(1);
/// Stands for a line that can't be checked.
const WITHHELD: &str = "[line withheld: log masking unavailable]";

/// 1970-01-01 as a day number of `calendar_view`.
const UNIX_DAY: i64 = 719_162;
/// A tick is 100 ns.
const TICKS_A_SECOND: i64 = 10_000_000;
const SECONDS_A_DAY: i64 = 24 * 60 * 60;

/// What a build keeps of a line, and of a file that is full.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Build {
    Release,
    /// With the debug server: a full file becomes [`PREVIOUS_FILE`], so that a long frame log loses nothing.
    Debug,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Info,
    Error,
}

impl Level {
    fn name(self) -> &'static str {
        match self {
            Self::Info => "INFO",
            Self::Error => "ERROR",
        }
    }
}

/// A moment by the viewer's clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Moment {
    /// Since 1970, UTC.
    pub ticks: i64,
    /// How far the viewer's clock is ahead of UTC.
    pub offset_minutes: i64,
}

impl Moment {
    /// The form that the log's readers know, with seven digits after the second:
    /// `2026-12-28T09:30:00.1234567+01:00`.
    pub fn text(self) -> String {
        let local = self.ticks + self.offset_minutes * 60 * TICKS_A_SECOND;
        let seconds = local.div_euclid(TICKS_A_SECOND);
        let day = seconds.div_euclid(SECONDS_A_DAY) + UNIX_DAY;
        let day = day.clamp(0, i64::from(crate::calendar_view::MAX_DAY));
        let date = civil(i32::try_from(day).unwrap_or_default());
        let of_day = seconds.rem_euclid(SECONDS_A_DAY);
        let offset = self.offset_minutes.abs();
        format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:07}{}{:02}:{:02}",
            date.year,
            date.month,
            date.day,
            of_day / 3600,
            of_day / 60 % 60,
            of_day % 60,
            local.rem_euclid(TICKS_A_SECOND),
            if self.offset_minutes < 0 { '-' } else { '+' },
            offset / 60,
            offset % 60,
        )
    }
}

/// What has to go from a line. None: nothing.
type Rule = fn(&[u16]) -> Option<Vec<u16>>;

pub struct AppLog {
    build: Build,
    rule: Rule,
    /// LocalState. None: there is no file, only what is kept in memory.
    folder: Option<PathBuf>,
    now: fn() -> Moment,
    /// Holds the order of the lines.
    gate: Mutex<Kept>,
}

#[derive(Default)]
struct Kept {
    #[cfg(any(test, feature = "debug-probes"))]
    recent: recent::Recent,
}

impl AppLog {
    pub fn new(build: Build, folder: Option<PathBuf>, now: fn() -> Moment) -> Self {
        Self {
            build,
            rule: match build {
                Build::Release => for_production,
                Build::Debug => mask_credentials,
            },
            folder,
            now,
            gate: Mutex::default(),
        }
    }

    pub fn write(&self, level: Level, message: &str) {
        self.append(level, &[message]);
    }

    /// The lines after number `since`, and the number to ask from next.
    #[cfg(any(test, feature = "debug-probes"))]
    pub fn since(&self, since: i64) -> (Vec<String>, i64) {
        let kept = self.gate.lock().unwrap_or_else(PoisonError::into_inner);
        kept.recent.since(since)
    }

    /// Lines that belong together: nobody else's come in between, they have one time, and the file is opened once.
    pub fn lines(&self, messages: &[&str]) {
        if !messages.is_empty() {
            self.append(Level::Info, messages);
        }
    }

    /// A panic, for the panic hook: it may have come while this thread was writing a line, which then never ends. The line is lost
    /// in that case.
    pub fn panicked(&self, message: &str) {
        let line = vec![self.masked(message)];
        for _ in 0..PANIC_TRIES {
            match self.gate.try_lock() {
                Ok(kept) => return self.append_masked(kept, Level::Error, line),
                Err(TryLockError::Poisoned(kept)) => {
                    return self.append_masked(kept.into_inner(), Level::Error, line);
                }
                // Another thread's line, most likely.
                Err(TryLockError::WouldBlock) => thread::sleep(PANIC_WAIT),
            }
        }
    }

    fn append(&self, level: Level, messages: &[&str]) {
        let masked = messages.iter().map(|line| self.masked(line)).collect();
        let kept = self.gate.lock().unwrap_or_else(PoisonError::into_inner);
        self.append_masked(kept, level, masked);
    }

    fn append_masked(
        &self,
        #[cfg_attr(
            not(any(test, feature = "debug-probes")),
            expect(unused_mut, unused_variables)
        )]
        mut kept: MutexGuard<'_, Kept>,
        level: Level,
        masked: Vec<String>,
    ) {
        let start = format!("{} {} ", (self.now)().text(), level.name());
        let mut text = String::new();
        for message in masked {
            let line = format!("{start}{message}");
            text.push_str(&line);
            text.push_str(NEW_LINE);
            #[cfg(any(test, feature = "debug-probes"))]
            if self.build == Build::Debug {
                kept.recent.push(line);
            }
        }
        // Logging must never take the app down, nor must a file that is locked or read-only.
        _ = self.append_to_file(text);
    }

    fn masked(&self, message: &str) -> String {
        let units: Vec<u16> = message.encode_utf16().collect();
        match catch_unwind(|| (self.rule)(&units)) {
            Ok(Some(masked)) => String::from_utf16_lossy(&masked),
            Ok(None) => message.to_owned(),
            Err(_) => WITHHELD.to_owned(),
        }
    }

    fn append_to_file(&self, mut text: String) -> std::io::Result<()> {
        let Some(folder) = &self.folder else {
            return Ok(());
        };
        let path = folder.join(FILE);
        let is_full = fs::metadata(&path).is_ok_and(|file| file.len() > MAX_BYTES);
        match self.build {
            Build::Release if is_full => fs::remove_file(&path)?,
            // A file in use (Device Portal reads it): the lines go past the limit, and a later one moves it.
            Build::Debug if is_full && fs::rename(&path, folder.join(PREVIOUS_FILE)).is_ok() => {
                let now = (self.now)().text();
                let kib = MAX_BYTES / 1024;
                text.insert_str(0, &format!("{now} INFO log: {FILE} passed {kib} KiB; earlier lines are in {PREVIOUS_FILE}{NEW_LINE}"));
            }
            _ => {}
        }
        let mut file = OpenOptions::new().append(true).create(true).open(&path)?;
        file.write_all(text.as_bytes())
    }
}
