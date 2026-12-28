//! bale_gpu.dll's tone-map stage: what it can do, and its programs, made ahead of the first film.

use std::sync::atomic::{AtomicU8, AtomicU32, Ordering};
use std::thread;

use bale_core::tone_map::{StageAbilities, compute_pass_wrapper_supported, wrapper_supported};

use super::Console;

const IDLE: u8 = 0;
const RUNNING: u8 = 1;
const DONE: u8 = 2;

/// How far the programs are.
#[derive(Default)]
pub struct Shaders {
    state: AtomicU8,
    /// The next one. Only the thread that runs writes it.
    step: AtomicU32,
}

impl Console {
    pub fn stage(&self) -> StageAbilities {
        *self.stage.get_or_init(|| {
            let formats = if wrapper_supported(&self.wrapper) {
                self.system.stage_formats()
            } else {
                None
            };
            StageAbilities::of(formats.is_some(), formats.unwrap_or_default())
        })
    }

    /// A Home at rest has something to do here: not all is made, and the wrapper lets the compute pass draw.
    pub fn wants_shaders(&self) -> bool {
        self.shaders.state.load(Ordering::Acquire) == IDLE
            && compute_pass_wrapper_supported(&self.wrapper)
    }

    /// Home rests. The programs of the compute pass take 0.2 to 0.8 s each on a Series X (2026-12-24), which the first film
    /// that needs one would otherwise wait for before its first picture; the driver keeps them until the app ends. A film
    /// that starts in between stops it after the program it is at, and the next Home at rest goes on from there. UI thread.
    pub fn prepare_shaders(&'static self) {
        if !self.wants_shaders() || !self.stage().is_available || self.system.film_runs() {
            return;
        }
        let state = &self.shaders.state;
        let begun = state.compare_exchange(IDLE, RUNNING, Ordering::AcqRel, Ordering::Acquire);
        if begun.is_err() {
            return;
        }
        let display = self.display_facts();
        let width = u32::try_from(display.width).unwrap_or(0);
        let run = move || self.compile_shaders(width, display.is_sdr);
        let thread = thread::Builder::new().name("bale-tone-map-prepare".into());
        if thread.spawn(run).is_err() {
            state.store(IDLE, Ordering::Release);
        }
    }

    fn compile_shaders(&self, display_width: u32, is_sdr: bool) {
        self.system.yield_to_others();
        let from = self.system.now_ms();
        let first = self.shaders.step.load(Ordering::Acquire);
        let mut step = first;
        let result = loop {
            let result = self.system.compile_shader(display_width, is_sdr, step);
            if result != 0 {
                break result;
            }
            step += 1;
            self.shaders.step.store(step, Ordering::Release);
            if self.system.film_runs() {
                break result;
            }
        };
        let (end, state) = match result {
            0 => ("a playback started".to_owned(), IDLE),
            1.. => ("all done".to_owned(), DONE),
            _ => (format!("failed 0x{result:08X}"), DONE),
        };
        self.log(&format!(
            "player: compiled {} tone map shaders in {} ms ({end})",
            step - first,
            self.system.now_ms() - from
        ));
        self.shaders.state.store(state, Ordering::Release);
    }
}
