//! The program's log: `bale-rust.log` in the app's own folder. Every line of it comes through here or from `ui::log`; there is
//! no name, address or other secret in one.

use std::path::PathBuf;

use bale_core::log_redaction;
use windows::Storage::ApplicationData;
use windows_core::{Error, Result};

const FILE: &str = "bale-rust.log";
/// That of the last run, which may have ended badly.
const LAST: &str = "bale-rust.1.log";

/// Writes to the file from now on, beginning with the lines so far.
pub fn open() {
    let folder = || ApplicationData::Current()?.LocalFolder()?.Path();
    match folder() {
        Ok(folder) => {
            let folder = PathBuf::from(folder.to_os_string());
            let file = folder.join(FILE);
            // There is none at the first start.
            _ = std::fs::rename(&file, folder.join(LAST));
            if let Err(error) = ui::log::open(&file) {
                ui::log::write(&format!("no log file: {:?}", error.kind()));
            }
        }
        Err(error) => failed("the log's folder", &error),
    }
}

/// One line, or several.
pub fn write(text: &str) {
    for line in text.lines() {
        let utf16: Vec<u16> = line.encode_utf16().collect();
        match redacted(&utf16) {
            Some(safe) => ui::log::write(&String::from_utf16_lossy(&safe)),
            None => ui::log::write(line),
        }
    }
}

/// As in the app in C#: a release build keeps no address either. None: nothing in it has to go.
fn redacted(line: &[u16]) -> Option<Vec<u16>> {
    if cfg!(feature = "debug-probes") {
        log_redaction::mask_credentials(line)
    } else {
        log_redaction::for_production(line)
    }
}

/// Without the system's own words, which may name a file.
pub fn failed(what: &str, error: &Error) {
    failed_with(what, error.code().0);
}

pub fn failed_with(what: &str, hr: i32) {
    write(&format!("{what} failed: hr=0x{hr:08X}"));
}

/// Says when it fails, and gives what it made.
pub fn or_say<T>(what: &str, made: Result<T>) -> Option<T> {
    made.inspect_err(|error| failed(what, error)).ok()
}
