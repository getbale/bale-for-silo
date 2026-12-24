//! Whose track preferences a pick is, what is kept of it, and whether a plan plays it.

use super::*;
use crate::models::{PlaybackSource, SelectedTracks, SubtitleDecision};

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

fn sub(
    language: Option<&str>,
    codec: Option<&str>,
    title: Option<&str>,
    external: bool,
    forced: bool,
    hi: bool,
    index: Option<i64>,
) -> VersionSubtitleTrack {
    VersionSubtitleTrack {
        language: language.map(str::to_owned),
        codec: codec.map(str::to_owned),
        title: title.map(str::to_owned),
        external: Some(external),
        forced: Some(forced),
        hearing_impaired: Some(hi),
        index,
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
    assert_eq!(player_owner_id(Some("video"), Some("show"), "v-1"), None);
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

#[test]
fn player_plays_and_write_for_embedded_and_external_subtitles() {
    let version = FileVersion {
        file_id: Some("42".to_owned()),
        subtitle_tracks: Some(vec![
            sub(
                Some("eng"),
                Some("subrip"),
                Some("English SDH"),
                false,
                false,
                false,
                Some(2),
            ),
            sub(
                Some("jpn"),
                Some("ass"),
                Some("Japanese"),
                true,
                false,
                false,
                None,
            ),
        ]),
        ..Default::default()
    };
    let title = PlayedTitle {
        owner_id: Some("show"),
        versions: &[version],
    };
    // Embedded subtitle: external count is 1, so embedded track 0 has combined index 1.
    let plan = PlaybackPlan {
        source: Some(PlaybackSource {
            media_file_id: Some("42".to_owned()),
            ..Default::default()
        }),
        selected_tracks: Some(SelectedTracks {
            audio: None,
            subtitle: Some(TrackIdentity {
                id: Some("file:42:subtitle:1".to_owned()),
                index: Some(1),
            }),
        }),
        subtitle: Some(SubtitleDecision {
            mode: None,
            embedded: None,
            inventory: Some(vec![Some(SubtitleInventoryItem {
                source: Some("embedded".to_owned()),
                stream_index: Some(2),
                combined_index: Some(1),
                track_id: Some("file:42:subtitle:1".to_owned()),
                language: Some("eng".to_owned()),
                codec: Some("subrip".to_owned()),
                ..Default::default()
            })]),
            ..Default::default()
        }),
        ..Default::default()
    };
    let pick = PlayerTrackPick {
        kind: PlayerTrackKind::Subtitle,
        index: 1,
        file_id: "42".to_owned(),
    };
    assert!(player_plays(&pick, &plan, Some("42")));
    let write = player_write_for(title, &plan, &pick, Some("42")).expect("write");
    assert_eq!(
        (write.owner_id.as_str(), write.kind),
        ("show", PlayerTrackKind::Subtitle)
    );
    let TrackChoice::Subtitle(subtitle) = write.body else {
        panic!("a subtitle pick wrote {:?}", write.body);
    };
    assert_eq!(subtitle.subtitle_track_index, Some(1));
    assert_eq!(subtitle.subtitle_language.as_deref(), Some("eng"));
    assert_eq!(subtitle.subtitle_mode.as_deref(), Some("always"));
    let sig = subtitle.track_signature.expect("sig");
    assert_eq!(sig.source.as_deref(), Some("embedded"));
    assert_eq!(sig.hearing_impaired, Some(true));
}

mod series_audio;
