//! The figures of the film that plays, for the Options shelf (Apple's tvOS panel, PlaybackStats.swift). A debug build's rows
//! are in `debug_rows.rs`.

#[cfg(any(test, feature = "debug-probes"))]
pub mod debug_pane;
#[cfg(any(test, feature = "debug-probes"))]
pub mod debug_rows;
#[cfg(test)]
mod tests;

use bale_core::display::requires_hdr10;
use bale_core::dolby_vision7::requires_base_layer;
use bale_core::dotnet::format_fixed;
use bale_core::meters::ThroughputMeter;
use bale_core::models::FileVersion;
use bale_core::playback_plan::PlaybackPlan;
use bale_core::playback_stats::plan_facts::{PlanFactsArgs, plan_facts};
use bale_core::playback_stats::rows::{DisplayArgs, ShelfArgs, StatsArgs};
use bale_core::smoothness::NativeSmoothnessSnapshot;

use crate::player_face::facts::Media;

const ENGINE: &str = "Bale Engine";
/// What plays the film, in the log and the figures.
pub const PLAYER: &str = "IMFMediaEngine";
/// What a debug build's row says that knows nothing.
#[cfg(any(test, feature = "debug-probes"))]
pub const UNAVAILABLE: &str = "unavailable";
/// The longest name of a codec that is shown.
const CODEC_LENGTH: usize = 80;

/// The film as it was mounted.
#[derive(Clone, Debug, Default)]
pub struct MountedFilm {
    /// Whether FFmpeg plays it. None: its route isn't decided yet.
    pub is_ffmpeg: Option<bool>,
    pub is_hls: bool,
    /// Its reader only goes forwards.
    pub is_forward_only: bool,
    /// The console's own stage maps its range.
    pub maps_range: bool,
    /// What plays it, once everything after its reader was asked to open.
    pub playing: Option<Playing>,
    pub streams: Streams,
}

#[derive(Clone, Debug)]
pub struct Playing {
    pub media: Media,
}

/// Its streams as FFmpegInteropX has them. Without any, the source isn't there yet.
#[derive(Clone, Debug, Default)]
pub struct Streams {
    pub video: Option<Video>,
    pub audio: Option<Audio>,
    /// What the library that hands over the packets says of itself, if it reads the film.
    pub packets: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Video {
    pub codec: String,
    pub decoder: String,
    pub width: i32,
    pub height: i32,
    pub frames_per_second: f64,
}

#[derive(Clone, Debug, Default)]
pub struct Audio {
    pub codec: String,
    pub decoder: String,
    pub channels: i32,
}

/// Everything that the figures are made of.
#[derive(Clone, Copy)]
pub struct Sources<'a> {
    pub plan: Option<&'a PlaybackPlan>,
    pub versions: &'a [FileVersion],
    pub film: Option<&'a MountedFilm>,
    pub is_seeking: bool,
    /// The name of the subtitles that show, or "Off".
    pub subtitles: Option<&'a str>,
}

impl Streams {
    pub fn is_known(&self) -> bool {
        self.video.is_some() || self.audio.is_some()
    }
}

/// How fast the film's bytes came. It wants one sample a second.
#[derive(Default)]
pub struct Bandwidth {
    meter: ThroughputMeter,
    last: Option<i64>,
}

impl Bandwidth {
    /// Another film's reader counts from the beginning. The last figure stays until the next sample.
    pub fn new_film(&mut self) {
        self.meter = ThroughputMeter::default();
    }

    /// Without a reader the last figure stays unknown. Time in microseconds.
    pub fn sample(&mut self, downloaded: Option<(u64, u64)>) {
        self.last = downloaded.and_then(|(bytes, us)| {
            let ticks = us.saturating_mul(10);
            let signed = |value: u64| i64::try_from(value).unwrap_or(i64::MAX);
            self.meter.sample(signed(bytes), signed(ticks))
        });
    }

    pub fn last(&self) -> Option<i64> {
        self.last
    }
}

impl Sources<'_> {
    /// Without what is measured, which needs the film's frame rate first ([`with_measured`]).
    pub fn figures(&self) -> StatsArgs {
        let mut stats = self.plan_figures();
        let Some(film) = self.film else {
            return stats;
        };
        if film.streams.is_known() {
            add_streams(&mut stats, film);
        }
        stats.subtitles = self.subtitles.map(str::to_owned);
        stats.playback_rate = film.playing.as_ref().map(|_| 1.0);
        stats.phase = self.phase(film).map(str::to_owned);
        stats
    }

    /// What the plan says, before the film says anything.
    fn plan_figures(&self) -> StatsArgs {
        let Some(plan) = self.plan else {
            return StatsArgs::default();
        };
        let args = PlanFactsArgs {
            plan: plan.clone(),
            is_hls: self.film.map(|film| film.is_hls),
        };
        let facts = plan_facts(&args, self.versions);
        let route = facts.backend_route.map(str::to_owned);
        // No engine and no route are named before the mount has its own: a guess showed the wrong one for a moment as
        // every film began.
        let (backend, route) = match self.film.and_then(|film| film.is_ffmpeg) {
            None => (None, None),
            Some(is_ffmpeg) => (Some(ENGINE.to_owned()), route.filter(|_| !is_ffmpeg)),
        };
        StatsArgs {
            backend_display_name: backend,
            backend_route: route,
            play_method: facts.play_method.map(str::to_owned),
            container: facts.container,
            delivery: facts.delivery,
            notes: facts.notes.into_iter().map(Some).collect(),
            frame_rate: planned_frame_rate(plan, facts.hls),
            hdr_mode: Some(facts.hdr_mode),
            source: facts.source,
            media_bitrate_bps: facts.media_bitrate_bps,
            ..StatsArgs::default()
        }
    }

    fn phase(&self, film: &MountedFilm) -> Option<&'static str> {
        if self.is_seeking {
            return Some("Seeking");
        }
        match film.playing.as_ref()?.media {
            Media::None => None,
            Media::Opening => Some("Loading"),
            Media::Buffering => Some("Rebuffering"),
            Media::Playing => Some("Playing"),
            Media::Paused => Some("Paused"),
        }
    }

    /// How the picture leaves the console.
    pub fn hdr_output(&self) -> Option<String> {
        let plan = self.plan?;
        let output = if self.film.is_some_and(|film| film.maps_range) {
            "SDR / console tone map"
        } else if requires_hdr10(plan) {
            "HDR10 HDMI"
        } else {
            "SDR / server tone map"
        };
        Some(with_base_layer(output, plan))
    }

    /// The shelf's pages. `mode`: the display's.
    pub fn shelf(&self, stats: StatsArgs, mode: String, hdr_output: Option<String>) -> ShelfArgs {
        let has_player = self.film.is_some_and(|film| film.playing.is_some());
        ShelfArgs {
            stats,
            display: Some(DisplayArgs {
                mode: Some(mode),
                hdr_output,
                engine: has_player.then(|| PLAYER.to_owned()),
                ..DisplayArgs::default()
            }),
        }
    }
}

fn with_base_layer(output: &str, plan: &PlaybackPlan) -> String {
    let note = if requires_base_layer(plan) {
        " · Dolby Vision 7 → HDR10 base layer"
    } else {
        ""
    };
    format!("{output}{note}")
}

/// The plan's frame rate, whoever plays it.
pub fn plan_frame_rate(plan: &PlaybackPlan) -> Option<f64> {
    let args = PlanFactsArgs {
        plan: plan.clone(),
        is_hls: None,
    };
    planned_frame_rate(plan, plan_facts(&args, &[]).hls)
}

/// The server keeps a transcode's frame rate, and says it in the recipe.
fn planned_frame_rate(plan: &PlaybackPlan, is_hls: bool) -> Option<f64> {
    let of_source = || plan.source.as_ref()?.frame_rate;
    let recipe = plan.effective_recipe.as_ref().filter(|_| is_hls);
    recipe
        .and_then(|recipe| recipe.frame_rate)
        .or_else(of_source)
}

fn add_streams(stats: &mut StatsArgs, film: &MountedFilm) {
    let Streams {
        video,
        audio,
        packets,
    } = &film.streams;
    let route = match packets {
        Some(_) if !film.is_forward_only => "Bale Direct (HuitzilAV)".to_owned(),
        // Only a debug switch has a library hand over the packets.
        Some(packets) => format!("Bale HLS packets ({packets})"),
        None if !film.is_forward_only => "Bale Direct".to_owned(),
        None if film.is_hls => "Bale HLS".to_owned(),
        None => "Bale Progressive".to_owned(),
    };
    stats.backend_display_name = Some(ENGINE.to_owned());
    stats.backend_route = Some(route);
    if let Some(video) = video {
        stats.video_codec = Some(on_one_line(&video.codec, CODEC_LENGTH));
        stats.video_decoder_name = Some(video.decoder.clone());
        let has_size = video.width > 0 && video.height > 0;
        stats.resolution = has_size.then(|| format!("{}×{}", video.width, video.height));
        let rate = video.frames_per_second;
        if rate > 0.0 && rate.is_finite() {
            stats.frame_rate = Some(rate);
        }
    }
    if let Some(audio) = audio {
        stats.audio_codec = Some(on_one_line(&audio.codec, CODEC_LENGTH));
        stats.audio_decoder_name = Some(audio.decoder.clone());
        stats.audio_channel_count = Some(audio.channels.into());
    }
}

/// With the drops that the engine counts, the stalls and the network's speed. How often the film waited (`waits` and for how
/// many seconds) only a debug build counts.
pub fn with_measured(
    mut stats: StatsArgs,
    smoothness: Option<&NativeSmoothnessSnapshot>,
    bandwidth: Option<i64>,
    (waits, waited): (i64, f64),
) -> StatsArgs {
    if let Some(smooth) = smoothness {
        stats.dropped_frames = Some(smooth.dropped_frames.cast_signed());
        stats.missed_text = missed_text(smooth);
        stats.stalls = Some(smooth.stalls);
        stats.playback_time_text = Some(playback_time_text(smooth));
    }
    stats.estimated_bandwidth_bps = bandwidth;
    stats.buffering_count = waits;
    stats.buffering_seconds = waited;
    stats
}

/// None: the frames that were missed aren't measured.
fn missed_text(smooth: &NativeSmoothnessSnapshot) -> Option<String> {
    if smooth.has_missed_frames == 0 {
        return None;
    }
    if smooth.has_missed_percent == 0 {
        return Some("unavailable".to_owned());
    }
    let missed = format_fixed(smooth.missed_frames.round(), 0);
    let percent = format_fixed(smooth.missed_percent, 1);
    Some(format!("{missed} ({percent}%)"))
}

/// The log's line about how smoothly a film played, but for what only .NET read of the decoders: that goes between the two.
#[cfg(any(test, feature = "debug-probes"))]
pub fn smoothness_summary(smooth: &NativeSmoothnessSnapshot) -> (String, String) {
    let missed = missed_text(smooth).unwrap_or_else(|| "unavailable".to_owned());
    let stalls = debug_rows::stalls_text(smooth);
    let begins = format!(
        "player: smoothness summary Missed frames: {missed}; Stalls: {stalls}; Dropped (engine): {}",
        smooth.dropped_frames.cast_signed()
    );
    let ends = format!("Playback time: {}", playback_time_text(smooth));
    (begins, ends)
}

fn playback_time_text(smooth: &NativeSmoothnessSnapshot) -> String {
    let wall = format_fixed(smooth.wall_seconds, 1);
    let media = format_fixed(smooth.media_seconds, 1);
    format!("{wall} s for {media} s of media")
}

/// A name of the wrapper's on one line, cut where it gets too long.
fn on_one_line(text: &str, longest: usize) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= longest {
        return line;
    }
    let kept: String = line.chars().take(longest - 3).collect();
    kept + "..."
}
