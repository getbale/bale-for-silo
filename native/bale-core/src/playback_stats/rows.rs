//! The stats' label/value rows, one view per call: the Stats tab's sections, the Options shelf's pages and the debug
//! overlay's flat list. A value Bale cannot measure is left out, never faked.

use serde::{Deserialize, Serialize};

use super::labels;
use crate::dotnet::{char_to_upper_invariant, double, is_blank, non_empty, optional_double};

/// The most rows on one shelf page.
const PAGE_SIZE: usize = 9;

/// Bale's `PlaybackStats` record. The smoothness texts arrive finished.
#[derive(Debug, Deserialize)]
pub struct StatsArgs {
    backend_display_name: Option<String>,
    backend_route: Option<String>,
    play_method: Option<String>,
    container: Option<String>,
    notes: Vec<Option<String>>,
    subtitles: Option<String>,
    #[serde(deserialize_with = "optional_double")]
    playback_rate: Option<f64>,
    phase: Option<String>,
    estimated_bandwidth_bps: Option<i64>,
    dropped_frames: Option<i64>,
    /// `PlaybackSmoothnessSnapshot.MissedText`, only when missed frames are measured.
    missed_text: Option<String>,
    stalls: Option<i64>,
    playback_time_text: Option<String>,
    delivery: Option<String>,
    video_decoder_name: Option<String>,
    audio_decoder_name: Option<String>,
    video_codec: Option<String>,
    resolution: Option<String>,
    #[serde(deserialize_with = "optional_double")]
    frame_rate: Option<f64>,
    hdr_mode: Option<String>,
    audio_codec: Option<String>,
    audio_channel_count: Option<i64>,
    source: Option<String>,
    media_bitrate_bps: Option<i64>,
    buffering_count: i64,
    #[serde(deserialize_with = "double")]
    buffering_seconds: f64,
}

/// Bale's `PlaybackStatsDisplay` record.
#[derive(Debug, Deserialize)]
pub struct DisplayArgs {
    mode: Option<String>,
    hdr_output: Option<String>,
    tone_map: Option<String>,
    engine: Option<String>,
    late_frames: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct ShelfArgs {
    pub stats: StatsArgs,
    display: Option<DisplayArgs>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Row {
    pub label: &'static str,
    pub value: String,
}

#[derive(Debug, Serialize)]
pub struct Section {
    id: &'static str,
    title: &'static str,
    rows: Vec<Row>,
}

/// The Stats tab (every build): Apple's three sections in order. A section without rows is left out, as tvOS does.
pub fn official_sections(stats: &StatsArgs) -> Vec<Section> {
    let sections = [
        ("playback", "Playback", playback_rows(stats)),
        ("stream", "Stream", stream_rows(stats)),
        ("engine", "Engine", engine_rows(stats)),
    ];
    let shown = sections.into_iter().filter(|(_, _, rows)| !rows.is_empty());
    shown
        .map(|(id, title, rows)| Section { id, title, rows })
        .collect()
}

/// The Options shelf's unnamed pages, kept within their stream, health and display groups.
pub fn shelf_pages(args: &ShelfArgs) -> Vec<Vec<Row>> {
    let groups = [
        shelf_stream_rows(&args.stats),
        shelf_health_rows(&args.stats),
        shelf_display_rows(&args.stats, args.display.as_ref()),
    ];
    let pages = groups.iter().flat_map(|rows| rows.chunks(PAGE_SIZE));
    pages.map(<[Row]>::to_vec).collect()
}

/// The debug overlay's flat rows: the official rows, then Bale's own diagnostics (the overlay adds its extras).
pub fn hud_rows(stats: &StatsArgs) -> Vec<Row> {
    let mut rows: Vec<Row> = official_sections(stats)
        .into_iter()
        .flat_map(|section| section.rows)
        .collect();
    for row in rows.iter_mut().filter(|row| row.label.is_empty()) {
        row.label = "Diagnostics";
    }
    // Shown as it is, without trimming.
    if let Some(source) = stats
        .source
        .clone()
        .filter(|source| !is_blank(Some(source)))
    {
        rows.push(Row {
            label: "Source",
            value: source,
        });
    }
    add(&mut rows, "Media bitrate", media_bitrate(stats));
    add(&mut rows, "Buffering", buffering(stats));
    rows
}

fn playback_rows(stats: &StatsArgs) -> Vec<Row> {
    let mut rows = Vec::new();
    let method = join(" · ", [stats.play_method.clone(), stats.container.clone()]);
    add(&mut rows, "Playback", method);
    let video = [
        labels::video_codec(stats.video_codec.as_deref()),
        stats.resolution.clone(),
        labels::frame_rate(stats.frame_rate),
    ];
    add(&mut rows, "Video", join(" · ", video));
    add(&mut rows, "Dynamic range", stats.hdr_mode.clone());
    add(&mut rows, "Audio", audio(stats));
    add(&mut rows, "Subtitles", stats.subtitles.clone());
    // The speed is a setting the viewer chose; it is a stat only while it changes what the other rows mean.
    let changed = playback_rate(stats).filter(|rate| (rate - 1.0).abs() > 0.001);
    add(&mut rows, "Playback rate", changed.map(labels::rate));
    // The reason and the warnings share one label; only the first row carries it (Apple's Diagnostics).
    let notes = stats
        .notes
        .iter()
        .flatten()
        .filter(|note| !is_blank(Some(note)));
    rows.extend(notes.enumerate().map(|(index, note)| Row {
        label: if index == 0 { "Diagnostics" } else { "" },
        value: sentence(note),
    }));
    rows
}

fn stream_rows(stats: &StatsArgs) -> Vec<Row> {
    let mut rows = Vec::new();
    add(&mut rows, "Playback status", phase(stats));
    add(&mut rows, "Network throughput", throughput(stats));
    add(
        &mut rows,
        "Dropped frames",
        labels::grouped_count(stats.dropped_frames),
    );
    // Owner-approved (2026-11-17): Bale's smoothness reading, which the engine's drops feed but do not equal.
    add(&mut rows, "Missed frames", stats.missed_text.clone());
    rows
}

fn engine_rows(stats: &StatsArgs) -> Vec<Row> {
    let mut rows = Vec::new();
    add(&mut rows, "Route", stats.backend_route.clone());
    add(&mut rows, "Delivery", stats.delivery.clone());
    add(&mut rows, "Backend", stats.backend_display_name.clone());
    add(&mut rows, "Video", stats.video_decoder_name.clone());
    add(&mut rows, "Audio", stats.audio_decoder_name.clone());
    rows
}

fn shelf_stream_rows(stats: &StatsArgs) -> Vec<Row> {
    let mut rows = Vec::new();
    // The first that is there, even when it is blank and so not shown.
    let route = stats.play_method.as_ref();
    let route = route
        .or(stats.backend_route.as_ref())
        .or(stats.delivery.as_ref());
    add(&mut rows, "Route", route.cloned());
    add(&mut rows, "Container", stats.container.clone());
    add(
        &mut rows,
        "Video codec",
        labels::video_codec(stats.video_codec.as_deref()),
    );
    add(&mut rows, "Size", stats.resolution.clone());
    add(
        &mut rows,
        "Frame rate",
        labels::frame_rate(stats.frame_rate),
    );
    add(&mut rows, "Dynamic range", stats.hdr_mode.clone());
    add(&mut rows, "Audio", audio(stats));
    add(&mut rows, "Subtitles", stats.subtitles.clone());
    rows
}

fn shelf_health_rows(stats: &StatsArgs) -> Vec<Row> {
    let mut rows = Vec::new();
    add(&mut rows, "Status", phase(stats));
    add(&mut rows, "Rate", playback_rate(stats).map(labels::rate));
    add(&mut rows, "Throughput", throughput(stats));
    add(&mut rows, "Media bitrate", media_bitrate(stats));
    add(&mut rows, "Buffering", buffering(stats));
    add(
        &mut rows,
        "Dropped frames",
        labels::grouped_count(stats.dropped_frames),
    );
    add(&mut rows, "Missed frames", stats.missed_text.clone());
    add(&mut rows, "Stalls", labels::grouped_count(stats.stalls));
    rows
}

fn shelf_display_rows(stats: &StatsArgs, display: Option<&DisplayArgs>) -> Vec<Row> {
    let mut rows = Vec::new();
    let of_display =
        |field: fn(&DisplayArgs) -> &Option<String>| display.and_then(|d| field(d).clone());
    let decoders = [
        stats.video_decoder_name.clone(),
        stats.audio_decoder_name.clone(),
    ];
    let late_frames = display.and_then(|display| display.late_frames);
    add(&mut rows, "Display mode", of_display(|d| &d.mode));
    add(&mut rows, "HDR output", of_display(|d| &d.hdr_output));
    add(&mut rows, "Tone map", of_display(|d| &d.tone_map));
    add(&mut rows, "Backend", stats.backend_display_name.clone());
    add(&mut rows, "Engine", of_display(|d| &d.engine));
    add(&mut rows, "Decoder", join(" · ", decoders));
    add(&mut rows, "Late frames", labels::grouped_count(late_frames));
    add(&mut rows, "Playback time", stats.playback_time_text.clone());
    rows
}

fn audio(stats: &StatsArgs) -> Option<String> {
    let codec = labels::audio_codec(stats.audio_codec.as_deref());
    join(
        " ",
        [codec, labels::channel_layout(stats.audio_channel_count)],
    )
}

fn phase(stats: &StatsArgs) -> Option<String> {
    labels::phase(stats.phase.as_deref()).map(str::to_owned)
}

fn playback_rate(stats: &StatsArgs) -> Option<f64> {
    stats
        .playback_rate
        .filter(|rate| rate.is_finite() && *rate > 0.0)
}

fn throughput(stats: &StatsArgs) -> Option<String> {
    let known = stats.estimated_bandwidth_bps.filter(|&bps| bps >= 0);
    known.map(labels::bitrate)
}

fn media_bitrate(stats: &StatsArgs) -> Option<String> {
    let known = stats.media_bitrate_bps.filter(|&bps| bps > 0);
    known.map(labels::bitrate)
}

fn buffering(stats: &StatsArgs) -> Option<String> {
    let (count, seconds) = (stats.buffering_count, stats.buffering_seconds);
    // Rust writes an infinity as "inf"; the invariant culture's name is "Infinity".
    let seconds = if seconds.is_infinite() {
        crate::dotnet::format_fixed(seconds, 1)
    } else {
        format!("{seconds:.1}")
    };
    (count > 0).then(|| format!("{count} times, {seconds} s"))
}

fn add(rows: &mut Vec<Row>, label: &'static str, value: Option<String>) {
    if let Some(value) = non_empty(value.as_deref()) {
        rows.push(Row {
            label,
            value: value.to_owned(),
        });
    }
}

/// The non-empty parts joined with `separator`, or `None` when none is left.
fn join<const N: usize>(separator: &str, parts: [Option<String>; N]) -> Option<String> {
    let present: Vec<&str> = parts
        .iter()
        .filter_map(|part| non_empty(part.as_deref()))
        .collect();
    (!present.is_empty()).then(|| present.join(separator))
}

/// The reason and notes are the server's words, lower case; Apple's Diagnostics starts them with a capital.
fn sentence(text: &str) -> String {
    let mut chars = text.chars();
    let first = chars.next().map(char_to_upper_invariant);
    first.into_iter().chain(chars).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sentence_starts_with_one_simple_capital() {
        assert_eq!(sentence("audio converted"), "Audio converted");
        assert_eq!(sentence("ßa"), "ßa");
        assert_eq!(sentence("𐐨a"), "𐐨a");
        assert_eq!(sentence(""), "");
    }

    #[test]
    fn joins_only_what_is_there() {
        let some = |text: &str| Some(text.to_owned());
        assert_eq!(
            join(" · ", [some(" a "), some(" "), None, some("b")]),
            some("a · b")
        );
        assert_eq!(join(" ", [None, some("\u{a0}")]), None);
    }
}
