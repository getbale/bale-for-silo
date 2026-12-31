//! What the tools for films, sound and memory find in the tests.

use std::cell::{Cell, RefCell};

use bale_core::hand_download::NoFile;

use crate::debug_server::av1::Rav1gFound;
use crate::debug_server::caps::Abilities;
use crate::debug_server::decoder_log::DecoderLog;
use crate::debug_server::film_switches::FilmSwitches;
use crate::debug_server::media::Media;
use crate::debug_server::memory::{Counts, Entry, XboxMemory};
use crate::debug_server::memory_pressure::{Machine, Pressure, tests::FakeMachine};
use crate::debug_server::probe_gate::ProbeGate;
use crate::debug_server::sound::Sound;
use crate::debug_server::stage_probes::NoGpu;
use crate::debug_server::stats_rows::HiddenRows;
use crate::debug_server::suboverlay::Renderer;
use crate::debug_server::threads::Thread;
use crate::debug_server::ui_delay::Delay;

use super::caps::FakeAbilities;
use super::sound::FakeSound;

#[derive(Default)]
pub struct FakeMedia {
    pub films: FilmSwitches,
    pub decoders: DecoderLog,
    /// None: a new one.
    pub wrapper: Option<&'static str>,
    pub rav1g: Rav1gFound,
    /// What was done, in turn.
    pub done: RefCell<Vec<String>>,
    pub hidden: HiddenRows,
    /// Why bale_gpu refuses what only it can do.
    pub no_gpu: Option<NoGpu>,
    /// What an address's file has. An address that isn't here has a server's 404.
    pub files: Vec<(&'static str, &'static [u8])>,
    pub probes: ProbeGate,
    pub sound: FakeSound,
    pub abilities: FakeAbilities,
    pub machine: FakeMachine,
    pub pressure: Pressure,
    pub xbox: XboxMemory,
    pub counts: Counts,
    pub ledger: Option<Vec<Entry>>,
    /// How often the threads were looked at. Each has had as many seconds as that.
    pub looks: Cell<u32>,
}

impl FakeMedia {
    fn did(&self, what: &str) {
        self.done.borrow_mut().push(what.to_owned());
    }
}

impl Media for FakeMedia {
    fn film_switches(&self) -> &FilmSwitches {
        &self.films
    }

    fn decoder_log(&self) -> &DecoderLog {
        &self.decoders
    }

    fn wrapper(&self) -> String {
        self.wrapper.unwrap_or("2.1.0-bale.148").to_owned()
    }

    fn rav1g(&self) -> Rav1gFound {
        self.rav1g.clone()
    }

    fn warm_rav1g(&self) {
        self.did("warm rav1g");
    }

    fn hidden_rows(&self) -> &HiddenRows {
        &self.hidden
    }

    fn time_stage(&self, is_on: bool) -> Result<(), NoGpu> {
        self.did(&format!("time stage {is_on}"));
        self.no_gpu.map_or(Ok(()), Err)
    }

    fn log_engine_events(&self, is_on: bool) -> Result<(), NoGpu> {
        self.did(&format!("log engine events {is_on}"));
        self.no_gpu.map_or(Ok(()), Err)
    }

    fn bench_stage(&self, frames: u32) -> Result<String, NoGpu> {
        let report = format!("frames={frames}\r\n\n  4K: 1 ms\n");
        self.no_gpu.map_or(Ok(report), Err)
    }

    fn subtitle_events(&self, count: u32) -> Result<String, NoGpu> {
        self.no_gpu.map_or(Ok(format!("events={count}\n")), Err)
    }

    fn subtitle_renderer(&self, next: Option<Renderer>) -> Result<String, NoGpu> {
        if let Some(next) = next {
            self.did(&format!("draw with {next:?}"));
        }
        self.no_gpu.map_or(Ok("renderers\n".to_owned()), Err)
    }

    fn download(&self, url: &str, largest: usize) -> Result<Vec<u8>, NoFile> {
        let file = self.files.iter().find(|(address, _)| *address == url);
        let (_, file) = file.ok_or(NoFile::Status(404))?;
        self.did(&format!("download up to {largest}"));
        Ok(file.to_vec())
    }

    fn probes(&self) -> &ProbeGate {
        &self.probes
    }

    fn sound(&self) -> &dyn Sound {
        &self.sound
    }

    fn abilities(&self) -> &dyn Abilities {
        &self.abilities
    }

    fn machine(&self) -> &dyn Machine {
        &self.machine
    }

    fn pressure(&self) -> &Pressure {
        &self.pressure
    }

    fn xbox_memory(&self) -> Result<XboxMemory, i32> {
        Ok(self.xbox)
    }

    fn memory_counts(&self) -> Counts {
        self.counts
    }

    fn gpu_ledger(&self) -> Option<Vec<Entry>> {
        self.ledger.clone()
    }

    fn reset_gpu_peaks(&self) -> bool {
        self.ledger.is_some()
    }

    fn threads(&self) -> Result<Vec<Thread>, String> {
        self.looks.set(self.looks.get() + 1);
        match self.looks.get() {
            looks @ 1..=2 => Ok(vec![Thread {
                id: 7,
                group: "name:one".to_owned(),
                ticks: u64::from(looks) * 10_000_000,
            }]),
            _ => Err("CreateToolhelp32Snapshot unavailable: 0x80070005".to_owned()),
        }
    }

    fn process_ticks(&self) -> Option<u64> {
        Some(u64::from(self.looks.get()) * 20_000_000)
    }

    fn ui_delays(&self, seconds: u64) -> Vec<Delay> {
        let delay = |second| Delay {
            at: second as f64 * 1000.0,
            waited: 1.0,
        };
        (0..seconds).map(delay).collect()
    }
}
