//! The stats' label/value rows, one view per call: the Options shelf's pages and the debug overlay's flat list. A value Bale cannot measure is left out, never faked.

use serde::{Deserialize, Serialize};

use super::labels;
use crate::dotnet::{char_to_upper_invariant, double, is_blank, non_empty, optional_double};

/// The most rows on one shelf page.
const PAGE_SIZE: usize = 9;

/// Bale's `PlaybackStats` record. The smoothness texts arrive finished.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct StatsArgs {
    pub backend_display_name: Option<String>,
    pub backend_route: Option<String>,
    pub play_method: Option<String>,
    pub container: Option<String>,
    pub notes: Vec<Option<String>>,
    pub subtitles: Option<String>,
    #[serde(deserialize_with = "optional_double")]
    pub playback_rate: Option<f64>,
    pub phase: Option<String>,
    pub estimated_bandwidth_bps: Option<i64>,
    pub dropped_frames: Option<i64>,
    /// `PlaybackSmoothnessSnapshot.MissedText`, only when missed frames are measured.
    pub missed_text: Option<String>,
    pub stalls: Option<i64>,
    pub playback_time_text: Option<String>,
    pub delivery: Option<String>,
    pub video_decoder_name: Option<String>,
    pub audio_decoder_name: Option<String>,
    pub video_codec: Option<String>,
    pub resolution: Option<String>,
    #[serde(deserialize_with = "optional_double")]
    pub frame_rate: Option<f64>,
    pub hdr_mode: Option<String>,
    pub audio_codec: Option<String>,
    pub audio_channel_count: Option<i64>,
    pub source: Option<String>,
    pub media_bitrate_bps: Option<i64>,
    pub buffering_count: i64,
    #[serde(deserialize_with = "double")]
    pub buffering_seconds: f64,
}

/// Bale's `PlaybackStatsDisplay` record.
#[derive(Debug, Default, Deserialize)]
pub struct DisplayArgs {
    pub mode: Option<String>,
    pub hdr_output: Option<String>,
    pub tone_map: Option<String>,
    pub engine: Option<String>,
    pub late_frames: Option<i64>,
}

#[derive(Debug, Default, Deserialize)]
pub struct ShelfArgs {
    pub stats: StatsArgs,
    pub display: Option<DisplayArgs>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Row {
    pub label: &'static str,
    pub value: String,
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

/// The rows of Apple's Stats tab: playback, stream, engine.
fn official_rows(stats: &StatsArgs) -> Vec<Row> {
    let mut rows = playback_rows(stats);
    rows.extend(stream_rows(stats));
    rows.extend(engine_rows(stats));
    rows
}

/// Whether there is anything to say about a playback: without it, the Options shelf has no tab for the figures.
pub fn has_figures(stats: &StatsArgs) -> bool {
    !official_rows(stats).is_empty()
}

/// The debug overlay's flat rows: those of Apple's Stats tab, then Bale's own diagnostics (the overlay adds its extras).
pub fn hud_rows(stats: &StatsArgs) -> Vec<Row> {
    let mut rows = official_rows(stats);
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
    // The reason and the warnings (Apple's Diagnostics).
    let notes = stats
        .notes
        .iter()
        .flatten()
        .filter(|note| !is_blank(Some(note)));
    rows.extend(notes.map(|note| Row {
        label: "Diagnostics",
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
    use serde_json::{Value, json};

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

    fn shelf(stats: Value, display: Value) -> Vec<Vec<(&'static str, String)>> {
        let mut args = json!({ "stats": { "notes": [], "buffering_count": 0, "buffering_seconds": 0.0,
            "playback_rate": null, "frame_rate": null }, "display": display });
        let stats = stats.as_object().unwrap().clone();
        args["stats"].as_object_mut().unwrap().extend(stats);
        let pages = shelf_pages(&serde_json::from_value(args).unwrap()).into_iter();
        let pairs = |page: Vec<Row>| page.into_iter().map(|row| (row.label, row.value)).collect();
        pages.map(pairs).collect()
    }

    #[test]
    fn the_shelfs_pages_have_their_groups_and_order() {
        let stats = json!({
            "backend_display_name": "Bale Engine", "backend_route": "Bale Direct", "play_method": "Direct play",
            "container": "MKV", "subtitles": "English", "playback_rate": 1.0, "phase": "Playing",
            "estimated_bandwidth_bps": 12_300_000, "dropped_frames": 2, "missed_text": "20 (2.5%)", "stalls": 1,
            "playback_time_text": "9.7 s", "video_decoder_name": "Windows", "audio_decoder_name": "FFmpeg (AAC)",
            "video_codec": "hevc", "resolution": "3840×2160", "frame_rate": 23.976_023, "hdr_mode": "HDR10",
            "audio_codec": "eac3", "audio_channel_count": 6, "media_bitrate_bps": 19_000_000,
            "buffering_count": 3, "buffering_seconds": 2.5,
        });
        let display = json!({ "mode": "2160p", "hdr_output": "HDR10", "tone_map": "HDR to SDR", "engine": "FFmpeg",
            "late_frames": 0 });
        let pages = shelf(stats, display);
        let page = |rows: &[(&'static str, &str)]| {
            let rows = rows.iter().map(|&(label, value)| (label, value.to_owned()));
            rows.collect::<Vec<_>>()
        };
        assert_eq!(
            pages,
            [
                page(&[
                    ("Route", "Direct play"),
                    ("Container", "MKV"),
                    ("Video codec", "HEVC"),
                    ("Size", "3840×2160"),
                    ("Frame rate", "23.976 fps"),
                    ("Dynamic range", "HDR10"),
                    ("Audio", "EAC3 5.1"),
                    ("Subtitles", "English"),
                ]),
                page(&[
                    ("Status", "Playing"),
                    ("Rate", "1×"),
                    ("Throughput", "12.3 Mbps"),
                    ("Media bitrate", "19.0 Mbps"),
                    ("Buffering", "3 times, 2.5 s"),
                    ("Dropped frames", "2"),
                    ("Missed frames", "20 (2.5%)"),
                    ("Stalls", "1"),
                ]),
                page(&[
                    ("Display mode", "2160p"),
                    ("HDR output", "HDR10"),
                    ("Tone map", "HDR to SDR"),
                    ("Backend", "Bale Engine"),
                    ("Engine", "FFmpeg"),
                    ("Decoder", "Windows · FFmpeg (AAC)"),
                    ("Late frames", "0"),
                    ("Playback time", "9.7 s"),
                ]),
            ]
        );
    }

    #[test]
    fn what_isnt_known_has_no_row_and_no_page() {
        let stats = json!({ "frame_rate": 24.0, "subtitles": "Off", "dropped_frames": 0 });
        let text = str::to_owned;
        assert_eq!(
            shelf(stats, Value::Null),
            [
                vec![("Frame rate", text("24 fps")), ("Subtitles", text("Off"))],
                vec![("Dropped frames", text("0"))]
            ]
        );
        let nothing = json!({ "mode": null, "hdr_output": null, "tone_map": null, "engine": null, "late_frames": null });
        assert!(shelf(json!({}), nothing).is_empty());
    }

    fn flat(stats: Value) -> Vec<(&'static str, String)> {
        let mut args = json!({ "notes": [], "buffering_count": 0, "buffering_seconds": 0.0,
            "playback_rate": null, "frame_rate": null });
        let stats = stats.as_object().unwrap().clone();
        args.as_object_mut().unwrap().extend(stats);
        let rows = hud_rows(&serde_json::from_value(args).unwrap()).into_iter();
        rows.map(|row| (row.label, row.value)).collect()
    }

    #[test]
    fn the_debug_rows_have_apples_first_and_then_bales() {
        let rows = flat(json!({
            "backend_display_name": "Bale Engine", "backend_route": "Bale Direct", "play_method": "Direct play",
            "container": "MKV", "notes": ["container not supported", "audio converted"], "subtitles": "English",
            "phase": "Playing", "estimated_bandwidth_bps": 12_300_000, "dropped_frames": 2, "missed_text": "20 (2.5%)",
            "delivery": "Server Remux HLS", "video_decoder_name": "Media Foundation (FullySupported)",
            "audio_decoder_name": "FFmpeg (AAC)", "video_codec": "hevc", "resolution": "3840×2160",
            "frame_rate": 23.976_023, "hdr_mode": "HDR10", "audio_codec": "eac3", "audio_channel_count": 6,
            "source": "mkv · hevc · 3840x2160", "media_bitrate_bps": 19_000_000, "buffering_count": 3,
            "buffering_seconds": 2.5,
        }));
        let expected = [
            ("Playback", "Direct play · MKV"),
            ("Video", "HEVC · 3840×2160 · 23.976 fps"),
            ("Dynamic range", "HDR10"),
            ("Audio", "EAC3 5.1"),
            ("Subtitles", "English"),
            ("Diagnostics", "Container not supported"),
            ("Diagnostics", "Audio converted"),
            ("Playback status", "Playing"),
            ("Network throughput", "12.3 Mbps"),
            ("Dropped frames", "2"),
            ("Missed frames", "20 (2.5%)"),
            ("Route", "Bale Direct"),
            ("Delivery", "Server Remux HLS"),
            ("Backend", "Bale Engine"),
            ("Video", "Media Foundation (FullySupported)"),
            ("Audio", "FFmpeg (AAC)"),
            ("Source", "mkv · hevc · 3840x2160"),
            ("Media bitrate", "19.0 Mbps"),
            ("Buffering", "3 times, 2.5 s"),
        ];
        assert_eq!(
            rows,
            expected.map(|(label, value)| (label, value.to_owned()))
        );
        assert!(flat(json!({})).is_empty());
    }

    #[test]
    fn a_speed_is_a_figure_only_while_it_isnt_the_normal_one() {
        for (rate, text) in [
            (Value::Null, None),
            (json!(1.0), None),
            (json!(1.0004), None),
            (json!(0.0), None),
            (json!(1.25), Some("1.25×")),
            (json!(0.5), Some("0.5×")),
        ] {
            let rows = flat(json!({ "playback_rate": rate }));
            let row = rows.iter().find(|row| row.0 == "Playback rate");
            assert_eq!(row.map(|row| row.1.as_str()), text);
        }
    }

    #[test]
    fn every_state_has_apples_name() {
        for state in [
            "Loading",
            "Playing",
            "Paused",
            "Seeking",
            "Rebuffering",
            "Ended",
            "Error",
        ] {
            assert_eq!(
                flat(json!({ "phase": state })),
                [("Playback status", state.to_owned())]
            );
        }
    }
}
