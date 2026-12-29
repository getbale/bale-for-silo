use bale_core::playback_stats::rows::hud_rows;
use bale_core::range_stream::RangeStats;
use serde_json::json;

use super::debug_rows::{
    Av1, DebugReadings, DebugRow, EngineFrames, debug_rows, hdr_output, reads_line,
};
use super::*;
use crate::debug_server::decoder_log::{DecoderLog, Rav1gSaid};
use crate::film_measures::Rows;

fn plan(delivery: &str, range: &str) -> PlaybackPlan {
    serde_json::from_value(json!({
        "delivery": delivery,
        "source": { "container": "mkv", "video_codec": "hevc", "frame_rate": 23.976, "dynamic_range": range },
        "effective_recipe": { "frame_rate": 25.0, "dynamic_range": range },
    }))
    .unwrap()
}

fn film() -> MountedFilm {
    MountedFilm {
        is_ffmpeg: Some(true),
        playing: Some(Playing {
            media: Media::Playing,
        }),
        streams: Streams {
            video: Some(Video {
                codec: "hevc".to_owned(),
                decoder: "FFmpeg (D3D11)".to_owned(),
                width: 3840,
                height: 2160,
                frames_per_second: 23.976,
            }),
            audio: Some(Audio {
                codec: "eac3".to_owned(),
                decoder: "FFmpeg (EAC3)".to_owned(),
                channels: 6,
            }),
            packets: None,
        },
        ..MountedFilm::default()
    }
}

fn sources<'a>(plan: &'a PlaybackPlan, film: Option<&'a MountedFilm>) -> Sources<'a> {
    Sources {
        plan: Some(plan),
        versions: &[],
        film,
        is_seeking: false,
        subtitles: Some("Off"),
    }
}

#[test]
fn before_a_film_has_its_route_no_engine_is_named() {
    let plan = plan("original_http", "sdr");
    let stats = sources(&plan, None).figures();
    assert_eq!(
        (stats.backend_display_name, stats.backend_route),
        (None, None)
    );
    assert_eq!(stats.play_method.as_deref(), Some("Direct play"));
    assert_eq!(stats.subtitles, None);

    let unrouted = MountedFilm::default();
    let stats = sources(&plan, Some(&unrouted)).figures();
    assert_eq!(
        (stats.backend_display_name, stats.backend_route),
        (None, None)
    );
    assert_eq!(stats.subtitles.as_deref(), Some("Off"));
    assert_eq!(stats.playback_rate, None);
}

#[test]
fn a_routed_film_names_the_engine_and_windows_reader_its_route() {
    let plan = plan("original_http", "sdr");
    let mut mounted = MountedFilm {
        is_ffmpeg: Some(false),
        ..MountedFilm::default()
    };
    let stats = sources(&plan, Some(&mounted)).figures();
    assert_eq!(stats.backend_display_name.as_deref(), Some("Bale Engine"));
    assert_eq!(stats.backend_route.as_deref(), Some("Native Direct"));
    mounted.is_ffmpeg = Some(true);
    let stats = sources(&plan, Some(&mounted)).figures();
    assert_eq!(stats.backend_route, None);
}

#[test]
fn an_open_film_names_its_route_streams_and_state() {
    let plan = plan("original_http", "hdr10");
    let mut film = film();
    let stats = sources(&plan, Some(&film)).figures();
    assert_eq!(stats.backend_route.as_deref(), Some("Bale Direct"));
    assert_eq!(stats.resolution.as_deref(), Some("3840×2160"));
    assert_eq!(stats.audio_channel_count, Some(6));
    assert_eq!(stats.phase.as_deref(), Some("Playing"));
    assert_eq!(stats.playback_rate, Some(1.0));

    film.streams.packets = Some("status 0".to_owned());
    let stats = sources(&plan, Some(&film)).figures();
    let route = "Bale Direct (HuitzilAV)";
    assert_eq!(stats.backend_route.as_deref(), Some(route));
    film.streams.packets = None;

    film.is_forward_only = true;
    let stats = sources(&plan, Some(&film)).figures();
    assert_eq!(stats.backend_route.as_deref(), Some("Bale Progressive"));
    film.is_hls = true;
    let stats = sources(&plan, Some(&film)).figures();
    assert_eq!(stats.backend_route.as_deref(), Some("Bale HLS"));
    film.streams.packets = Some("reading".to_owned());
    let mut asked = sources(&plan, Some(&film));
    asked.is_seeking = true;
    let stats = asked.figures();
    let route = "Bale HLS packets (reading)";
    assert_eq!(stats.backend_route.as_deref(), Some(route));
    assert_eq!(stats.phase.as_deref(), Some("Seeking"));
}

#[test]
fn a_transcode_has_the_recipes_frame_rate_until_the_film_says_its_own() {
    let plan = plan("server_transcode_hls", "sdr");
    let mut film = film();
    film.is_hls = true;
    film.streams.video.as_mut().unwrap().frames_per_second = 0.0;
    let rate = |film: &MountedFilm| sources(&plan, Some(film)).figures().frame_rate;
    assert_eq!(rate(&film), Some(25.0));
    film.is_hls = false;
    assert_eq!(rate(&film), Some(23.976));
    film.streams.video.as_mut().unwrap().frames_per_second = 24.0;
    assert_eq!(rate(&film), Some(24.0));
}

#[test]
fn a_long_codec_name_is_one_cut_line() {
    assert_eq!(on_one_line(" a \n b\t", 80), "a b");
    let cut = on_one_line(&"x".repeat(81), 80);
    assert_eq!(cut, "x".repeat(77) + "...");
}

fn smooth() -> NativeSmoothnessSnapshot {
    NativeSmoothnessSnapshot {
        dropped_frames: 2,
        missed_frames: 19.5,
        missed_percent: 2.5,
        stalls: 3,
        stalled_seconds: 0.5,
        longest_stall_seconds: 0.25,
        recent_stalls: 1,
        recent_stalled_seconds: 0.1,
        network_stalls: 1,
        network_stalled_seconds: 0.2,
        wall_seconds: 10.0,
        media_seconds: 9.7,
        has_missed_frames: 1,
        has_missed_percent: 1,
        ..NativeSmoothnessSnapshot::default()
    }
}

#[test]
fn what_was_measured_joins_the_figures() {
    let plan = plan("original_http", "sdr");
    let film = film();
    let stats = sources(&plan, Some(&film)).figures();
    let stats = with_measured(stats, Some(&smooth()), Some(12_300_000), (3, 2.5));
    let rows = hud_rows(&stats);
    let has = |label: &str, value: &str| {
        assert!(
            rows.iter()
                .any(|row| row.label == label && row.value == value),
            "{label}"
        );
    };
    has("Dropped frames", "2");
    has("Missed frames", "20 (2.5%)");
    has("Network throughput", "12.3 Mbps");
    has("Buffering", "3 times, 2.5 s");
    assert_eq!(
        stats.playback_time_text.as_deref(),
        Some("10.0 s for 9.7 s of media")
    );

    let unknown = NativeSmoothnessSnapshot::default();
    let stats = with_measured(StatsArgs::default(), Some(&unknown), None, (0, 0.0));
    assert_eq!(stats.missed_text, None);
}

#[test]
fn a_film_that_ends_is_summed_up_on_one_line() {
    let (begins, ends) = smoothness_summary(&smooth());
    assert_eq!(
        begins,
        "player: smoothness summary Missed frames: 20 (2.5%); Stalls: 3 · 500 ms · longest 250 ms · last 10 s 1/100 ms · \
         network 1/200 ms · decoder 2/300 ms; Dropped (engine): 2"
    );
    assert_eq!(ends, "Playback time: 10.0 s for 9.7 s of media");
    let (unknown, _) = smoothness_summary(&NativeSmoothnessSnapshot::default());
    assert!(unknown.contains("Missed frames: unavailable; Stalls: 0"));
}

#[test]
fn the_bandwidth_is_sampled_and_kept() {
    let mut bandwidth = Bandwidth::default();
    bandwidth.sample(Some((1_000_000, 1_000_000)));
    assert_eq!(bandwidth.last(), Some(8_000_000));
    bandwidth.new_film();
    assert_eq!(bandwidth.last(), Some(8_000_000));
    bandwidth.sample(None);
    assert_eq!(bandwidth.last(), None);
}

#[test]
fn the_shelf_says_how_the_picture_leaves_the_console() {
    let hdr = plan("original_http", "hdr10");
    let mut film = film();
    let asked = sources(&hdr, Some(&film));
    assert_eq!(asked.hdr_output().as_deref(), Some("HDR10 HDMI"));
    let shelf = asked.shelf(asked.figures(), "1080p".to_owned(), asked.hdr_output());
    let display = shelf.display.unwrap();
    assert_eq!(display.engine.as_deref(), Some("IMFMediaEngine"));
    assert_eq!((display.tone_map, display.late_frames), (None, None));

    film.maps_range = true;
    let output = sources(&hdr, Some(&film)).hdr_output();
    assert_eq!(output.as_deref(), Some("SDR / console tone map"));
    let sdr = plan("original_http", "sdr");
    let output = sources(&sdr, None).hdr_output();
    assert_eq!(output.as_deref(), Some("SDR / server tone map"));
    let nothing = Sources {
        plan: None,
        ..sources(&sdr, None)
    };
    assert_eq!(nothing.hdr_output(), None);
}

#[test]
fn a_debug_build_says_which_hdr_it_makes_up() {
    let (hdr, sdr) = (plan("original_http", "hdr10"), plan("original_http", "sdr"));
    let says =
        |plan: &PlaybackPlan, pretends, maps| hdr_output(&sources(plan, None), pretends, maps);
    assert_eq!(says(&hdr, true, false), "console tone map (debug)");
    assert_eq!(says(&hdr, false, false), "HDR10 HDMI");
    assert_eq!(says(&hdr, true, true), "SDR / console tone map");
    assert_eq!(says(&sdr, true, false), "SDR (HDR pretend debug armed)");
    assert_eq!(says(&sdr, false, false), "SDR / server tone map");
    let nothing = Sources {
        plan: None,
        ..sources(&sdr, None)
    };
    let waits = "console tone map (debug; awaiting plan)";
    assert_eq!(hdr_output(&nothing, true, false), waits);
    assert_eq!(
        hdr_output(&nothing, false, false),
        "detected (awaiting plan)"
    );
}

fn reads() -> RangeStats {
    RangeStats {
        reads: 10,
        bytes_read: 4096,
        smallest_read: u64::MAX,
        block_fetches: 5,
        demand_waits: 2,
        demand_wait_us: 30_500,
        max_demand_wait_us: 20_250,
        downloaded_bytes: 9 << 20,
        buffered_bytes: 3 << 20,
        http3_bytes: 8 << 20,
        block_allocations: 4,
        block_reuses: 1,
        retries: 1,
        ..RangeStats::default()
    }
}

fn value<'a>(rows: &'a [DebugRow], label: &str) -> &'a str {
    let row = rows.iter().find(|row| row.0 == label).unwrap();
    &row.1
}

#[test]
fn a_debug_build_adds_its_rows_in_their_order() {
    let film = film();
    let decoder = DecoderLog::new();
    decoder.hears("Bale decode-ahead timing: starved=6");
    let readings = DebugReadings {
        frames: Some(EngineFrames {
            rendered: 240,
            dropped: 2,
            corrupted: 0,
            frames_per_second: 23.976,
            delay: f64::NAN,
        }),
        smoothness: Some(smooth()),
        reads: Some((reads(), true)),
        read_ahead: Some("on".to_owned()),
        stream_reads: None,
        hdr_support: Some("Automatic".to_owned()),
        overrides: ["default", "off", "default"].map(str::to_owned),
        hdr_output: "HDR10 HDMI".to_owned(),
        display_mode: "1080p".to_owned(),
        decoder: decoder.counts(),
        av1: Av1::default(),
        measured: Rows {
            stage_gpu: "0.1 ms".to_owned(),
            tone_map_peak: "600 nits".to_owned(),
            late_frames: "1".to_owned(),
            delivered_ahead: "0.5 s".to_owned(),
            track: "HEVC".to_owned(),
            sample: "P010".to_owned(),
            cpu: "1 core".to_owned(),
        },
        xbox_memory: "app 900 MiB".to_owned(),
    };
    let rows = debug_rows(&StatsArgs::default(), Some(&film), readings);
    let labels: Vec<&str> = rows.iter().map(|row| row.0).collect();
    let expected = [
        "Player",
        "Engine frames",
        "Stalls",
        "Dropped (engine)",
        "Decode rate",
        "Stage GPU",
        "Tone-map peak",
        "Decoder discarded",
        "Starved",
        "Playback time",
        "HDR output",
        "Display mode",
        "Late frames",
        "Stream waits",
        "Film reader",
        "Read-ahead",
        "Stream reads",
        "FFmpeg HDR",
        "FFmpeg decoder override",
        "FFmpeg tone map override",
        "FFmpeg colour info override",
        "AV1 decoder",
        "Video media type (track)",
        "Video media type (mss)",
        "Xbox memory",
        "Delivered ahead",
        "CPU",
    ];
    assert_eq!(labels, expected);
    let says = |label: &str, text: &str| assert_eq!(value(&rows, label), text, "{label}");
    says("Player", "IMFMediaEngine");
    says(
        "Engine frames",
        "rendered 240 · dropped 2 · corrupted 0 · 23.98 fps · frame delay ?",
    );
    says(
        "Stalls",
        "3 · 500 ms · longest 250 ms · last 10 s 1/100 ms · network 1/200 ms · decoder 2/300 ms",
    );
    says("Dropped (engine)", "2");
    says(
        "Stream waits",
        "2 · max 20.3 ms · total 30.5 ms · blocks 5 new 4 reused 1",
    );
    says(
        "Film reader",
        "3 MiB ahead · HTTP/3 8 of 9 MiB · retries 1 · reconnects 0",
    );
    says("Stream reads", "unavailable");
    says("FFmpeg tone map override", "off");
    says("Decode rate", "unavailable / ? fps");
    says("Decoder discarded", "unavailable (on decoder close)");
    says("Starved", "6");
    says("AV1 decoder", "not software AV1 · switch dav1d");
    says("Stage GPU", "0.1 ms");
    says("Tone-map peak", "600 nits");
    says("Late frames", "1");
    says("Video media type (track)", "HEVC");
    says("Video media type (mss)", "P010");
    says("Xbox memory", "app 900 MiB");
    says("Delivered ahead", "0.5 s");
    says("CPU", "1 core");
}

#[test]
fn without_a_film_the_debug_rows_know_nothing() {
    let rows = debug_rows(&StatsArgs::default(), None, DebugReadings::default());
    assert_eq!(rows.last().unwrap().0, "Delivered ahead");
    for label in [
        "AV1 decoder",
        "Starved",
        "Player",
        "Engine frames",
        "Stalls",
        "Film reader",
        "FFmpeg HDR",
        "FFmpeg decoder override",
    ] {
        assert_eq!(value(&rows, label), "unavailable", "{label}");
    }
}

#[test]
fn which_decoder_has_av1_is_said_with_what_rav1g_said() {
    let film = film();
    let row = |film: Option<&MountedFilm>, av1: Av1| {
        let readings = DebugReadings {
            av1,
            ..DebugReadings::default()
        };
        let rows = debug_rows(&StatsArgs::default(), film, readings);
        value(&rows, "AV1 decoder").to_owned()
    };
    let playing = Av1 {
        wants_rav1g: true,
        is_software: true,
        is_rav1g: true,
        said: Rav1gSaid {
            fallback: Some("fallback to dav1d (device)".to_owned()),
            ..Rav1gSaid::default()
        },
        ..Av1::default()
    };
    let fell_back = "dav1d (rav1g fallback to dav1d (device))";
    assert_eq!(row(Some(&film), playing.clone()), fell_back);
    // What rav1g said is of a film that it was to have.
    let other = Av1 {
        is_rav1g: false,
        ..playing.clone()
    };
    assert_eq!(
        row(Some(&film), other),
        "dav1d (not a software AV1 route) · switch rav1g"
    );
    let of_hardware = Av1 {
        is_software: false,
        ..playing.clone()
    };
    assert_eq!(
        row(Some(&film), of_hardware),
        "not software AV1 · switch rav1g"
    );
    assert_eq!(row(None, playing), "unavailable");
}

#[test]
fn a_frame_delay_has_no_empty_decimals() {
    let film = film();
    let row = |delay| {
        let readings = DebugReadings {
            frames: Some(EngineFrames {
                delay,
                ..EngineFrames::default()
            }),
            ..DebugReadings::default()
        };
        let rows = debug_rows(&StatsArgs::default(), Some(&film), readings);
        value(&rows, "Engine frames").to_owned()
    };
    assert!(row(2.0).ends_with("0.00 fps · frame delay 2"));
    assert!(row(0.0416).ends_with("frame delay 0.042"));
}

#[test]
fn the_log_has_what_the_reader_fetched() {
    let line = "player: range reads=10 fetches=5 hits=0 prefetchhits=0 bytes=4096 minread=9223372036854775807 waits=2 waitms=31 maxwaitms=20 down=9437184 ahead=3145728 h3=8388608 retries=1 reconnects=0";
    assert_eq!(reads_line(&reads()), line);
}
