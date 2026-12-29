//! What only a debug build reads of the film that plays: the debug server's statistics, and the pane that shows them.

use std::num::NonZero;
use std::thread::available_parallelism;

use bale_app::debug_server::memory::describe_xbox;
use bale_app::film_measures::media_type::Decoding;
use bale_app::film_measures::stage_timing::StageTiming;
use bale_app::film_measures::tone_map_peak::ToneMapPeak;
use bale_app::film_measures::{FilmNow, ReadNow, Rows as Measured};
use bale_app::player_stats::debug_pane::Rows;
use bale_app::player_stats::debug_rows::{
    self, Av1, DebugReadings, EngineFrames, debug_rows, reads_line,
};

use super::*;
use crate::debug_server::media::{HIDDEN_ROWS, decoder_log, times_stage};
use crate::debug_server::threads::process_ticks;
use crate::debug_server::{graphics, memory};
use crate::player::controls::FaceWork;
use crate::player::with;

impl Visit {
    /// As the figures have it, without another look at the network.
    pub fn frame_rate(&self) -> Option<f64> {
        self.figures_now(false).stats.frame_rate
    }

    pub(super) fn debug_hdr_output(&self, sources: &Sources<'_>, decided: &Decided) -> String {
        let (is_pretended, removes_stage) = self
            .attempts
            .with(|attempt| {
                let settings = &attempt.settings;
                let removes_stage = settings.overrides.removes_stage();
                (settings.claims.pretends_hdr, removes_stage)
            })
            .unwrap_or_default();
        let maps_range = decided.route.console_stage() && !removes_stage;
        debug_rows::hdr_output(sources, is_pretended, maps_range)
    }

    /// How the picture of the plan that plays leaves the console.
    pub fn hdr_output(&self) -> String {
        let plan = self.statistics.0.borrow().plan.clone();
        let sources = Sources {
            plan: plan.as_ref(),
            versions: &[],
            film: None,
            is_seeking: false,
            subtitles: None,
        };
        self.debug_hdr_output(&sources, &self.mounted_decision())
    }

    /// The switch pretends an HDR display, which changes that.
    pub fn log_pretended_hdr(&self) {
        let output = self.hdr_output();
        self.host.write(&format!("player: HDR output: {output}"));
    }

    /// The film that is mounted is AV1.
    pub fn plays_av1(&self) -> bool {
        self.mounted_decision().route.video_codec.as_deref() == Some("av1")
    }

    fn mounted_decision(&self) -> Decided {
        let film = self.statistics.0.borrow().film;
        film.and_then(|film| self.films.decided(film))
            .unwrap_or_default()
    }

    pub fn log_reads(&self, film: u64) {
        let reader = film::film(film).and_then(|film| film.reader());
        if let Some(ReaderFigures::File(stats)) = reader.map(|reader| reader.figures()) {
            self.host.write(&reads_line(&stats));
        }
    }

    pub(super) fn tell_debug_rows(&self, read: &Read) {
        let film = read.number;
        let waits = film.map(|film| self.films.waits(film)).unwrap_or_default();
        let stats = StatsArgs {
            buffering_count: waits.0,
            buffering_seconds: waits.1,
            ..read.stats.clone()
        };
        let rows = debug_rows(&stats, read.film.as_ref(), self.debug_readings(read));
        self.change_pane(|pane| pane.take(&rows, |label| HIDDEN_ROWS.hides(label)));
    }

    /// `change` answers what the pane on screen shows from now on.
    fn change_pane(&self, change: impl FnOnce(&mut Pane) -> Option<Rows>) {
        let shown = change(&mut self.statistics.0.borrow_mut().pane);
        if let Some(rows) = shown {
            let fill: FaceWork =
                Box::new(|face, now| face.tell(now, |face, now| face.fill_stats_pane(rows, now)));
            // The figures come from inside a step, which goes on first.
            with(self.number, |visit| visit.tell_controls(fill));
        }
    }

    /// The pane of figures came up or went away.
    pub fn is_pane_put_up(&self, is_up: bool) {
        self.change_pane(|pane| pane.is_put_up(is_up, |label| HIDDEN_ROWS.hides(label)));
    }

    /// Other rows are hidden than before.
    pub fn show_other_rows(&self) {
        self.change_pane(|pane| pane.fill(|label| HIDDEN_ROWS.hides(label)));
    }

    /// The rows as they were read last.
    pub fn rows(&self) -> Rows {
        self.statistics.0.borrow().pane.rows().clone()
    }

    /// Another film is about to open.
    pub fn measures_of_a_new_film(&self) {
        let stage = graphics::stage_timing().map(|stage| stage.session);
        let peak = graphics::tone_map_peak().map(|peak| peak.stage);
        let stage = StageTiming::new(stage, times_stage());
        let mut sourced = self.statistics.0.borrow_mut();
        sourced.measures.film_comes(stage, ToneMapPeak::new(peak));
    }

    fn measured(&self, read: &Read) -> Measured {
        let Some(number) = read.number else {
            return Measured::default();
        };
        let film = read.film.as_ref();
        let figures = read.figures.as_ref();
        let probes = figures.map(|figures| &figures.probes);
        let video = figures.and_then(|figures| figures.streams.video.as_ref());
        let now = FilmNow {
            reader: match film {
                Some(film) if film.is_ffmpeg == Some(true) => "ffmpeg",
                Some(film) if film.is_hls => "hls",
                _ => "native",
            },
            has_opened: self.films.has_opened(number),
            has_source: film.is_some_and(|film| film.streams.is_known()),
            track: probes.and_then(|probes| probes.track_format.as_ref()),
            sample: probes.and_then(|probes| probes.sample_format.as_ref()),
            decoding: Decoding {
                mode: probes.and_then(|probes| probes.decoder_mode),
                engine: video.map(|video| video.engine),
                hardware: video.map(|video| video.hardware),
                has_started: self.controls.has_started(),
            },
        };
        let frames = film::film(number).and_then(|film| film.frames());
        let (stage, peak) = (graphics::stage_timing(), graphics::tone_map_peak());
        let read = ReadNow {
            stage: stage.as_ref(),
            peak: peak.as_ref(),
            frames: frames.and_then(|frames| frames.read()),
            cpu: process_ticks(),
            seconds: film::seconds(),
            processors: available_parallelism().map_or(1, NonZero::get),
        };
        // Not borrowed while the log is written.
        let mut measures = std::mem::take(&mut self.statistics.0.borrow_mut().measures);
        let rows = measures.read(&now, &read, &mut |line| self.host.write(line));
        self.statistics.0.borrow_mut().measures = measures;
        rows
    }

    fn av1(&self, read: &Read) -> Av1 {
        let unusable = console::here().filter(|console| !console.is_rav1g_usable());
        let decided = &read.decided;
        let is_active = || read.number.map(|film| films::now(film).is_rav1g);
        let figures = read.figures.as_ref();
        let gpu_engine = figures.and_then(|figures| figures.gpu_engine);
        let is_av1 = decided.route.video_codec.as_deref() == Some("av1");
        let wants_rav1g = self
            .attempts
            .with(|attempt| attempt.settings.claims.asks_rav1g());
        let verdict = figures.and_then(|figures| figures.verdict);
        Av1 {
            wants_rav1g: wants_rav1g.unwrap_or(true),
            is_software: decided.is_software && is_av1,
            is_rav1g: decided.is_rav1g,
            library: unusable.map(|console| console.rav1g_detail().to_owned()),
            gpu_engine: gpu_engine.or_else(|| is_active().filter(|_| decided.is_rav1g)),
            verdict: verdict.map(str::to_owned),
            was_withdrawn: self.statistics.0.borrow().was_rav1g_withdrawn,
            said: decoder_log().rav1g(),
        }
    }

    fn debug_readings(&self, read: &Read) -> DebugReadings {
        let film = read.number.and_then(film::film);
        let frames = film.as_ref().map(|film| {
            let now = film.moment();
            EngineFrames {
                rendered: now.engine.frames_rendered,
                dropped: now.engine.frames_dropped,
                corrupted: now.engine.frames_corrupted,
                frames_per_second: now.engine.frames_per_second,
                delay: now.engine.frame_delay,
            }
        });
        let reader = film.and_then(|film| film.reader());
        let reads = reader.and_then(|reader| match reader.figures() {
            ReaderFigures::File(stats) => {
                let gives_parts = reader.file().is_some_and(|file| file.supports_ranges());
                Some((stats, gives_parts))
            }
            ReaderFigures::Forward(_) => None,
        });
        let probes = read.figures.as_ref().map(|figures| figures.probes.clone());
        let probes = probes.unwrap_or_default();
        let tuning = self
            .attempts
            .with(|attempt| attempt.settings.tuning.clone());
        let tuning = tuning.unwrap_or_default();
        let sources = Sources {
            plan: read.plan.as_ref(),
            versions: &[],
            film: read.film.as_ref(),
            is_seeking: false,
            subtitles: None,
        };
        let mode = console::here().map(console::Console::display_mode_text);
        DebugReadings {
            frames,
            smoothness: read.smooth,
            reads,
            read_ahead: probes.read_ahead,
            stream_reads: probes.stream_reads,
            hdr_support: probes.hdr_support.map(str::to_owned),
            overrides: [tuning.decoder, tuning.tone_map, tuning.color_info],
            hdr_output: self.debug_hdr_output(&sources, &read.decided),
            display_mode: mode.unwrap_or_default(),
            decoder: decoder_log().counts(),
            av1: self.av1(read),
            measured: self.measured(read),
            xbox_memory: describe_xbox(memory::xbox()),
        }
    }

    /// What was measured of the last film doesn't count for the next: the plan's own figures come first.
    pub fn reset_debug_rows(&self) {
        let plan = self.statistics.0.borrow().plan.clone();
        let sources = Sources {
            plan: plan.as_ref(),
            versions: &[],
            film: None,
            is_seeking: false,
            subtitles: None,
        };
        let read = Read {
            stats: sources.figures(),
            plan: None,
            film: None,
            number: None,
            decided: Decided::default(),
            figures: None,
            smooth: None,
        };
        let read = Read { plan, ..read };
        self.tell_debug_rows(&read);
    }
}
