//! The UI's lines for whoever tests it. In a viewer's build nobody could read them, so nothing keeps them; what fails is told to
//! the app as well ([`failure`]).

#[cfg(any(test, feature = "debug-probes"))]
mod ring;

use std::sync::OnceLock;

#[cfg(any(test, feature = "debug-probes"))]
pub use ring::{lines, open};

/// The app's own log, for what failed.
static ALSO: OnceLock<fn(&str)> = OnceLock::new();

pub fn write(message: &str) {
    #[cfg(any(test, feature = "debug-probes"))]
    ring::write(message);
    #[cfg(not(any(test, feature = "debug-probes")))]
    let _ = message;
}

/// Something that should be on screen isn't, or was lost. The app hears of it each time: how often that is worth a line is its
/// business.
pub fn failure(message: &str) {
    write(message);
    if let Some(also) = ALSO.get() {
        also(message);
    }
}

/// [`failure`] with the error's code, and without the system's own words, which may name a file.
#[cfg(windows)]
pub fn failed(what: &str, error: &windows_core::Error) {
    failure(&format!("{what}: hr=0x{:08X}", error.code().0));
}

/// Every [`failure`] goes to `also` from now on.
pub fn tell_failures(also: fn(&str)) {
    // Only the first one counts: there is one app.
    _ = ALSO.set(also);
}

/// Logs every panic, here and with `also`. In Bale the message is only for the UI's own: another crate's (bale-core, the network
/// crates) may quote what a server sent.
pub fn install_panic_hook(also: fn(&str)) {
    #[cfg(any(test, feature = "debug-probes"))]
    ring::start();
    std::panic::set_hook(Box::new(move |info| {
        let line = match info.location() {
            Some(place) if !is_ours(place.file()) => format!("PANIC: panicked at {place}"),
            _ => format!("PANIC: {info}"),
        };
        write(&line);
        also(&line);
    }));
}

/// Whether a panic's source file is the UI's or its host's (native/bale-native): cargo names the package it builds by "src/…", the others by
/// their folder.
fn is_ours(file: &str) -> bool {
    file.starts_with("src") || file.contains("bale-ui") || file.contains("bale-native")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_uis_own_panics_keep_their_message() {
        assert!(is_ours("src/drawn_page.rs"));
        assert!(is_ours("/checkout/native/bale-ui/src/win/grid.rs"));
        assert!(is_ours("/checkout/native/bale-native/src/film.rs"));
        assert!(!is_ours("/checkout/native/bale-core/src/http.rs"));
        assert!(!is_ours(
            "/registry/src/index/serde_json-1.0.0/src/value/index.rs"
        ));
    }
}
