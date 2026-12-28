//! The app's log: [`bale_core::app_log`] with LocalState's folder and Windows' clock. From any thread, and from the app's first
//! line on: nothing has to be opened before it.

use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

use bale_core::app_log::{AppLog, Build, Level, Moment};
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
    crate::abi::debug_server::heard(message);
    log().write(level, message);
}

/// Codes only, never a system's or a server's text.
pub fn info(line: &str) {
    write(Level::Info, line);
}

/// Several lines that belong together, one to a line of `text`.
pub fn lines(text: &str) {
    let lines: Vec<&str> = text.split('\n').filter(|line| !line.is_empty()).collect();
    #[cfg(feature = "debug-probes")]
    lines
        .iter()
        .for_each(|line| crate::abi::debug_server::heard(line));
    log().lines(&lines);
}

/// Every panic is in the log from now on.
pub fn install_panic_hook() {
    ui::log::install_panic_hook(|line| log().panicked(line));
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
