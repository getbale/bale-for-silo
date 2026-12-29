//! What the tools for films, sound and memory need of the program around the debug server.

use bale_core::hand_download::NoFile;

use super::answer::Answer;
use super::av1::Rav1gFound;
use super::caps::Abilities;
use super::decoder_log::DecoderLog;
use super::film_switches::FilmSwitches;
use super::memory::{Counts, Entry, Managed, XboxMemory};
use super::memory_pressure::{Machine, Pressure};
use super::probe_gate::ProbeGate;
use super::sound::Sound;
use super::stage_probes::NoGpu;
use super::stats_rows::HiddenRows;
use super::threads::Thread;
use super::ui_delay::Delay;

pub trait Media {
    // ---- The next films

    fn film_switches(&self) -> &FilmSwitches;
    fn decoder_log(&self) -> &DecoderLog;
    /// FFmpegInteropX's version.
    fn wrapper(&self) -> String;
    fn rav1g(&self) -> Rav1gFound;
    /// rav1g is made ready for its first film at once.
    fn warm_rav1g(&self);

    // ---- The film that plays

    fn hidden_rows(&self) -> &HiddenRows;
    /// The next film's stage is timed.
    fn time_stage(&self, is_on: bool) -> Result<(), NoGpu>;
    /// bale_gpu's report of it, which takes seconds.
    fn bench_stage(&self, frames: u32) -> Result<String, NoGpu>;
    /// bale_gpu keeps what the engines say, those that are open and those to come.
    fn log_engine_events(&self, is_on: bool) -> Result<(), NoGpu>;
    /// The last so many pictures that came to the subtitles' layer, in lines.
    fn subtitle_events(&self, count: u32) -> Result<String, NoGpu>;
    /// A file of somebody's choice.
    fn download(&self, url: &str, largest: usize) -> Result<Vec<u8>, NoFile>;

    // ---- Probes

    fn abilities(&self) -> &dyn Abilities;
    fn probes(&self) -> &ProbeGate;
    fn sound(&self) -> &dyn Sound;

    // ---- Memory and threads

    fn machine(&self) -> &dyn Machine;
    fn pressure(&self) -> &Pressure;
    /// What a host with collected memory holds, after a collection with `collects`. None: this
    /// program has no such memory.
    fn managed_memory(&self, collects: bool) -> Result<Option<Managed>, Answer>;
    /// Err: an HRESULT.
    fn xbox_memory(&self) -> Result<XboxMemory, i32>;
    fn memory_counts(&self) -> Counts;
    /// What bale_gpu counts on the GPU. None: it can't be asked.
    fn gpu_ledger(&self) -> Option<Vec<Entry>>;
    /// The most that each kind had is what it has now. False: bale_gpu can't be asked.
    fn reset_gpu_peaks(&self) -> bool;
    /// This program's, with the time each has had. Err: why not.
    fn threads(&self) -> Result<Vec<Thread>, String>;
    /// The time that all of them had together, in the same ticks.
    fn process_ticks(&self) -> Option<u64>;
    /// Hands the window's thread an empty piece of work every 10 ms, for so many seconds.
    fn ui_delays(&self, seconds: u64) -> Vec<Delay>;
}
