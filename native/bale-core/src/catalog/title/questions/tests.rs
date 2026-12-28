//! That every question takes the title's own files. The rules' own tests are in their modules, and the comparison with
//! C# in tests/Bale.Core.Tests.

mod player_rows;

use std::sync::Arc;

use serde_json::{Value, json};

use crate::catalog::Page;
use crate::catalog::title::Title;
use crate::formatting::options::{SelectorKind, SelectorOption};
use crate::skip_markers::{MarkerKind, MarkerRange};

fn page(answer: &Value) -> Page {
    let title = Title::read(answer.to_string().as_bytes(), "https://s").unwrap();
    Page::Title(Arc::new(title))
}

fn ask(page: &Page, name: &str, input: Value) -> Value {
    let answer = page.call(name, input.to_string().as_bytes()).unwrap();
    serde_json::from_slice(&answer).unwrap()
}

/// A film with a 4K HDR file and a 1080p one.
fn film() -> Page {
    page(&json!({
        "content_id": "film", "type": "movie", "effective_subtitle_language": "fr",
        "versions": [
            { "file_id": "uhd", "resolution": "2160p", "codec_video": "hevc", "hdr": true,
              "video_tracks": [{ "codec": "hevc", "width": 3840, "height": 2160, "bit_depth": 10,
                  "pixel_format": "yuv420p10le", "color_transfer": "smpte2084", "color_primaries": "bt2020",
                  "color_space": "bt2020nc" }],
              "audio_tracks": [{ "language": "en", "codec": "truehd", "channels": 8, "title": "Theatrical" },
                  { "language": "fr", "codec": "ac3", "channels": 6 }],
              "subtitle_tracks": [{ "language": "en", "codec": "subrip", "index": 3 },
                  { "language": "fr", "codec": "subrip", "external": true }],
              "chapters": [{ "start_seconds": 0, "title": "Opening", "thumbnail_url": "/c/0.jpg" }, { "title": 7 }],
              "intro": { "start": 10, "end": 40.5 }, "credits": { "start": 90 }, "recap": null },
            { "file_id": "hd", "resolution": "1080p", "codec_video": "h264", "edition_key": "extended",
              "edition_raw": "Extended" },
        ],
    }))
}

#[test]
fn a_title_says_whether_it_has_a_file() {
    let has = |file: &str| ask(&film(), "file", json!(file));
    assert_eq!([has("hd"), has("gone")], [json!(true), json!(false)]);
}

#[test]
fn bale_cli_prints_a_line_per_file_and_track() {
    assert_eq!(
        ask(&film(), "files", Value::Null),
        json!([
            "  version file=uhd 4K · HDR · HEVC",
            "    video codec=hevc 3840x2160 bits=10 transfer=smpte2084 fps=",
            "    audio #0 codec=truehd lang=en layout= title=\"Theatrical\": English, Theatrical · TrueHD · 7.1",
            "    audio #1 codec=ac3 lang=fr layout= title=\"\": French, AC3 · 5.1",
            "    subtitle #0 codec=subrip lang=en external= forced=",
            "    subtitle #1 codec=subrip lang=fr external=True forced=",
            "  version file=hd 1080P · H.264",
            "    edition=extended group= kind= part=",
        ])
    );
    assert_eq!(ask(&page(&json!({})), "files", Value::Null), json!([]));
}

#[cfg(feature = "debug-probes")]
#[test]
fn a_file_is_decoded_by_the_claims_that_admit_it() {
    let film = film();
    let claim = json!({ "codec": "h264", "profiles": [], "bit_depths": [8], "max_width": null, "max_height": null,
        "max_frame_rate": null, "max_bitrate_kbps": null, "hardware": true });
    let decodes =
        |file: &str| ask(&film, "decodes", json!({ "file": file, "claims": [claim] })) == true;
    assert!(decodes("hd"));
    assert!(!decodes("uhd") && !decodes("gone"));
}

#[test]
fn a_marker_needs_both_ends() {
    let film = film();
    let Page::Title(film) = &film else {
        panic!("{film:?}");
    };
    let uhd = film.markers(Some("uhd"));
    assert_eq!(
        uhd.ranges(MarkerKind::Intro),
        [MarkerRange::new(10.0, 40.5)]
    );
    assert_eq!(uhd.count(MarkerKind::Credits), 0);
    for file in [Some("hd"), Some("gone"), None] {
        assert!(film.markers(file).is_empty(), "{file:?}");
    }
}

#[test]
fn the_running_players_rows_name_a_track_or_off() {
    let film = film();
    let Page::Title(film) = &film else {
        panic!("{film:?}");
    };
    let rows = |kind: SelectorKind, file: &str, audio: Option<i32>, subtitle: Option<i32>| {
        let rows = film.track_rows(kind, Some(file), (audio, subtitle), None);
        let row = |row: SelectorOption| {
            let index = row.track_index.unwrap();
            (index, row.title, row.detail, row.is_selected)
        };
        rows.into_iter().map(row).collect::<Vec<_>>()
    };
    let row = |index, title: &str, detail: &str, selected| {
        (index, title.to_owned(), detail.to_owned(), selected)
    };
    assert_eq!(
        rows(SelectorKind::Audio, "uhd", Some(1), Some(-1)),
        [
            row(0, "English", "Theatrical · TrueHD · 7.1", false),
            row(1, "French", "AC3 · 5.1", true)
        ]
    );
    // The title's own subtitle language comes first; the external track has the first index.
    assert_eq!(
        rows(SelectorKind::Subtitles, "uhd", Some(1), Some(1)),
        [
            row(-1, "Off", "No subtitles", false),
            row(0, "French", "SRT · External", false),
            row(1, "English", "SRT", true)
        ]
    );
    let off = [row(-1, "Off", "No subtitles", true)];
    assert_eq!(rows(SelectorKind::Subtitles, "hd", None, Some(-1)), off);
    // A file the title doesn't have: the rows of the one Auto takes.
    assert_eq!(rows(SelectorKind::Audio, "gone", None, Some(-1)).len(), 2);
}

#[test]
fn a_start_names_its_file_or_why_there_is_none() {
    let film = film();
    let decode = json!({ "codec": "hevc", "profiles": [], "bit_depths": [8, 10], "max_width": 3840, "max_height": 2160,
        "max_frame_rate": 60.0, "max_bitrate_kbps": null, "hardware": true });
    let device = json!({ "video_codecs": ["hevc"], "video_decode": [decode], "audio_decode_codecs": [], "containers": [],
        "display_hdr_evidence": "exact",
        "hdr": { "hdr10": false, "hdr10_plus": false, "hlg": false, "dolby_vision_profiles": [] },
        "original_http_supported": true, "original_dynamic_range_mapping_supported": true,
        "original_dolby_vision7_base_layer_supported": false, "av1_dynamic_range_mapping_supported": false,
        "software_dynamic_range_mapping_supported": false });
    let start = |page: &Page, file: Value, edition: Value| {
        let input = json!({ "file": file, "edition": edition, "match": null, "device": device });
        ask(page, "start", input)
    };
    // The display is SDR, so the HDR file is the client's to tone-map.
    let plays = |file: &str, tone_maps: bool| json!({ "file_id": file, "manages_dynamic_range": tone_maps, "refused": null });
    assert_eq!(start(&film, Value::Null, Value::Null), plays("uhd", true));
    assert_eq!(
        start(&film, Value::Null, json!("extended")),
        plays("hd", false)
    );
    assert_eq!(start(&film, json!("hd"), Value::Null), plays("hd", false));
    let refused =
        |why: &str| json!({ "file_id": null, "manages_dynamic_range": false, "refused": why });
    assert_eq!(
        start(&film, json!("gone"), Value::Null),
        refused("picked_file_gone")
    );
    let empty = page(&json!({ "content_id": "film", "type": "movie" }));
    assert_eq!(
        start(&empty, Value::Null, Value::Null),
        refused("nothing_playable")
    );
}

#[test]
fn a_title_opens_from_the_servers_answer_and_gives_itself() {
    let answer =
        json!({ "content_id": "film", "type": "movie", "title": "T", "poster_url": "/p.jpg" });
    let open = |options: &[u8]| Page::open("title", options, answer.to_string().as_bytes());
    let title = open(br#"{"server": "https://s"}"#).unwrap();
    let detail = ask(&title, "detail", Value::Null);
    assert_eq!(
        (&detail["content_id"], &detail["title"]),
        (&json!("film"), &json!("T"))
    );
    // What the choice of a file goes by stays here.
    for own in ["files", "last_file_id", "effective_subtitle_mode"] {
        assert!(detail.get(own).is_none(), "{own}");
    }
    assert!(open(b"{}").is_err());
}
