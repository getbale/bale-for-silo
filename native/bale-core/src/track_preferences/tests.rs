//! Whose track preferences a pick is, what is kept of it, and whether a plan plays it.

use super::*;

fn audio(
    language: Option<&str>,
    codec: Option<&str>,
    channels: Option<i64>,
    layout: Option<&str>,
    title: Option<&str>,
    embedded_title: Option<&str>,
) -> AudioTrack {
    AudioTrack {
        language: language.map(str::to_owned),
        codec: codec.map(str::to_owned),
        channels,
        layout: layout.map(str::to_owned),
        title: title.map(str::to_owned),
        embedded_title: embedded_title.map(str::to_owned),
        ..Default::default()
    }
}

#[test]
fn owner_id_detail_vs_player() {
    // Detail falls back to content_id even for episodes without a series_id.
    assert_eq!(detail_owner_id(Some("show"), "ep-1"), "show");
    assert_eq!(detail_owner_id(Some("  "), "ep-1"), "ep-1");
    assert_eq!(detail_owner_id(None, "movie-7"), "movie-7");

    // Player requires episode with non-blank series_id, or movie with non-blank owner.
    assert_eq!(
        player_owner_id(Some("episode"), Some("show"), "ep-1").as_deref(),
        Some("show")
    );
    assert_eq!(player_owner_id(Some("episode"), Some(" "), "ep-1"), None);
    assert_eq!(
        player_owner_id(Some("movie"), None, "movie-7").as_deref(),
        Some("movie-7")
    );
    assert_eq!(player_owner_id(Some("movie"), None, "  "), None);
    // An extra names its series, but nothing is remembered for either.
    for other in ["video", "extra", "series"] {
        assert_eq!(player_owner_id(Some(other), Some("show"), "v-1"), None);
    }
}

#[test]
fn server_language_tag_handles_tags_und_and_english_names() {
    assert_eq!(server_language_tag(Some("eng")).as_deref(), Some("eng"));
    assert_eq!(server_language_tag(Some("pt-BR")).as_deref(), Some("pt-BR"));
    assert_eq!(
        server_language_tag(Some("zh_Hans")).as_deref(),
        Some("zh_Hans")
    );
    assert_eq!(server_language_tag(Some("UND")), None);
    assert_eq!(server_language_tag(Some("  ")), None);
    assert_eq!(server_language_tag(Some("English")).as_deref(), Some("en"));
    assert_eq!(server_language_tag(Some("japanese")).as_deref(), Some("ja"));
    assert_eq!(server_language_tag(Some("Klingon")), None);
}

#[test]
fn hearing_impaired_title_matches_tokens_and_phrases() {
    assert!(hearing_impaired_title("English SDH"));
    assert!(hearing_impaired_title("English [CC]"));
    assert!(hearing_impaired_title("Closed Caption"));
    assert!(hearing_impaired_title("Hearing-Impaired"));
    assert!(hearing_impaired_title("hearing impaired"));
    assert!(!hearing_impaired_title("Access"));
    assert!(!hearing_impaired_title("French"));
}

#[test]
fn resolve_audio_ordinal_signature_position_and_language_rank() {
    let main = audio(
        Some("eng"),
        Some("truehd"),
        Some(8),
        Some("7.1"),
        Some("English Atmos"),
        None,
    );
    let commentary_en = audio(
        Some("en"),
        Some("ac3"),
        Some(2),
        Some("stereo"),
        Some("Commentary"),
        None,
    );
    let commentary_eng = audio(
        Some("eng"),
        Some("ac3"),
        Some(2),
        Some("stereo"),
        Some("Commentary"),
        None,
    );
    let jpn = audio(
        Some("jpn"),
        Some("aac"),
        Some(2),
        Some("stereo"),
        None,
        Some("Stereo"),
    );

    let version = FileVersion {
        audio_tracks: Some(vec![main.clone(), commentary_en]),
        ..Default::default()
    };
    let mut choice = audio_choice(&version, 1).expect("audio choice");
    assert_eq!(
        resolve_audio_ordinal(&choice, &[commentary_eng, main.clone(), jpn.clone()]),
        Some(0)
    );
    assert_eq!(
        resolve_audio_ordinal(&choice, &[jpn.clone(), main.clone()]),
        Some(1)
    );
    choice.audio_track_index = Some(0);
    assert_eq!(
        resolve_audio_ordinal(&choice, &[jpn.clone(), main]),
        Some(1)
    );
    assert_eq!(resolve_audio_ordinal(&choice, &[jpn]), None);
}

mod played_tracks;
mod series_audio;
