use serde_json::{Value, json};

use super::debug::{Av1, Figures, Settings};
use super::*;
use crate::player_stats::debug_rows::DebugRow;

fn samples() -> Value {
    serde_json::from_str(include_str!("../../tests/data/player.json")).unwrap()
}

/// The .NET tests hold the page to the same samples (PlayerHostTests).
#[test]
fn what_the_player_asks_is_as_the_page_reads_it() {
    let asks = [
        Ask::FreeMemory,
        Ask::EnableHdr,
        Ask::MatchDisplay(DisplayWish {
            hdr10: true,
            frame_rate: Some(23.976),
            width: Some(3840),
            height: None,
        }),
        Ask::RestoreDisplay,
        Ask::ProbeFile { film: 7 },
        Ask::OpenLayer,
        Ask::CloseLayer,
        Ask::ShowPicture { film: 7 },
        Ask::HidePicture { film: 7 },
        Ask::OpenError,
        Ask::CloseError,
        Ask::DebugSettings,
        Ask::TakeHang,
        Ask::TakeSeekHang,
        Ask::ShowHost { is_shown: true },
        Ask::LetHostFocus { takes_focus: true },
        Ask::FocusHost,
        Ask::FocusPage,
        Ask::Announce { name: "Pause" },
        Ask::HideSubtitles { is_hidden: true },
        Ask::NamePage {
            name: "It failed. Retry",
        },
        Ask::TakeResources,
        Ask::EndResources,
        Ask::TakeGcLease,
        Ask::EndGcLease,
        Ask::FreePlaybackMemory,
        Ask::ReleaseIdleMemory,
        Ask::FinishSuspend,
        Ask::Over,
        Ask::Reply {
            number: 3,
            status: "200 OK",
            body: "done\n",
        },
        Ask::FilmComes,
        Ask::Rav1gComes,
        Ask::PictureThere {
            film: 7,
            format: 24,
        },
        Ask::ObserveFrames {
            film: 7,
            observer: 4096,
        },
        Ask::NoteSeek {
            film: 7,
            runs: true,
        },
        Ask::Smoothness {
            begins: "player: smoothness summary",
            ends: "Playback time: 1.0 s for 1.0 s of media",
            frame_rate: Some(24.0),
        },
        Ask::Figures(Figures {
            rows: &[
                DebugRow("Player", Some("IMFMediaEngine".to_owned())),
                DebugRow("CPU", None),
            ],
            film: 7,
            reader: "ffmpeg",
            has_opened: true,
            has_started: false,
            has_source: true,
            frame_rate: Some(24.0),
            av1: Av1 {
                switch: "rav1g",
                is_software: true,
                is_rav1g: true,
                library: None,
                gpu_engine: Some(true),
                verdict: Some("ok"),
                was_withdrawn: false,
            },
        }),
    ];
    assert_eq!(json!(asks.to_vec()), samples()["asks"]);
}

#[test]
fn what_the_page_answers_is_as_the_player_reads_it() {
    let answers: Vec<Answer> = serde_json::from_value(samples()["answers"].clone()).unwrap();
    let expected = [
        Answer::Done,
        Answer::Is(true),
        Answer::Is(false),
        Answer::Failed(0x8000_4005_u32.cast_signed()),
    ];
    assert_eq!(answers, expected);
    let layers = [0, 1, 2, -1].map(Layer::from);
    let expected = [Layer::Failed, Layer::NoRoom, Layer::Open, Layer::Failed];
    assert_eq!(layers, expected);
    let opening: Opening = serde_json::from_value(samples()["opening"].clone()).unwrap();
    assert_eq!(opening.clock.pattern, "HH:mm");
}

fn plan(plan: Value) -> PlaybackPlan {
    serde_json::from_value(plan).unwrap()
}

#[test]
fn a_display_goes_by_what_the_server_makes_of_the_film() {
    let size = |delivery: &str| {
        let wish = DisplayWish::of(&plan(json!({
            "delivery": delivery,
            "source": { "width": 3840, "height": 2160, "frame_rate": 24.0 },
            "effective_recipe": { "width": 1920, "frame_rate": 30.0 },
        })));
        (wish.width, wish.height, wish.frame_rate)
    };
    // The file itself comes as it is. A size that the recipe leaves out is the file's.
    assert_eq!(size("original_http"), (Some(3840), Some(2160), Some(24.0)));
    assert_eq!(
        size("server_transcode_hls"),
        (Some(1920), Some(2160), Some(30.0))
    );
    let unknown = DisplayWish::of(&plan(json!({ "delivery": "original_http" })));
    assert_eq!((unknown.width, unknown.frame_rate), (None, None));
}

#[test]
fn without_a_word_of_the_debug_servers_the_player_is_a_viewers() {
    let settings: Settings = serde_json::from_value(json!({})).unwrap();
    assert_eq!(settings.switches(), Default::default());
    assert!(settings.is_ffmpeg_on() && settings.claims.asks_rav1g());
    assert!(settings.delivery.is_none() && !settings.ignores_limits);
}

#[test]
fn the_debug_servers_switches_reach_the_flows() {
    let settings: Settings = serde_json::from_value(samples()["debug_settings"].clone()).unwrap();
    let switches = settings.switches();
    assert_eq!(switches.start_budget_ms, 5000);
    assert_eq!(switches.seek_watchdog_ms, 15_000);
    assert_eq!(switches.opens_near, Some(false));
    assert!(switches.pretends_hdr && switches.matches_frame_rate);
    assert!(!settings.is_ffmpeg_on() && settings.forces_ffmpeg);
    assert_eq!(settings.packets.unwrap().functions, 4096);
    assert_eq!(settings.delivery.as_deref(), Some("hls"));
    assert_eq!(settings.tuning.older_reader, Some(4));
    assert_eq!(
        settings.rav1g_trouble.as_deref(),
        Some("the device was lost")
    );
}

#[test]
fn a_file_of_the_debug_servers_comes_without_a_server() {
    let file: debug::FileToPlay = serde_json::from_value(samples()["debug_file"].clone()).unwrap();
    assert_eq!((file.file.as_str(), file.place), ("debug-file", Some(12.5)));
    assert_eq!((file.subtitle, file.claim), (Some(2), 2160));
    assert_eq!(file.plan.delivery.as_deref(), Some("original_http"));
    let probed: debug::Probed = serde_json::from_value(samples()["debug_probed"].clone()).unwrap();
    assert_eq!(probed.words, "av1 3840x2160");
    assert_eq!(probed.plan.delivery.as_deref(), Some("original_http"));
}

#[test]
fn some_switches_hold_for_the_next_film() {
    let mut settings: Settings =
        serde_json::from_value(samples()["debug_settings"].clone()).unwrap();
    let now = json!({ "overrides": { "stage_output": [1280, 720], "fast_seek": true } });
    settings.take_for_next_film(&serde_json::from_value(now).unwrap());
    assert_eq!(settings.overrides.stage_output, (1280, 720));
    assert!(settings.overrides.rav1g.is_empty());
    // The attempt's own tuning stays.
    assert_eq!(settings.overrides.fast_seek, None);
}
