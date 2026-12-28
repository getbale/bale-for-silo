//! The program's lines in the app's log, `bale.log` (`bale_native::program::log`). There is no name, address or other secret in one.

use bale_native::program::log::{error, info};
use windows_core::{Error, Result};

/// One line.
pub fn write(line: &str) {
    info(line);
}

/// Without the system's own words, which may name a file.
pub fn failed(what: &str, error: &Error) {
    failed_with(what, error.code().0);
}

pub fn failed_with(what: &str, hr: i32) {
    error(&format!("{what} failed: hr=0x{hr:08X}"));
}

/// Says when it fails, and gives what it made.
pub fn or_say<T>(what: &str, made: Result<T>) -> Option<T> {
    made.inspect_err(|error| failed(what, error)).ok()
}
