//! What only the debug server's builds look at. Scripts and another project read these lines, so their words are fixed.

use std::ffi::c_void;
use std::fmt::Write;
use std::sync::{Arc, OnceLock};

use bale_core::ffmpeginteropx_bindings::{HdrSupport, MediaSourceConfig, VideoDecoderMode};
use bale_core::film_media::{OlderReader, ReaderFigures};
use bale_core::film_order::watch::{EngineState, Goes};
use bale_core::smoothness::NativePlaybackStall;
use serde::{Deserialize, Serialize};

use super::engine::Events;
use super::gpu::{ENGINE_ABI, EngineProbes};
use super::media_type::Format;
use super::notice::News;
use super::parts::{FilmParts, Wants, address};
use super::shared::{Shared, lock};
use crate::gpu_library::{export, library};

/// What the debug server asked for, beside the overrides that went into the film's opening.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Tuning {
    /// A file of the debug server's, which no catalog knows.
    pub is_debug_file: bool,
    pub reopens_for_dolby: bool,
    /// A line for each frame and each of the engine's events.
    pub frame_log: bool,
    /// The overrides in words.
    pub decoder: String,
    pub tone_map: String,
    pub color_info: String,
    /// They aren't in the log yet.
    pub is_new: bool,
    pub older_reader: OlderReader,
}

/// For the statistics.
#[derive(Clone, Default, Serialize)]
pub struct Probes {
    read_ahead: Option<String>,
    stream_reads: Option<String>,
    hdr_support: Option<&'static str>,
    decoder_mode: Option<&'static str>,
    /// The picture's format, as the source describes it with its first sample, and as the item's track.
    pub sample_format: Option<Format>,
    pub track_format: Option<Format>,
}

fn functions() -> Option<&'static EngineProbes> {
    static FOUND: OnceLock<Option<EngineProbes>> = OnceLock::new();
    let find = || {
        let library = library(c"bale_gpu_abi_version", ENGINE_ABI).ok()?;
        // SAFETY: the library is bale_gpu.dll, in the version whose functions these are.
        unsafe { EngineProbes::find(|name| export(library, name)) }
    };
    FOUND.get_or_init(find).as_ref()
}

/// Whether the film's reader had nothing to give since it was last asked. A guess: nobody tells who waits for whom.
pub struct NetworkWaits {
    film: Arc<Shared>,
    waits: u64,
    waited: u64,
}

impl NetworkWaits {
    pub fn new(film: &Arc<Shared>) -> Self {
        let mut waits = Self {
            film: Arc::clone(film),
            waits: 0,
            waited: 0,
        };
        waits.waits();
        waits
    }

    pub fn waits(&mut self) -> bool {
        let reader = lock(&self.film.reader).clone();
        match reader.map(|reader| reader.figures()) {
            None => false,
            Some(ReaderFigures::Forward(stats)) => {
                stats.completed == 0 && stats.buffered_bytes == 0
            }
            Some(ReaderFigures::File(stats)) => {
                let grew = stats.demand_waits > self.waits || stats.demand_wait_us > self.waited;
                (self.waits, self.waited) = (stats.demand_waits, stats.demand_wait_us);
                grew
            }
        }
    }
}

pub fn seek_line(target: f64, position: f64, goes: Goes) -> String {
    let skipped = match goes {
        Goes::Nowhere => " (skipped, already there)",
        Goes::To(_) => "",
    };
    let target = target.max(0.0);
    format!("engine: app seek target={target:.3} current={position:.3}{skipped}")
}

pub fn stall_line(stall: &NativePlaybackStall) -> String {
    let cause = if stall.network != 0 {
        "network"
    } else {
        "decoder"
    };
    let duration = (stall.end_seconds - stall.start_seconds) * 1000.0;
    format!("player: stall cause={cause} duration={duration:.0} ms")
}

/// The engine's own seeks and stalls and, if `each`, every event of its.
pub fn log_events(film: &Shared, events: Option<&Events>, state: &EngineState, each: bool) {
    let mut lines = String::new();
    for event in events.map(Events::all).unwrap_or_default() {
        let name = match event.kind {
            12 => Some("WAITING"),
            13 => Some("PLAYING"),
            16 => Some("SEEKING"),
            17 => Some("SEEKED"),
            _ => None,
        };
        if let Some(name) = name {
            film.log(&format!(
                "engine: event {name} qpc={:.0} position={:.3}",
                event.qpc_ms, state.position
            ));
        }
        if each {
            let _ = writeln!(
                lines,
                "frame-event: t={} kind={} pos={}",
                milliseconds(event.qpc_ms),
                event_name(event.kind),
                ticks(event.position)
            );
        }
    }
    if !lines.is_empty() {
        film.log(lines.trim_end());
    }
}

fn event_name(kind: u32) -> String {
    let name = match kind {
        8 => "play",
        9 => "pause",
        12 => "waiting",
        13 => "playing",
        16 => "seeking",
        17 => "seeked",
        19 => "ended",
        1005 => "bufferingstarted",
        1006 => "bufferingended",
        _ => return kind.to_string(),
    };
    name.to_owned()
}

fn milliseconds(value: f64) -> String {
    if value.is_finite() {
        format!("{value:.3}")
    } else {
        "-".to_owned()
    }
}

/// Seconds as bale_gpu rounds them for its frames.
fn ticks(seconds: f64) -> String {
    let ticks = (seconds * 10_000_000.0).round();
    if ticks.is_finite() && ticks.abs() < 9e18 {
        (ticks as i64).to_string()
    } else {
        "-".to_owned()
    }
}

/// What bale_gpu noted of the engine's calls since the last look, if the debug server has it do so.
pub fn log_notes(film: &Shared) {
    let Some(functions) = functions() else { return };
    let mut lines = String::new();
    let mut buffer = [0_u8; 16 * 1024];
    // It keeps 512 notes, of which about 200 fit.
    for _ in 0..8 {
        let mut written = 0;
        let answer = film.with_session(|session| {
            // SAFETY: the session is live, and the outputs are writable.
            unsafe {
                (functions.bale_gpu_engine_session_notify_lines)(
                    session.raw(),
                    buffer.as_mut_ptr(),
                    buffer.len() as u32,
                    &mut written,
                )
            }
        });
        if !answer.is_some_and(|answer| answer >= 0) || written == 0 {
            break;
        }
        let written = (written as usize).min(buffer.len());
        lines.push_str(&String::from_utf8_lossy(&buffer[..written]));
    }
    let lines = lines.trim_end();
    if !lines.is_empty() {
        film.log(lines);
    }
}

/// bale_gpu's own observer of a source's samples.
pub struct FrameObserver {
    observer: *mut c_void,
    functions: &'static EngineProbes,
}

// SAFETY: bale_gpu.dll takes an observer's calls from any thread, and this is its only owner.
unsafe impl Send for FrameObserver {}

impl FrameObserver {
    /// The host has to destroy it.
    pub fn into_raw(self) -> *mut c_void {
        std::mem::ManuallyDrop::new(self).observer
    }
}

impl Drop for FrameObserver {
    fn drop(&mut self) {
        // SAFETY: nobody else has the observer.
        unsafe { (self.functions.bale_frame_observer_destroy)(self.observer) };
    }
}

impl FilmParts {
    /// Before the engine opens, which asks for samples as it does.
    pub fn observe_frames(&mut self, wants: &Wants) {
        if !wants.tuning.frame_log {
            return;
        }
        let film = Arc::clone(&self.film);
        if let Some(running) = &mut self.running {
            running.logs_events = true;
        }
        let source = wants.opening.source.as_ref();
        let is_software = source.is_some_and(|source| source.software_video);
        let samples = self.samples.as_ref().filter(|_| is_software);
        if samples.is_none() {
            let word = |is| if is { "True" } else { "False" };
            let (software, ffmpeg) = (word(is_software), word(source.is_some()));
            film.log(&format!(
                "player: frame delivery not attached softwareVideo={software} ffmpeg={ffmpeg}"
            ));
        }
        self.observer = samples.and_then(|samples| observe(&film, address(samples)));
        let frames = if self.observer.is_some() {
            "frame: lines"
        } else {
            "no frame: lines (needs FFmpeg software video)"
        };
        film.log(&format!(
            "player: frame log on backend=engine: {frames}, frame-event: lines; t = QPC ms, pts/dur/pos = 100 ns, lead = ms"
        ));
    }

    /// The engine is open and has a clock. The host reads the frames from here on.
    pub fn log_frames(&mut self, wants: &Wants) {
        let Some(functions) = functions().filter(|_| wants.tuning.frame_log) else {
            return;
        };
        let observer = self.observer.take();
        self.film.with_session(|session| {
            // SAFETY: the session is live.
            let answer = unsafe { (functions.bale_gpu_engine_session_frame_log)(session.raw(), 1) };
            if answer < 0 {
                self.film.log(&format!(
                    "engine: frame log positions unavailable 0x{answer:08X}"
                ));
            }
            if let Some(observer) = &observer {
                // SAFETY: both are live.
                let answer = unsafe {
                    (functions.bale_frame_observer_attach_engine)(observer.observer, session.raw())
                };
                if answer < 0 {
                    unavailable(&self.film, answer);
                }
            }
        });
        if let Some(observer) = observer {
            self.film.tell(News::Observes(observer));
        }
    }

    /// The statistics' words about the settings that were made, and once their line in the log.
    pub fn tell_tuning(&self, wants: &Wants, config: &MediaSourceConfig) {
        let tuning = &wants.tuning;
        let Ok(told) = self.settings_in_words(tuning, config) else {
            return;
        };
        let [ahead, reads] = [&told.read_ahead, &told.stream_reads].map(|text| text.as_deref());
        if tuning.is_new {
            self.film.log(&format!(
                "player: FFmpeg input read-ahead={} · readsize={} · hdr={} · decoder={} decoderMode={} · tonemap={} · colorinfo={}",
                ahead.unwrap_or_default(),
                reads.unwrap_or_default(),
                told.hdr_support.unwrap_or_default(),
                tuning.decoder,
                told.decoder_mode.unwrap_or_default(),
                tuning.tone_map,
                tuning.color_info
            ));
        }
        lock(&self.film.found).probes = told;
    }

    fn settings_in_words(
        &self,
        tuning: &Tuning,
        config: &MediaSourceConfig,
    ) -> windows_core::Result<Probes> {
        let (general, video) = (config.General()?, config.Video()?);
        let on = if general.ReadAheadBufferEnabled()? {
            "on"
        } else {
            "off"
        };
        let mebibytes = tenths(general.ReadAheadBufferSize()? as f64 / (1024.0 * 1024.0));
        let seconds = tenths(general.ReadAheadBufferDuration()?.Duration as f64 / 10_000_000.0);
        let reader = match (self.is_forward_only(), tuning.older_reader) {
            (true, _) => "forward".to_owned(),
            (false, Some(blocks)) => format!("older reader, prefetch={blocks}"),
            (false, None) => "engine".to_owned(),
        };
        Ok(Probes {
            read_ahead: Some(format!("{on} · {mebibytes} MiB / {seconds} s")),
            stream_reads: Some(format!("{} B · {reader}", general.FileStreamReadSize()?)),
            hdr_support: Some(match video.HdrSupport()? {
                HdrSupport::Enabled => "Enabled",
                HdrSupport::Disabled => "Disabled",
                _ => "Automatic",
            }),
            decoder_mode: Some(match video.VideoDecoderMode()? {
                VideoDecoderMode::AutomaticSystemDecoder => "AutomaticSystemDecoder",
                VideoDecoderMode::ForceSystemDecoder => "ForceSystemDecoder",
                VideoDecoderMode::ForceFFmpegSoftwareDecoder => "ForceFFmpegSoftwareDecoder",
                _ => "Automatic",
            }),
            ..Probes::default()
        })
    }
}

/// With one decimal at most.
fn tenths(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

fn observe(film: &Shared, samples: *mut c_void) -> Option<FrameObserver> {
    let functions = functions()?;
    let mut observer = std::ptr::null_mut();
    // SAFETY: a live stream source, no session, and a place for the answer.
    let answer = unsafe {
        (functions.bale_frame_observer_create)(samples, std::ptr::null_mut(), &mut observer)
    };
    if answer < 0 {
        unavailable(film, answer);
    }
    (!observer.is_null()).then_some(FrameObserver {
        observer,
        functions,
    })
}

fn unavailable(film: &Shared, answer: i32) {
    film.log(&format!(
        "player: native frame delivery unavailable hr=0x{answer:08X}"
    ));
}
