//! The rules of the choice, under the names their C# tests had (TvTrackSelectionPersistenceTest.kt,
//! DetailVersionSelectionTests.swift, DetailResume.kt).

use serde_json::{Value, json};

use super::*;

pub(super) fn title(id: &str, kind: &str, versions: Value) -> Title {
    titled(id, kind, versions, json!({}))
}

/// A title with these fields of the server's too.
fn titled(id: &str, kind: &str, versions: Value, fields: Value) -> Title {
    let mut answer =
        json!({ "content_id": id, "type": kind, "title": "Title", "versions": versions });
    let answer_fields = answer.as_object_mut().unwrap();
    answer_fields.extend(fields.as_object().unwrap().clone());
    Title::read(answer.to_string().as_bytes(), "https://server.example").unwrap()
}

fn episode(id: &str, versions: Value) -> Title {
    titled(id, "episode", versions, json!({ "series_id": "show" }))
}

/// A file whose second track is the one the server plays.
fn file(id: &str) -> Value {
    json!({ "file_id": id, "effective_audio_track_index": 1, "audio_tracks": [english(), japanese()] })
}

fn english() -> Value {
    json!({ "language": "eng", "codec": "aac", "channels": 2, "title": "Main", "default": true })
}

fn japanese() -> Value {
    json!({ "language": "jpn", "codec": "ac3", "layout": "5.1", "title": "Director Commentary" })
}

/// The same file with its tracks the other way round.
fn turned(id: &str, effective: Value) -> Value {
    json!({ "file_id": id, "effective_audio_track_index": effective, "audio_tracks": [japanese(), english()] })
}

/// A viewer whose audio language and subtitle settings are known, on a console that decodes these codecs.
fn viewer(language: Value, subtitles: Value, codecs: &[&str]) -> Viewer {
    let audio = json!({ "decode_codecs": codecs, "passthrough": null });
    let auto = json!({ "audio_language": language, "subtitles": subtitles, "audio": audio });
    serde_json::from_value(json!({ "match": null, "auto": auto })).unwrap()
}

fn subtitles(language: &str, mode: &str) -> Value {
    json!({ "preferred_language": language, "mode": mode, "show_forced": false, "audio_language": null,
        "track_signature": null })
}

fn audio(track: impl Into<Option<i32>>) -> Pick {
    Pick::Audio {
        track: track.into(),
    }
}

fn subtitle(track: impl Into<Option<i32>>) -> Pick {
    Pick::Subtitles {
        track: track.into(),
    }
}

fn version(file: Option<&str>) -> Pick {
    Pick::Version {
        file: file.map(str::to_owned),
    }
}

fn edition(edition: &str) -> Pick {
    Pick::Edition {
        edition: Some(edition.to_owned()),
    }
}

impl TitleChoice {
    /// The picks that hold: "file x, edition y, audio 1, subtitles -1", "" for none.
    fn picks_of(&mut self, title: &Title) -> String {
        let picks = self.of(title).picks;
        let parts = [
            picks.file_id.map(|id| format!("file {id}")),
            picks.edition_id.map(|id| format!("edition {id:?}")),
            picks.audio_index.map(|index| format!("audio {index}")),
            picks
                .subtitle_index
                .map(|index| format!("subtitles {index}")),
        ];
        parts.into_iter().flatten().collect::<Vec<_>>().join(", ")
    }

    fn audio_of(&mut self, title: &Title) -> String {
        self.of(title).summary().unwrap().audio
    }

    fn subtitles_of(&mut self, title: &Title) -> String {
        self.of(title).summary().unwrap().subtitles
    }

    fn starts_with(&mut self, title: &Title) -> Value {
        serde_json::to_value(self.of(title).launch()).unwrap()
    }

    /// The checked rows of a selector.
    fn checked(&mut self, title: &Title, kind: SelectorKind) -> Vec<String> {
        let menu = serde_json::to_value(self.of(title).menu(kind).unwrap()).unwrap();
        let rows = menu.as_array().unwrap().iter();
        let checked = rows.filter(|row| row["is_selected"] == true);
        checked
            .map(|row| row["title"].as_str().unwrap().to_owned())
            .collect()
    }
}

fn write(picked: Picked) -> Value {
    match picked {
        Picked::Track(Some(write)) => serde_json::to_value(write).unwrap(),
        other => panic!("{other:?} writes nothing"),
    }
}

mod launch;
mod picks;
mod saved;
mod values;
