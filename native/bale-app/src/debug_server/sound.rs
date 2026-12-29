//! What the tools for sound need of Windows and of bale_gpu: `audio-probe`, `audio-out-test` and `audio-tap`.

use super::answer::Answer;
use super::audio_out::abi::{Format, OpenInfo, Stats};
use super::audio_probe::Spatial;
use super::audio_tap::Tap;
use super::probe_gate::ProbeGate;
use super::stage_probes::NoGpu;

pub trait Sound {
    /// `audio-probe` only asks, so it may run beside other probes, and once at a time.
    fn questions(&self) -> &ProbeGate;
    /// bale_gpu's report of what the output takes: up to seconds.
    fn output_formats(&self) -> Result<String, NoGpu>;
    /// None: there is no output. Err: an HRESULT.
    fn spatial(&self) -> Result<Option<Spatial>, i32>;
    /// Up to seconds.
    fn open_output(&self, format: &Format, ring_ms: u32) -> Result<Opened, NoGpu>;
    /// bale_gpu's report of the ways to open an output, none of which plays: up to a minute.
    fn output_variants(&self) -> Result<String, NoGpu>;
    /// The state of the interface's own sounds, after which it is this one. None: the interface has
    /// none.
    fn ui_sounds(&self, set: Option<&str>) -> Result<Option<String>, Answer>;
    fn tap(&self) -> Result<&dyn Tap, NoGpu>;
}

pub struct Opened {
    pub hr: i32,
    pub id: u32,
    pub info: OpenInfo,
    /// None: it didn't open.
    pub output: Option<Box<dyn Output>>,
}

/// An open output. The numbers it answers are HRESULTs.
pub trait Output {
    /// How many bytes it took, or that it is closed.
    fn write(&self, bytes: &[u8], pts_100ns: i64) -> u32;
    fn start(&self) -> i32;
    fn pause(&self) -> i32;
    /// Where the video was when the performance counter had this count.
    fn sync(&self, position_100ns: i64, count: i64) -> i32;
    /// None: it can't be read.
    fn stats(&self) -> Option<Stats>;
    /// It is gone after that.
    fn close(self: Box<Self>) -> i32;
    /// The performance counter, and its counts in a second.
    fn clock(&self) -> (i64, i64);
}
