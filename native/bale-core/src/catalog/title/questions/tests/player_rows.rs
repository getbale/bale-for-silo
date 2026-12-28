//! The running player's rows as C# made them, before they were Rust (tests/fixtures/player-track-rows.json): every language
//! with every title, and films of odd files.

use serde_json::{Value, json};

use crate::catalog::title::Title;
use crate::formatting::options::SelectorKind;

const RECORDED: &str = include_str!("../../../../../tests/fixtures/player-track-rows.json");

fn title(answer: &Value) -> Title {
    Title::read(answer.to_string().as_bytes(), "https://silo.example").unwrap()
}

/// The first file's rows, as they are recorded.
fn rows(title: &Title, kind: SelectorKind, playing: (Option<i32>, Option<i32>)) -> Value {
    let file = title.versions()[0].file_id.as_deref();
    let rows = title.track_rows(kind, file, playing, None).into_iter();
    rows.map(|row| {
        json!([
            row.title,
            row.detail,
            row.track_index,
            row.is_selected,
            row.is_enabled
        ])
    })
    .collect()
}

fn index(value: &Value) -> Option<i32> {
    value.as_i64().map(|index| i32::try_from(index).unwrap())
}

#[test]
fn every_language_and_title_pair_reads_as_it_did() {
    let recorded: Value = serde_json::from_str(RECORDED).unwrap();
    let titles = |name: &str| recorded[name].as_array().unwrap();
    for expected in recorded["languages"].as_array().unwrap() {
        let language = &expected["language"];
        let audio: Vec<_> = titles("audio_titles")
            .iter()
            .map(|title| json!({ "language": language, "title": title }))
            .collect();
        let subtitles: Vec<_> = titles("subtitle_titles")
            .iter()
            .map(|title| {
                let forced = title
                    .as_str()
                    .is_some_and(|title| title.encode_utf16().count() % 2 == 0);
                json!({ "language": language, "title": title, "codec": "subrip", "forced": forced })
            })
            .collect();
        let film = title(
            &json!({ "content_id": "item", "type": "movie", "title": "t",
            "versions": [{ "file_id": "f", "audio_tracks": audio, "subtitle_tracks": subtitles }] }),
        );

        let audio_rows = expected["audio"].as_array().unwrap().iter().enumerate();
        for picked in 0..i32::try_from(titles("subtitle_titles").len()).unwrap() {
            let expected_audio: Value = audio_rows
                .clone()
                .map(|(place, row)| {
                    let place = i32::try_from(place).unwrap();
                    json!([row[0], row[1], place, place == picked, true])
                })
                .collect();
            let expected_subtitles: Value = expected["subtitles"]
                .as_array()
                .unwrap()
                .iter()
                .map(|row| json!([row[0], row[1], row[2], index(&row[2]) == Some(picked), true]))
                .collect();
            let playing = (Some(picked), Some(picked));
            assert_eq!(
                rows(&film, SelectorKind::Audio, playing),
                expected_audio,
                "{language}"
            );
            assert_eq!(
                rows(&film, SelectorKind::Subtitles, playing),
                expected_subtitles,
                "{language}"
            );
        }
    }
}

#[test]
fn odd_files_have_the_rows_they_had() {
    let recorded: Value = serde_json::from_str(RECORDED).unwrap();
    let films = recorded["films"].as_array().unwrap();
    assert!(films.len() == 200);
    for expected in films {
        let film = title(&expected["film"]);
        let playing = (index(&expected["audio"]), index(&expected["subtitle"]));
        let name = &expected["film"]["versions"][0]["file_id"];
        assert_eq!(
            rows(&film, SelectorKind::Audio, playing),
            expected["audio_rows"],
            "{name}"
        );
        assert_eq!(
            rows(&film, SelectorKind::Subtitles, playing),
            expected["subtitle_rows"],
            "{name}"
        );
    }
}
