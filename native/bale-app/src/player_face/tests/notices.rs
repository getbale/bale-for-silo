//! What the viewer is told when another file plays than the one they picked.

use serde_json::json;

use super::visit::*;
use crate::player_face::facts::Facts;

const NOTICE: &str =
    "notice Playing 1080p — this console can't play the selected 4K version directly.";

/// The viewer picked the 4K file, and the server plays the other one.
fn visit() -> Visit {
    let version = |id: &str, height: i64| {
        json!({ "file_id": id, "resolution": format!("{height}p"), "codec_video": "hevc",
            "video_tracks": [{ "codec": "hevc", "height": height }] })
    };
    let mut film = film();
    film["versions"] = json!([version("41", 2160), version("42", 1080)]);
    let mut opened = opened(&film);
    opened.file = Some("41".to_owned());
    let mut visit = Visit::plays_with(opened, &[]);
    visit.wait(100);
    visit
}

#[test]
fn it_is_said_once_for_each_file() {
    let mut visit = visit();
    assert_eq!(visit.take_deeds(), [NOTICE]);
    visit.play_on(6.0);
    // A new plan with the same file: a seek, or a recovery.
    visit.take_plan(&plan());
    visit.play_on(1.0);
    assert!(visit.take_deeds().is_empty());
    let mut picked = plan();
    picked["source"]["media_file_id"] = json!("41");
    visit.take_plan(&picked);
    visit.play_on(1.0);
    assert!(visit.take_deeds().is_empty());
    visit.take_plan(&plan());
    visit.play_on(1.0);
    assert_eq!(visit.take_deeds(), [NOTICE]);
}

#[test]
fn it_waits_until_the_film_runs() {
    let mut visit = visit();
    visit.take();
    visit.start(2, &plan());
    visit.set(Facts::RUNNING, false);
    visit.wait(10_000);
    // The last attempt's goes.
    assert_eq!(visit.take_deeds(), ["no notice"]);
    visit.set(Facts::RUNNING, true);
    visit.set(Facts::IS_SHOWN, false);
    visit.wait(100);
    assert!(visit.take_deeds().is_empty());
    visit.set(Facts::IS_SHOWN, true);
    visit.wait(100);
    assert_eq!(visit.take_deeds(), [NOTICE]);
}

#[test]
fn it_goes_with_the_film() {
    let mut visit = visit();
    visit.take();
    visit.set(Facts::SUSPENDED, true);
    visit.wait(100);
    visit.wait(100);
    assert_eq!(visit.take_deeds(), ["no notice"]);
}

#[test]
fn auto_says_nothing() {
    let mut visit = Visit::plays(&film());
    visit.wait(100);
    assert!(visit.take_deeds().is_empty());
}
