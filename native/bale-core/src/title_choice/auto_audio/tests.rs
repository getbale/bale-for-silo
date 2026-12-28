//! TrackSelectionPresetsFfmpegTest.kt's automatic audio cases, plus channel and ranking boundaries.

use serde_json::{Value, json};

use super::super::tests::title;
use super::*;

/// Codecs the console decodes, without a receiver.
fn decodes(codecs: &[&str]) -> Value {
    json!({ "decode_codecs": codecs, "passthrough": null })
}

/// A receiver behind a console that decodes `codecs`.
fn receiver(codecs: &[&str], passthrough: &[&str], max_channels: i64) -> Value {
    json!({ "decode_codecs": codecs,
        "passthrough": { "codecs": passthrough, "max_channels": max_channels, "entries": null } })
}

fn dolby() -> Value {
    decodes(&["aac", "ac3", "eac3", "pcm"])
}

fn track(language: &str, codec: &str, channels: i64) -> Value {
    json!({ "language": language, "codec": codec, "channels": channels })
}

/// `track` with one more field.
fn with(mut track: Value, name: &str, value: impl Into<Value>) -> Value {
    track[name] = value.into();
    track
}

fn select(
    tracks: &[Value],
    preferred: impl Into<Option<&'static str>>,
    console: &Value,
) -> Option<usize> {
    let title = title(
        "m",
        "movie",
        json!([{ "file_id": "f", "audio_tracks": tracks }]),
    );
    let tracks = title.versions()[0].audio_tracks.as_deref().unwrap();
    let console = AudioCapabilities::deserialize(console).unwrap();
    best_ordinal(tracks, preferred.into(), &console)
}

#[test]
fn preferred_language_falls_from_unsupported_true_hd_to_eac3() {
    let english = with(track("en", "aac", 2), "default", true);
    let tracks = [track("ja", "truehd", 8), track("jpn", "eac3", 6), english];
    assert_eq!(select(&tracks, "ja", &dolby()), Some(1));
}

#[test]
fn english_is_the_fallback_even_when_another_language_is_default() {
    let german = with(track("de", "aac", 2), "default", true);
    let tracks = [german, track("eng", "eac3", 6)];
    for preferred in [Some("fr"), None, Some(" "), Some("eng")] {
        assert_eq!(select(&tracks, preferred, &dolby()), Some(1));
    }
}

#[test]
fn adaptable_preferred_language_beats_directly_compatible_english() {
    let french = with(track("fr", "truehd", 8), "title", "Main");
    let tracks = [french, with(track("en", "aac", 2), "default", true)];
    assert_eq!(select(&tracks, "fr", &dolby()), Some(0));
}

#[test]
fn adaptable_preferred_main_mix_beats_compatible_commentary() {
    let main = with(track("fr", "truehd", 8), "title", "Main");
    let commentary = with(track("fra", "aac", 2), "title", "Director Commentary");
    assert_eq!(select(&[main, commentary], "fr", &dolby()), Some(0));
}

#[test]
fn true_hd_seven_point_one_wins_when_output_supports_it() {
    let tracks = [track("en", "eac3", 6), track("en", "truehd", 8)];
    let console = receiver(&["aac", "ac3", "eac3", "pcm"], &["truehd", "eac3"], 8);
    assert_eq!(select(&tracks, "en", &console), Some(1));
}

#[test]
fn quality_does_not_promote_commentary_over_main_mix() {
    for title in [
        "Director Commentary",
        "Audio description",
        "Descriptive audio",
        "Isolated Score",
    ] {
        let spoken = with(track("en", "truehd", 8), "title", title);
        let tracks = [spoken, with(track("en", "eac3", 6), "title", "Main")];
        assert_eq!(
            select(&tracks, "en", &decodes(&["truehd", "eac3"])),
            Some(1)
        );
        assert_eq!(select(&tracks[..1], "en", &decodes(&["truehd"])), Some(0));
    }
}

#[test]
fn no_preferred_or_english_track_uses_compatible_default_before_quality() {
    let (japanese, german) = (track("ja", "eac3", 6), track("de", "aac", 2));
    let (italian, default) = (track("it", "truehd", 8), |track| {
        with(track, "default", true)
    });
    let tracks = [japanese.clone(), default(german.clone()), italian.clone()];
    assert_eq!(select(&tracks, "fr", &dolby()), Some(1));
    let tracks = [japanese.clone(), german.clone(), italian.clone()];
    assert_eq!(select(&tracks, "fr", &dolby()), Some(0));
    let tracks = [japanese, default(german), default(italian)];
    let console = receiver(&[], &["truehd"], 8);
    assert_eq!(select(&tracks, "fr", &console), Some(2));
}

#[test]
fn no_compatible_track_still_chooses_an_adaptable_source_and_honors_default_outside_language_tiers()
{
    let (japanese, german) = (track("ja", "truehd", 8), track("de", "dts_hd", 6));
    let tracks = [japanese.clone(), with(german.clone(), "default", true)];
    assert_eq!(select(&tracks, "fr", &decodes(&[])), Some(1));
    let tracks = [japanese, german];
    assert_eq!(select(&tracks, "fr", &decodes(&[])), Some(0));
    assert_eq!(select(&tracks, "de", &decodes(&[])), Some(1));
}

#[test]
fn ties_use_channels_then_bitrate_then_default_then_earlier_catalog_ordinal() {
    let ac3 = |channels, bitrate: Option<i64>, default: bool| {
        with(
            with(track("en", "ac3", channels), "bitrate", bitrate),
            "default",
            default,
        )
    };
    let select = |tracks: [Value; 2]| select(&tracks, "en", &dolby());
    assert_eq!(select([ac3(2, None, true), ac3(6, None, false)]), Some(1));
    let better = || ac3(6, Some(640_000), false);
    assert_eq!(select([ac3(6, None, true), better()]), Some(1));
    assert_eq!(select([ac3(6, Some(640_000), true), better()]), Some(0));
    assert_eq!(select([better(), ac3(6, Some(640_000), true)]), Some(1));
    assert_eq!(select([better(), better()]), Some(0));
}

#[test]
fn codec_quality_ranks_and_aliases_match_the_official_order() {
    for (higher, lower) in [
        ("truehd", "eac3_joc"),
        ("audio/eac3-joc", "eac3"),
        ("ec-3", "dts_hd"),
        ("DTS-MA", "flac"),
        ("flac", "ac4"),
        ("ac4", "dts"),
        ("audio/vnd.dts", "ac3"),
        ("ac-3", "mp4a.40.2"),
        ("audio/mp4a-latm", "opus"),
        ("opus", "vorbis"),
        ("vorbis", "mp3"),
        ("mpeg", "pcm_s16le"),
        ("raw", "unknown"),
    ] {
        let lowest = with(track("en", lower, 8), "default", true);
        let tracks = [lowest, track("en", higher, 2)];
        let best = select(&tracks, "en", &decodes(&[higher, lower]));
        assert_eq!(best, Some(1), "{higher} over {lower}");
    }
}

#[test]
fn aggregate_passthrough_limits_only_apply_without_exact_entries() {
    let console = receiver(&["aac", "ac3", "eac3", "pcm"], &["truehd"], 7);
    for (channels, expected) in [(2, 0), (6, 0), (7, 0), (8, 1), (0, 0)] {
        let tracks = [track("en", "truehd", channels), track("en", "eac3", 6)];
        let best = select(&tracks, "en", &console);
        assert_eq!(best, Some(expected), "{channels} channels");
    }
}

#[test]
fn exact_entries_refuse_unlisted_probed_counts_and_use_their_own_maximum() {
    // The sink's eight-channel TrueHD must not vouch for EAC3 above its own six-channel limit.
    let console = json!({ "decode_codecs": ["aac"], "passthrough": { "codecs": ["eac3", "truehd"], "max_channels": 8,
        "entries": [{ "codec": "eac3", "channel_counts": [6] }, { "codec": "truehd", "channel_counts": [2, 6, 8] }] } });
    for (channels, expected) in [(2, 1), (6, 0), (7, 1), (8, 1), (5, 0), (0, 0)] {
        let tracks = [track("en", "eac3", channels), track("en", "aac", 2)];
        let best = select(&tracks, "en", &console);
        assert_eq!(best, Some(expected), "{channels} channels");
    }
}

#[test]
fn passthrough_can_use_a_compatible_base_codec() {
    for (codec, base) in [("eac3_joc", "eac3"), ("dts_hd", "dts")] {
        let tracks = [track("en", "aac", 2), track("en", codec, 6)];
        assert_eq!(
            select(&tracks, "en", &receiver(&["aac"], &[base], 6)),
            Some(1)
        );
        assert_eq!(
            select(&tracks, "en", &receiver(&["aac"], &[base], 2)),
            Some(0)
        );
        assert_eq!(select(&tracks, "en", &receiver(&["aac"], &[], 8)), Some(0));
    }
}

#[test]
fn aac_is_always_reachable_and_decoder_support_does_not_require_passthrough() {
    let tracks = [track("en", "ac3", 6), track("en", "aac", 2)];
    assert_eq!(select(&tracks, "en", &decodes(&[])), Some(1));
    assert_eq!(select(&tracks, "en", &decodes(&["ac3"])), Some(0));
}

#[test]
fn a_file_without_tracks_has_no_answer() {
    assert_eq!(select(&[], "en", &dolby()), None);
}

/// The console decodes lossless audio itself, so a smaller track that it also plays never takes its place.
#[test]
fn the_consoles_own_decoders_keep_the_best_track() {
    let console = serde_json::to_value(crate::evidence::baseline()).unwrap();
    let console = decodes_all(&console["audio_decode_codecs"]);
    for (codec, channels) in [
        ("aac", 2),
        ("ac3", 6),
        ("eac3", 8),
        ("pcm_s16le", 2),
        ("pcm_s24le", 6),
        ("pcm_f32le", 8),
    ] {
        let tracks = [track("en", "truehd", 8), track("en", codec, channels)];
        assert_eq!(select(&tracks, "en", &console), Some(0), "{codec}");
    }
    let spanish = [
        track("spa", "truehd", 8),
        track("es", "dts_hd", 8),
        track("es", "dts", 6),
        track("es", "ac3", 6),
    ];
    assert_eq!(select(&spanish, "es", &console), Some(0));
}

fn decodes_all(codecs: &Value) -> Value {
    json!({ "decode_codecs": codecs, "passthrough": null })
}

#[test]
fn bale_decodes_what_it_claims_and_passes_nothing_on() {
    let bale = AudioCapabilities::of_bale();
    let decodes = |codec: &str| bale.decode_codecs.iter().any(|known| known == codec);
    assert!(decodes("aac") && decodes("eac3") && decodes("truehd"));
    assert_eq!(bale.passthrough, None);
}
