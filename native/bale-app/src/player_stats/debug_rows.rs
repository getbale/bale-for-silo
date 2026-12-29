//! The debug server's statistics: the rows of the Options shelf's figures, then what Bale's developers want to know.

use bale_core::av1_decoder::{DescribeArgs, describe};
use bale_core::display::requires_hdr10;
use bale_core::dotnet::format_fixed;
use bale_core::playback_stats::rows::{StatsArgs, hud_rows};
use bale_core::range_stream::RangeStats;
use bale_core::smoothness::NativeSmoothnessSnapshot;

use crate::debug_server::decoder_log::{DecoderCounts, Rav1gSaid};
use crate::film_measures::Rows;

use super::{MountedFilm, PLAYER, Sources, UNAVAILABLE, with_base_layer};

/// How the film's AV1 is decoded, if it is AV1.
#[derive(Clone, Debug, Default)]
pub struct Av1 {
    /// The debug server has rav1g decode.
    pub wants_rav1g: bool,
    /// The processor or rav1g decodes the film, and it is AV1.
    pub is_software: bool,
    pub is_rav1g: bool,
    /// Why there is no rav1g here.
    pub library: Option<String>,
    /// None: nobody knows yet whether the graphics processor decodes it.
    pub gpu_engine: Option<bool>,
    pub verdict: Option<String>,
    /// A film before this one had to go on without rav1g.
    pub was_withdrawn: bool,
    /// What rav1g said of the last film that it was to decode.
    pub said: Rav1gSaid,
}

/// A row and what it says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DebugRow(pub &'static str, pub String);

/// The engine's own count of the film's pictures, which starts anew after a seek or a pause.
#[derive(Clone, Copy, Debug, Default)]
pub struct EngineFrames {
    pub rendered: u64,
    pub dropped: u64,
    pub corrupted: u64,
    pub frames_per_second: f64,
    pub delay: f64,
}

/// What only a debug build asks of the film.
#[derive(Clone, Debug, Default)]
pub struct DebugReadings {
    pub frames: Option<EngineFrames>,
    pub smoothness: Option<NativeSmoothnessSnapshot>,
    /// Of a reader that can read anywhere, and whether its server gives any part of the file.
    pub reads: Option<(RangeStats, bool)>,
    /// What FFmpegInteropX was set to, once it was.
    pub read_ahead: Option<String>,
    pub stream_reads: Option<String>,
    pub hdr_support: Option<String>,
    /// The switches in words: decoder, tone map and colour info.
    pub overrides: [String; 3],
    pub hdr_output: String,
    pub display_mode: String,
    pub decoder: DecoderCounts,
    pub av1: Av1,
    pub measured: Rows,
    pub xbox_memory: String,
}

/// `debug hdr` says how the picture would leave the console. `is_pretended`: the display's HDR10 is only made up.
pub fn hdr_output(sources: &Sources<'_>, is_pretended: bool, maps_range: bool) -> String {
    let Some(plan) = sources.plan else {
        return if is_pretended {
            "console tone map (debug; awaiting plan)"
        } else {
            "detected (awaiting plan)"
        }
        .to_owned();
    };
    let output = match (requires_hdr10(plan), is_pretended) {
        _ if maps_range => "SDR / console tone map",
        (true, true) => "console tone map (debug)",
        (true, false) => "HDR10 HDMI",
        (false, true) => "SDR (HDR pretend debug armed)",
        (false, false) => "SDR / server tone map",
    };
    with_base_layer(output, plan)
}

pub fn debug_rows(
    stats: &StatsArgs,
    film: Option<&MountedFilm>,
    readings: DebugReadings,
) -> Vec<DebugRow> {
    let has_player = film.is_some_and(|film| film.playing.is_some());
    let has_source = film.is_some_and(|film| film.streams.is_known());
    let smooth = readings.smoothness.as_ref().filter(|_| has_player);
    let frames = readings.frames.filter(|_| has_player).map(engine_frames);
    let dropped = smooth.map(|smooth| smooth.dropped_frames.to_string());
    let reads = readings.reads.as_ref();
    let waits = reads.filter(|(_, gives_parts)| *gives_parts);
    let measured = readings.measured;
    // Only a source that is there was set to something.
    let [decoder, tone_map, color_info] = readings.overrides;
    let is_set = has_source && readings.read_ahead.is_some();
    let set = |word: String| said(is_set.then_some(word));
    let of_source = |word: Option<String>| said(word.filter(|_| has_source));
    // Without a source nothing decodes, whatever the last film's decoder said.
    let counts = readings.decoder;
    let counts = if has_source {
        counts
    } else {
        DecoderCounts::default()
    };

    let mut rows: Vec<DebugRow> = hud_rows(stats)
        .into_iter()
        .map(|row| DebugRow(row.label, row.value))
        .collect();
    rows.extend([
        DebugRow("Player", said(has_player.then(|| PLAYER.to_owned()))),
        DebugRow("Engine frames", said(frames)),
        DebugRow("Stalls", said(smooth.map(stalls_text))),
        DebugRow("Dropped (engine)", said(dropped)),
        DebugRow("Decode rate", counts.rate_text(stats.frame_rate)),
        DebugRow("Stage GPU", measured.stage_gpu),
        DebugRow("Tone-map peak", measured.tone_map_peak),
        DebugRow("Decoder discarded", counts.discarded_text()),
        DebugRow("Starved", counts.starved_text()),
        DebugRow("Playback time", said(smooth.map(super::playback_time_text))),
        DebugRow("HDR output", readings.hdr_output),
        DebugRow("Display mode", readings.display_mode),
        DebugRow("Late frames", measured.late_frames),
        DebugRow(
            "Stream waits",
            said(waits.map(|(reads, _)| stream_waits(reads))),
        ),
        DebugRow(
            "Film reader",
            said(reads.map(|(reads, _)| film_reader(reads))),
        ),
        DebugRow("Read-ahead", of_source(readings.read_ahead)),
        DebugRow("Stream reads", of_source(readings.stream_reads)),
        DebugRow("FFmpeg HDR", of_source(readings.hdr_support)),
        DebugRow("FFmpeg decoder override", set(decoder)),
        DebugRow("FFmpeg tone map override", set(tone_map)),
        DebugRow("FFmpeg colour info override", set(color_info)),
        DebugRow(
            "AV1 decoder",
            said(has_source.then(|| av1_decoder(readings.av1))),
        ),
        DebugRow("Video media type (track)", measured.track),
        DebugRow("Video media type (mss)", measured.sample),
        DebugRow("Xbox memory", readings.xbox_memory),
        DebugRow("Delivered ahead", measured.delivered_ahead),
    ]);
    if film.is_some() {
        rows.push(DebugRow("CPU", measured.cpu));
    }
    rows
}

fn said(value: Option<String>) -> String {
    value.unwrap_or_else(|| UNAVAILABLE.to_owned())
}

/// Which decoder has the film, from what is known of the output, and from what rav1g said of it.
fn av1_decoder(av1: Av1) -> String {
    let selected = if av1.wants_rav1g { "rav1g" } else { "dav1d" };
    if !av1.is_software {
        return format!("not software AV1 · switch {selected}");
    }
    let said = av1.said;
    let of_rav1g = |word: Option<String>| word.filter(|_| av1.is_rav1g);
    describe(&DescribeArgs {
        selected: selected.to_owned(),
        rav1g_route: av1.is_rav1g,
        library: av1.library,
        gpu_engine: av1.gpu_engine,
        verdict: av1.verdict,
        fallback: of_rav1g(said.fallback),
        failed: of_rav1g(said.failed),
        output: of_rav1g(said.output),
        remounted: av1.was_withdrawn,
    })
}

fn engine_frames(frames: EngineFrames) -> String {
    let known = |value: f64, text: String| {
        if value.is_finite() {
            text
        } else {
            "?".to_owned()
        }
    };
    let (rate, delay) = (frames.frames_per_second, frames.delay);
    format!(
        "rendered {} · dropped {} · corrupted {} · {} fps · frame delay {}",
        frames.rendered,
        frames.dropped,
        frames.corrupted,
        known(rate, format_fixed(rate, 2)),
        known(delay, without_zeros(format_fixed(delay, 3)))
    )
}

/// At most three decimals, without zeros at the end.
fn without_zeros(text: String) -> String {
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

pub(super) fn stalls_text(smooth: &NativeSmoothnessSnapshot) -> String {
    let ms = |seconds: f64| format_fixed(seconds * 1000.0, 0);
    let by_decoder = smooth.stalled_seconds - smooth.network_stalled_seconds;
    format!(
        "{} · {} ms · longest {} ms · last 10 s {}/{} ms · network {}/{} ms · decoder {}/{} ms",
        smooth.stalls,
        ms(smooth.stalled_seconds),
        ms(smooth.longest_stall_seconds),
        smooth.recent_stalls,
        ms(smooth.recent_stalled_seconds),
        smooth.network_stalls,
        ms(smooth.network_stalled_seconds),
        smooth.stalls - smooth.network_stalls,
        ms(by_decoder.max(0.0))
    )
}

fn stream_waits(reads: &RangeStats) -> String {
    let ms = |us: u64| format_fixed(us as f64 / 1000.0, 1);
    format!(
        "{} · max {} ms · total {} ms · blocks {} new {} reused {}",
        reads.demand_waits,
        ms(reads.max_demand_wait_us),
        ms(reads.demand_wait_us),
        reads.block_fetches,
        reads.block_allocations,
        reads.block_reuses
    )
}

fn film_reader(reads: &RangeStats) -> String {
    format!(
        "{} MiB ahead · HTTP/3 {} of {} MiB · retries {} · reconnects {}",
        reads.buffered_bytes >> 20,
        reads.http3_bytes >> 20,
        reads.downloaded_bytes >> 20,
        reads.retries,
        reads.reconnects
    )
}

/// The log's line of what the film's reader fetched so far.
pub fn reads_line(reads: &RangeStats) -> String {
    let ms = |us: u64| format_fixed(us as f64 / 1000.0, 0);
    // No read yet: the largest number.
    let smallest = reads.smallest_read.min(i64::MAX.cast_unsigned());
    format!(
        "player: range reads={} fetches={} hits={} prefetchhits={} bytes={} minread={smallest} waits={} waitms={} maxwaitms={} down={} ahead={} h3={} retries={} reconnects={}",
        reads.reads,
        reads.block_fetches,
        reads.cache_hits,
        reads.prefetch_hits,
        reads.bytes_read,
        reads.demand_waits,
        ms(reads.demand_wait_us),
        ms(reads.max_demand_wait_us),
        reads.downloaded_bytes,
        reads.buffered_bytes,
        reads.http3_bytes,
        reads.retries,
        reads.reconnects
    )
}
