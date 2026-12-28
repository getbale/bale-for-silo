//! What a debug build measures of the film that plays, beside what every build knows of it: rows of the debug server's statistics,
//! and lines in the log. bale_gpu and Windows are read by whoever has them, and tell it here in plain values.

pub mod frame_log;
pub mod frame_reading;
pub mod media_attributes;
pub mod media_type;
pub mod picture_memory;
pub mod process_cpu;
pub mod stage_timing;
pub mod tone_map_peak;
pub mod video_colour;

use bale_core::dotnet::format_fixed;
use bale_core::frames::DeliverySnapshot;

use self::media_type::{Decoding, Format, MediaType};
use self::process_cpu::ProcessCpu;
use self::stage_timing::StageTiming;
use self::tone_map_peak::ToneMapPeak;
use crate::player_stats::UNAVAILABLE;

/// The film whose rows are asked for.
#[derive(Clone, Copy, Debug)]
pub struct FilmNow<'a> {
    /// `ffmpeg`, or whose reader plays it: `hls` or `native`.
    pub reader: &'static str,
    pub has_opened: bool,
    /// Its streams are known.
    pub has_source: bool,
    pub track: Option<&'a Format>,
    pub sample: Option<&'a Format>,
    pub decoding: Decoding<'a>,
}

/// What was read for the rows just now.
#[derive(Clone, Copy, Debug)]
pub struct ReadNow<'a> {
    pub stage: Option<&'a stage_timing::Stats>,
    pub peak: Option<&'a tone_map_peak::Info>,
    /// Of the film's frames, if somebody watches them.
    pub frames: Option<DeliverySnapshot>,
    /// The time that the program has had, in units of 100 ns, or why nobody knows.
    pub cpu: Result<u64, i32>,
    /// On any clock, in seconds.
    pub seconds: f64,
    pub processors: usize,
}

/// The rows, as text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rows {
    pub stage_gpu: String,
    pub tone_map_peak: String,
    pub late_frames: String,
    pub delivered_ahead: String,
    pub track: String,
    pub sample: String,
    pub cpu: String,
}

impl Default for Rows {
    fn default() -> Self {
        let unavailable = || UNAVAILABLE.to_owned();
        Self {
            stage_gpu: unavailable(),
            tone_map_peak: unavailable(),
            late_frames: unavailable(),
            delivered_ahead: unavailable(),
            track: unavailable(),
            sample: unavailable(),
            cpu: unavailable(),
        }
    }
}

/// Of one player.
#[derive(Debug, Default)]
pub struct FilmMeasures {
    /// Of the film that plays, from before it opens.
    stage: Option<StageTiming>,
    peak: Option<ToneMapPeak>,
    media_type: Option<MediaType>,
    cpu: ProcessCpu,
}

impl FilmMeasures {
    /// Another film is about to open: what was measured of the last one doesn't count any more.
    pub fn film_comes(&mut self, stage: StageTiming, peak: ToneMapPeak) {
        *self = Self {
            stage: Some(stage),
            peak: Some(peak),
            ..Self::default()
        };
    }

    /// The rows of the film that plays. `log` gets what is new in them.
    pub fn read(
        &mut self,
        film: &FilmNow<'_>,
        now: &ReadNow<'_>,
        log: &mut dyn FnMut(&str),
    ) -> Rows {
        let cpu = self.cpu.read(now.cpu, now.seconds, now.processors, log);
        let stage = self.stage.as_mut().map(|stage| stage.read(now.stage, log));
        let peak = self.peak.as_mut().map(|peak| peak.read(now.peak, log));
        self.read_media_type(film, log);
        let (track, sample) = self
            .media_type
            .as_ref()
            .map(|format| (format.track.clone(), format.sample.clone()))
            .unwrap_or_default();
        let or_unavailable = |row: Option<String>| row.unwrap_or_else(|| UNAVAILABLE.to_owned());
        Rows {
            stage_gpu: or_unavailable(stage),
            tone_map_peak: or_unavailable(peak),
            late_frames: or_unavailable(now.frames.as_ref().map(late_frames)),
            delivered_ahead: or_unavailable(now.frames.as_ref().and_then(delivered_ahead)),
            track: or_unavailable(track),
            sample: or_unavailable(sample),
            cpu,
        }
    }

    fn read_media_type(&mut self, film: &FilmNow<'_>, log: &mut dyn FnMut(&str)) {
        if film.has_opened && self.media_type.is_none() {
            let mut format = MediaType::new(film.reader);
            format.opened(film.track, log);
            self.media_type = Some(format);
        }
        if let (true, Some(format), Some(sample)) =
            (film.has_source, &mut self.media_type, film.sample)
        {
            format.refresh(sample, &film.decoding, log);
        }
    }
}

fn late_frames(frames: &DeliverySnapshot) -> String {
    const WINDOW: f64 = 10.0;
    let rate = format_fixed(f64::from(frames.recent_late_frames) / WINDOW, 1);
    format!(
        "{} · {}/10s ({rate}/s)",
        frames.late_frames, frames.recent_late_frames
    )
}

fn delivered_ahead(frames: &DeliverySnapshot) -> Option<String> {
    let is_known = frames.flags & 1 != 0;
    is_known.then(|| format!("{} s", format_fixed(frames.delivered_ahead_seconds, 3)))
}

#[cfg(test)]
mod tests;
