//! The app's log: [`bale_core::app_log`] with LocalState's folder and Windows' clock. From any thread, and from the app's first
//! line on: nothing has to be opened before it.

use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

use bale_core::app_log::{AppLog, Build, Level, Moment, Repeats};
use windows::Storage::ApplicationData;
use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows::Win32::System::Time::{
    FileTimeToSystemTime, SystemTimeToFileTime, SystemTimeToTzSpecificLocalTime,
};

const BUILD: Build = if cfg!(feature = "debug-probes") {
    Build::Debug
} else {
    Build::Release
};

/// 1970 in the ticks of 100 ns since 1601 that Windows counts.
const UNIX_TICKS: i64 = 116_444_736_000_000_000;
const TICKS_A_MINUTE: i64 = 60 * 10_000_000;

pub fn log() -> &'static AppLog {
    static LOG: OnceLock<AppLog> = OnceLock::new();
    LOG.get_or_init(|| AppLog::new(BUILD, folder(), now))
}

pub fn write(level: Level, message: &str) {
    #[cfg(feature = "debug-probes")]
    crate::debug_server::heard(message);
    log().write(level, message);
}

/// Codes only, never a system's or a server's text.
pub fn info(line: &str) {
    write(Level::Info, line);
}

/// Something that failed, from any thread: a user's log tells of it, but not again and again ([`Repeats`]). Fixed words, kinds and
/// codes only, as in every line here.
pub fn failure(line: &str) {
    ui::log::write(line);
    write_unless_repeated(line);
}

fn write_unless_repeated(line: &str) {
    static REPEATS: OnceLock<Repeats> = OnceLock::new();
    if let Some(line) = REPEATS.get_or_init(Repeats::default).admit(line) {
        write(Level::Error, &line);
    }
}

/// [`failure`] with the error's code.
pub fn failed(what: &str, error: &impl Code) {
    failure(&format!("{what}: {}", error.code()));
}

/// An error without the system's own words, which may name a file.
pub trait Code {
    fn code(&self) -> String;
}

impl Code for windows_core::Error {
    fn code(&self) -> String {
        format!("hr=0x{:08X}", self.code().0)
    }
}

impl Code for std::io::Error {
    fn code(&self) -> String {
        match self.raw_os_error() {
            Some(number) => format!("error {number}"),
            None => format!("{:?}", self.kind()),
        }
    }
}

/// Several lines that belong together, one to a line of `text`.
pub fn lines(text: &str) {
    let lines: Vec<&str> = text.split('\n').filter(|line| !line.is_empty()).collect();
    #[cfg(feature = "debug-probes")]
    lines
        .iter()
        .for_each(|line| crate::debug_server::heard(line));
    log().lines(&lines);
}

/// Every panic is in the log from now on, and what bale-ui fails to draw.
pub fn install_panic_hook() {
    ui::log::install_panic_hook(|line| log().panicked(line));
    // What bale-ui couldn't draw. The line is in its ring already.
    ui::log::tell_failures(write_unless_repeated);
}

fn folder() -> Option<PathBuf> {
    let path = || ApplicationData::Current()?.LocalFolder()?.Path();
    path().ok().map(|path| PathBuf::from(path.to_os_string()))
}

pub fn utc_now() -> Moment {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    Moment {
        ticks: since.map_or(0, |since| (since.as_nanos() / 100) as i64),
        offset_minutes: 0,
    }
}

fn now() -> Moment {
    let utc = utc_now();
    Moment {
        offset_minutes: offset_minutes(utc.ticks).unwrap_or(0),
        ..utc
    }
}

/// How far the viewer's clock is ahead of UTC at a moment.
fn offset_minutes(unix_ticks: i64) -> windows_core::Result<i64> {
    // Whole minutes, so that nothing is lost on the way through SYSTEMTIME.
    let utc = (unix_ticks + UNIX_TICKS) / TICKS_A_MINUTE * TICKS_A_MINUTE;
    let file_time = FILETIME {
        dwLowDateTime: utc as u32,
        dwHighDateTime: (utc >> 32) as u32,
    };
    let (mut at, mut local) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    let mut local_time = FILETIME::default();
    // SAFETY: each writes into a value that stands here. Without a time zone it is the viewer's own.
    unsafe {
        FileTimeToSystemTime(&file_time, &mut at)?;
        SystemTimeToTzSpecificLocalTime(None, &at, &mut local)?;
        SystemTimeToFileTime(&local, &mut local_time)?;
    }
    let local = i64::from(local_time.dwHighDateTime) << 32 | i64::from(local_time.dwLowDateTime);
    Ok((local - utc) / TICKS_A_MINUTE)
}
