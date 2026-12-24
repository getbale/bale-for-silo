//! A viewer's audio choice for a movie or a series, and finding it again among another file's tracks
//! (SeriesAudioChoiceTest.kt).

use serde_json::{Value, json};

use super::*;
use crate::formatting::test_files::file;

/// What picking the track at `ordinal` keeps.
fn choice(tracks: &[Value], ordinal: i32) -> AudioPreferenceUpdate {
    let file = file(json!({ "audio_tracks": tracks }));
    audio_choice(&file, ordinal).unwrap()
}

fn resolve(choice: &AudioPreferenceUpdate, among: &[Value]) -> Option<i32> {
    let file = file(json!({ "audio_tracks": among }));
    resolve_audio_ordinal(choice, &file.audio_tracks.unwrap())
}

fn main_mix() -> Value {
    json!({ "language": "eng", "codec": "truehd", "channels": 8, "layout": "7.1", "title": "English Atmos" })
}

fn commentary() -> Value {
    json!({ "language": "eng", "codec": "ac3", "channels": 2, "layout": "stereo", "title": "Commentary" })
}

fn japanese() -> Value {
    json!({ "language": "jpn", "codec": "aac", "channels": 2, "layout": "stereo", "embedded_title": "Stereo" })
}

fn portuguese(language: &str) -> Value {
    json!({ "language": language, "codec": "aac", "channels": 2, "title": "Portuguese" })
}

/// `track` with another value for one of its fields.
fn with(mut track: Value, name: &str, value: impl Into<Value>) -> Value {
    track[name] = value.into();
    track
}

#[test]
fn audio_choice_omits_an_empty_signature_and_rejects_unknown_server_language() {
    let empty = choice(&[json!({ "channels": 0, "default": true })], 0);
    let only_its_place = AudioPreferenceUpdate {
        audio_track_index: Some(0),
        ..Default::default()
    };
    assert_eq!(empty, only_its_place);
    let unknown = choice(&[json!({ "language": "und", "title": "Commentary" })], 0);
    assert_eq!(unknown.audio_language, None);
    let signature = unknown.track_signature.unwrap();
    assert_eq!(signature.title.as_deref(), Some("Commentary"));
    let legacy = choice(&[json!({ "language": "English" })], 0);
    assert_eq!(legacy.audio_language.as_deref(), Some("en"));
    let signature = legacy.track_signature.unwrap();
    assert_eq!(signature.language.as_deref(), Some("English"));
}

#[test]
fn a_choice_moves_to_its_language_on_another_version_instead_of_reusing_its_position() {
    let choice = choice(&[main_mix(), japanese()], 0);
    let english = json!({ "language": "en", "codec": "aac", "channels": 2 });
    assert_eq!(resolve(&choice, &[japanese(), english]), Some(1));
}

#[test]
fn an_untagged_pick_is_found_by_signature_only_among_untagged_tracks() {
    let untagged = |language| json!({ "language": language, "codec": "aac", "channels": 2, "layout": "stereo", "title": "Commentary" });
    let choice = choice(&[main_mix(), untagged(Some("und"))], 1);
    assert_eq!(choice.audio_language, None);
    let mix = json!({ "codec": "aac", "channels": 2, "layout": "stereo", "title": "Stereo Mix" });
    assert_eq!(resolve(&choice, &[mix, untagged(None)]), Some(1));
    assert_eq!(resolve(&choice, &[untagged(Some("eng"))]), None);
    let says_nothing = AudioPreferenceUpdate {
        track_signature: Some(AudioTrackSignature::default()),
        ..Default::default()
    };
    assert_eq!(resolve(&says_nothing, &[json!({})]), None);
}

#[test]
fn exact_regional_tag_then_bare_language_then_other_variant_break_signature_and_language_ties() {
    let (brazil, portugal) = (|| portuguese("pt-BR"), || portuguese("pt-PT"));
    let bare = || portuguese("por");
    let mut choice = choice(&[brazil()], 0);
    assert_eq!(resolve(&choice, &[portugal(), brazil()]), Some(1));
    choice.track_signature = None;
    choice.audio_track_index = Some(9);
    assert_eq!(resolve(&choice, &[portugal(), bare()]), Some(1));
    assert_eq!(resolve(&choice, &[bare(), brazil()]), Some(1));
    assert_eq!(resolve(&choice, &[portugal()]), Some(0));
    choice.audio_track_index = Some(0);
    assert_eq!(resolve(&choice, &[portugal(), brazil()]), Some(0));
}

#[test]
fn unknown_codecs_are_excluded_unless_no_track_can_be_decoded() {
    let choice = choice(&[portuguese("pt-BR")], 0);
    let brazil = |codec: Option<&str>| with(portuguese("pt-BR"), "codec", codec);
    let portugal = || portuguese("pt-PT");
    assert_eq!(
        resolve(&choice, &[brazil(Some("unknown")), portugal()]),
        Some(1)
    );
    assert_eq!(resolve(&choice, &[brazil(Some("unknown"))]), Some(0));
    assert_eq!(resolve(&choice, &[brazil(None), portugal()]), Some(1));
}

#[test]
fn signature_requires_all_non_language_fields_to_match() {
    let mut choice = choice(&[commentary()], 0);
    // No language to fall back on: this is about an exact untagged signature.
    choice.audio_language = None;
    choice.track_signature.as_mut().unwrap().language = None;
    let untagged = || with(commentary(), "language", None::<&str>);
    assert_eq!(resolve(&choice, &[untagged()]), Some(0));
    for (field, other) in [
        ("title", json!("Main")),
        ("embedded_title", json!("Other")),
        ("codec", json!("aac")),
        ("layout", json!("5.1")),
        ("channels", json!(6)),
    ] {
        let changed = with(untagged(), field, other);
        assert_eq!(resolve(&choice, &[changed]), None, "{field}");
    }
}

#[test]
fn signature_text_ignores_case_and_whitespace_but_default_is_not_part_of_the_match() {
    let choice = choice(&[main_mix(), commentary()], 1);
    let track = with(commentary(), "title", "  COMMENTARY  ");
    let track = with(with(track, "codec", " AC3 "), "default", true);
    assert_eq!(resolve(&choice, &[track, main_mix()]), Some(0));
    assert_eq!(resolve(&choice, &[]), None);
}
