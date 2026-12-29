//! What Bale asks of this console: what it can decode, show and pass on as sound, what the app is to a server, how the viewer's
//! region writes numbers and times, and what the viewer set in Windows. [`Console`] has the answers for the whole process, and
//! finds out only once what can't change: the pages, the player and the start of the app ask it here, a caller in C through
//! `console_abi.rs`. What follows from the answers is bale-core's; what Windows is asked is in `system/`, behind [`System`], so
//! that everything else runs in the tests.
//!
//! What belongs to the view (the display) is asked on the UI thread, and what takes time on a thread of its own.

mod captions;
mod claims;
mod decoders;
mod display;
mod identity;
mod look;
mod network;
mod once;
mod pictures;
mod questions;
mod rav1g;
mod region;
pub mod rest;
mod sound;
mod stage;
pub mod system;
#[cfg(test)]
mod tests;

use std::sync::atomic::AtomicBool;
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

use bale_core::av1_decoder::LibraryStatus;
use bale_core::hardware::Limits;
use bale_core::tone_map::StageAbilities;

use self::claims::Match;
use self::network::Reach;
use self::once::Once;
use self::region::Viewers;
use self::sound::Sound;
use self::stage::Shaders;
use self::system::System;

pub struct Console {
    system: Box<dyn System>,
    /// FFmpegInteropX's version.
    wrapper: String,
    software_video: OnceLock<bool>,
    decoders: Once<Option<Limits>>,
    rav1g: Once<LibraryStatus>,
    has_rav1g: OnceLock<bool>,
    /// FFmpegInteropX was asked to make rav1g ready, which it is once.
    is_rav1g_warm: AtomicBool,
    stage: OnceLock<StageAbilities>,
    shaders: Shaders,
    sound: Sound,
    found: Mutex<Match>,
    viewers: Viewers,
    reach: Reach,
}

static HERE: OnceLock<Console> = OnceLock::new();

/// None before the app's start has said how to ask ([`begin`]).
pub fn here() -> Option<&'static Console> {
    HERE.get()
}

/// The first thing at the app's start. Says in the log whether the console decodes video in software.
pub fn begin(system: Box<dyn System>, wrapper: String) {
    let console = HERE.get_or_init(|| Console::new(system, wrapper));
    console.software_video();
    console.open_pictures();
}

impl Console {
    fn new(system: Box<dyn System>, wrapper: String) -> Self {
        Self {
            system,
            wrapper,
            software_video: OnceLock::new(),
            decoders: Once::default(),
            rav1g: Once::default(),
            has_rav1g: OnceLock::new(),
            is_rav1g_warm: AtomicBool::new(false),
            stage: OnceLock::new(),
            shaders: Shaders::default(),
            sound: Sound::default(),
            found: Mutex::default(),
            viewers: Viewers::default(),
            reach: Reach::default(),
        }
    }

    pub fn wrapper(&self) -> &str {
        &self.wrapper
    }

    /// A line for the app's log. Codes only, never a system's or a server's text.
    pub fn log(&self, line: &str) {
        self.system.log(line);
    }
}

fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}
