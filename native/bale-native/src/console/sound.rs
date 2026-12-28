//! What the console's sound output does with Dolby. A film that opens can't wait for the answer, so the last one is kept. It is
//! asked for again when the output changes, when the app comes back to the screen (the console's sound settings are outside it)
//! and whenever a film opens.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

use super::{Console, lock};

const IDLE: u8 = 0;
const ASKING: u8 = 1;
/// And asked again meanwhile.
const AGAIN: u8 = 2;

#[derive(Default)]
pub struct Sound {
    /// `bale_gpu_dolby_output`'s last answer (bale-core's film_opening/sound.rs reads it).
    answer: Mutex<Option<i32>>,
    state: AtomicU8,
    is_watched: AtomicBool,
}

impl Console {
    /// None before the first answer.
    pub fn sound_output(&self) -> Option<i32> {
        *lock(&self.sound.answer)
    }

    /// The first question, and a new one whenever the output is another. At the app's start.
    pub fn follow_sound_output(&'static self) {
        if !self.sound.is_watched.swap(true, Ordering::AcqRel) {
            let watched = self
                .system
                .watch_sound_output(Box::new(|| self.read_sound_output()));
            if let Err(code) = watched {
                self.log(&format!(
                    "player: audio output changes unavailable (0x{code:08X})"
                ));
            }
        }
        self.read_sound_output();
    }

    /// Returns at once.
    pub fn read_sound_output(&'static self) {
        if self.sound.state.swap(AGAIN, Ordering::AcqRel) != IDLE {
            return;
        }
        self.aside("audio output", || {
            loop {
                self.sound.state.store(ASKING, Ordering::Release);
                self.ask_sound_output();
                let state = &self.sound.state;
                let is_over =
                    state.compare_exchange(ASKING, IDLE, Ordering::AcqRel, Ordering::Acquire);
                if is_over.is_ok() {
                    break;
                }
            }
        });
    }

    fn ask_sound_output(&self) {
        let answer = self.system.sound_output();
        if lock(&self.sound.answer).replace(answer) == Some(answer) {
            return;
        }
        let output = match answer {
            0 => "plain mix",
            1 => "Dolby bitstream",
            2 => "spatial format",
            _ => "unknown",
        };
        self.log(&format!("player: Dolby output = {output} (0x{answer:08X})"));
    }
}
