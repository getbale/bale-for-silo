//! The subtitle Auto takes (AutoSubtitleResolverTest.kt, TvPlaybackFormattingTest.kt) and the pick that a Version change
//! carries over (DetailVersionSelectionTests.swift, Apple 417508d9), partly under the names the checks had in C#.

use serde_json::{Value, json};

use super::*;
use crate::formatting::test_files::file;

fn text(value: &str) -> Option<String> {
    Some(value.to_owned())
}

/// A viewer who wants subtitles in this language.
fn wants(language: &str, mode: &str) -> AutoContext {
    AutoContext {
        preferred_language: text(language),
        mode: text(mode),
        ..Default::default()
    }
}

fn hears(language: &str, context: AutoContext) -> AutoContext {
    AutoContext {
        audio_language: text(language),
        ..context
    }
}

fn forced_too(context: AutoContext) -> AutoContext {
    AutoContext {
        show_forced: true,
        ..context
    }
}

fn auto(tracks: Value, context: &AutoContext) -> Option<usize> {
    let file = file(json!({ "subtitle_tracks": tracks }));
    auto_subtitle_ordinal(&file.subtitle_tracks.unwrap(), context)
}

#[test]
fn modes_choose_between_full_forced_and_none() {
    let auto = |context: AutoContext| {
        let tracks = json!([{ "language": "en", "codec": "pgs", "external": true },
            { "language": "eng", "codec": "srt", "forced": true }, { "language": "en", "codec": "srt" },
            { "language": "en" }]);
        self::auto(tracks, &context)
    };
    let always = AutoContext {
        mode: text("always"),
        ..Default::default()
    };
    let english = AutoContext {
        preferred_language: text("en"),
        ..Default::default()
    };
    assert_eq!(auto(english.clone()), Some(2));
    assert_eq!(auto(hears("eng", english.clone())), None);
    assert_eq!(auto(forced_too(hears("en", english))), Some(1));
    let off = AutoContext {
        mode: text(" OFF "),
        ..Default::default()
    };
    assert_eq!(auto(forced_too(hears("en", off))), Some(1));
    assert_eq!(auto(always), Some(2));
    assert_eq!(auto(wants(" ", "always")), None);
    // No French track: a forced one of any language.
    assert_eq!(auto(forced_too(wants("fr", "auto"))), Some(1));
}

#[test]
fn subtitle_auto_preview_uses_official_language_mode_and_forced_rules() {
    let auto = |context: AutoContext| {
        // Embedded tracks need a codec: one without is unplayable and never picked (Android 461240c6d).
        let tracks = json!([{ "language": "eng", "codec": "srt", "forced": true },
            { "language": "fre", "codec": "srt" }, { "language": "eng", "codec": "srt" }]);
        self::auto(tracks, &context)
    };
    let nobody = |mode| AutoContext {
        preferred_language: None,
        ..wants("", mode)
    };
    let (forced, french, english) = (Some(0), Some(1), Some(2));
    assert_eq!(auto(hears("eng", wants("fr", "auto"))), french);
    assert_eq!(auto(hears("eng", wants("en", "auto"))), None);
    assert_eq!(auto(forced_too(hears("eng", wants("en", "auto")))), forced);
    assert_eq!(auto(hears("jpn", wants("en", "off"))), None);
    assert_eq!(auto(hears("jpn", wants("", "auto"))), None);
    assert_eq!(auto(hears("jpn", nobody("auto"))), None);
    assert_eq!(auto(hears("jpn", nobody("always"))), french);
    assert_eq!(
        auto(forced_too(hears("eng", wants("en", "always")))),
        english
    );
    assert_eq!(auto(forced_too(hears("eng", wants("fr", "off")))), forced);
}

#[test]
fn subtitle_auto_prefers_readable_full_dialogue_over_burn_in_and_sdh() {
    let english = hears("jpn", wants("en", "auto"));
    for worse in [
        json!({ "language": "eng", "codec": "dvb_subtitle" }),
        json!({ "language": "eng", "codec": "vobsub" }),
        json!({ "language": "eng", "codec": "srt", "title": "English SDH" }),
    ] {
        let tracks = json!([worse, { "language": "eng", "codec": "subrip" }]);
        assert_eq!(auto(tracks, &english), Some(1), "{worse}");
    }
}

#[test]
fn subtitle_auto_compares_all_iso_aliases_and_regional_tags() {
    for (catalog, preferred) in [("ces", "cs-CZ"), ("gre", "el"), ("cym", "cy")] {
        let tracks = json!([{ "language": catalog, "codec": "srt" }]);
        let picked = auto(tracks, &wants(preferred, "always"));
        assert_eq!(picked, Some(0), "{catalog}");
    }
}

/// AutoSubtitleResolverTest.kt theWantedVariantWinsWithinItsTrackClass and theRememberedVariantWinsOverItsSibling.
#[test]
fn the_wanted_regional_variant_wins_among_tracks_of_its_kind() {
    let portuguese = |first: Value| json!([first, { "language": "por-BR", "codec": "srt" }]);
    let brazilian = wants("pt-BR", "always");
    let other = json!({ "language": "pt-PT", "codec": "srt" });
    assert_eq!(auto(portuguese(other.clone()), &brazilian), Some(1));
    assert_eq!(
        auto(portuguese(other.clone()), &wants("pt-PT", "always")),
        Some(0)
    );
    // Any variant beats none, and without a region the first track wins, as before.
    assert_eq!(auto(json!([other]), &brazilian), Some(0));
    assert_eq!(auto(portuguese(other), &wants("pt", "always")), Some(0));
    // A plain track of another variant still beats the wanted one with SDH, but not one beside the film.
    let sdh = json!([{ "language": "pt-BR", "codec": "srt", "title": "SDH" }, { "language": "pt-PT", "codec": "srt" }]);
    assert_eq!(auto(sdh, &brazilian), Some(1));
    let sidecar = json!([{ "language": "pt-PT", "codec": "srt" },
        { "language": "pt-BR", "codec": "srt", "external": true }]);
    assert_eq!(auto(sidecar, &brazilian), Some(1));
    // A Chinese region is the script it writes.
    let chinese =
        json!([{ "language": "zh-CN", "codec": "srt" }, { "language": "zh-TW", "codec": "srt" }]);
    assert_eq!(auto(chinese.clone(), &wants("zh-Hant", "always")), Some(1));
    assert_eq!(auto(chinese, &wants("zh-Hans", "always")), Some(0));
    // Forced tracks too, for the wanted language and for the one that is heard.
    let forced = json!([{ "language": "pt-PT", "codec": "srt", "forced": true },
        { "language": "pt-BR", "codec": "srt", "forced": true }]);
    let hearing = forced_too(hears("pt-BR", wants("pt-BR", "auto")));
    assert_eq!(auto(forced.clone(), &hearing), Some(1));
    assert_eq!(
        auto(forced, &forced_too(hears("pt-BR", wants("en", "off")))),
        Some(1)
    );
}

#[test]
fn a_remembered_subtitle_keeps_its_regional_variant() {
    let remembered = |language| AutoContext {
        track_signature: Some(SubtitleTrackSignature {
            source: text("embedded"),
            language: text(language),
            codec: text("srt"),
            ..Default::default()
        }),
        ..wants("en", "auto")
    };
    let tracks =
        json!([{ "language": "pt-PT", "codec": "srt" }, { "language": "pt-BR", "codec": "srt" }]);
    assert_eq!(auto(tracks.clone(), &remembered("pt-BR")), Some(1));
    assert_eq!(auto(tracks.clone(), &remembered("pt-PT")), Some(0));
    assert_eq!(auto(tracks, &remembered("pt")), Some(0));
}

#[test]
fn a_remembered_choice_wins_but_never_an_unplayable_track() {
    let remembering = |mode: Option<&str>, signature| AutoContext {
        mode: mode.map(str::to_owned),
        track_signature: Some(signature),
        ..Default::default()
    };
    let signature = SubtitleTrackSignature {
        source: text("embedded"),
        language: text("fr"),
        codec: text(""),
        label: text(""),
        ..Default::default()
    };
    let only = json!([{ "language": "fr" }]);
    assert_eq!(auto(only, &remembering(Some("always"), signature)), None);
    let signature = SubtitleTrackSignature {
        source: text("external"),
        language: text("fre"),
        codec: text("SRT"),
        ..Default::default()
    };
    let tracks = json!([{ "language": "en", "codec": "srt" },
        { "language": "fr", "codec": "srt", "external": true }]);
    assert_eq!(auto(tracks, &remembering(None, signature)), Some(1));
}

#[test]
fn subtitle_auto_uses_exact_series_signature_before_language_rules() {
    let signature = SubtitleTrackSignature {
        source: text("embedded"),
        language: text("en"),
        codec: text("srt"),
        label: text("English SDH"),
        hearing_impaired: Some(true),
        ..Default::default()
    };
    let auto = |mode| {
        let tracks = json!([{ "language": "eng", "codec": "srt" },
            { "language": "eng", "codec": "srt", "title": "English SDH" }]);
        let context = AutoContext {
            track_signature: Some(signature.clone()),
            ..wants("fr", mode)
        };
        self::auto(tracks, &context)
    };
    assert_eq!(auto("auto"), Some(1));
    assert_eq!(auto("off"), None);
}

#[test]
fn commentary_loses_to_sdh_but_still_wins_when_it_is_the_only_language_match() {
    let tracks = json!([
        { "language": "eng", "codec": "pgs", "title": "SDH" },
        { "language": "eng", "codec": "pgs", "title": "COMMENTARY with the director" },
        { "language": "fre", "codec": "pgs", "title": "Commentaire" }
    ]);
    let english = wants("en", "always");
    assert_eq!(auto(tracks.clone(), &english), Some(0));
    let without_sdh = json!(tracks.as_array().unwrap()[1..]);
    assert_eq!(auto(without_sdh, &english), Some(0));
}

#[test]
fn remembered_subtitle_role_outweighs_other_traits() {
    let auto = |label| {
        let tracks = json!([
            { "language": "eng", "codec": "pgs", "title": "SDH", "hearing_impaired": true },
            { "language": "eng", "codec": "pgs", "title": "Commentary with the director" }
        ]);
        let signature = SubtitleTrackSignature {
            source: text("embedded"),
            language: text("en"),
            codec: text("pgs"),
            label: text(label),
            ..Default::default()
        };
        let context = AutoContext {
            track_signature: Some(signature),
            ..wants("en", "always")
        };
        self::auto(tracks, &context)
    };
    assert_eq!(auto("English"), Some(0));
    assert_eq!(auto("Director commentary"), Some(1));
}

#[test]
fn bare_comment_in_a_sidecar_title_is_dialogue() {
    let tracks = json!([
        { "language": "fre", "codec": "srt", "title": "Comment faire.fr", "external": true },
        { "language": "fre", "codec": "srt", "title": "Forced", "forced": true },
        { "language": "fre", "codec": "srt", "embedded_title": "Commentaire" }
    ]);
    assert_eq!(auto(tracks, &wants("fr", "always")), Some(0));
}

fn moved(index: i32, previous: &FileVersion, next: &FileVersion) -> Option<i32> {
    subtitle_index_after_version_pick(index, Some(previous), Some(next))
}

fn carry(index: i32, previous: Value, next: Value) -> Option<i32> {
    let file = |id: &str, tracks: Value| file(json!({ "file_id": id, "subtitle_tracks": tracks }));
    moved(index, &file("a", previous), &file("b", next))
}

/// Every track is embedded, so its combined index is its position.
fn subrip(language: &str, title: Option<&str>) -> Value {
    json!({ "language": language, "title": title, "codec": "subrip" })
}

fn pgs(language: &str, title: Option<&str>) -> Value {
    json!({ "language": language, "title": title, "codec": "hdmv_pgs_subtitle" })
}

#[test]
fn a_subtitle_pick_follows_its_track_to_another_version() {
    let forced = json!({ "language": "de", "codec": "subrip", "forced": true });
    let fourteen = file(
        json!({ "file_id": "14", "subtitle_tracks": [subrip("en", Some("SUBRIP")),
        subrip("en", Some("SDH")), subrip("fr", Some("SUBRIP")), subrip("es", Some("Latin American")), forced,
        subrip("es", Some("Castilian"))] }),
    );
    let thirty_six = file(
        json!({ "file_id": "36", "subtitle_tracks": [pgs("en", Some("English")),
        pgs("en", Some("English (SDH)")), pgs("zh", None), pgs("de", None), pgs("fr", Some("French (Canadian)")),
        pgs("es", Some("Spanish (Castilian)")), pgs("es", Some("Spanish (Latin American)"))] }),
    );
    let there = |index| moved(index, &fourteen, &thirty_six);
    let back = |index| moved(index, &thirty_six, &fourteen);
    assert_eq!(back(1), Some(1)); // English SDH stays English SDH, not French
    assert_eq!(there(2), Some(4)); // French, not English SDH
    assert_eq!(there(3), Some(6)); // the Spanish track with the same title
    assert_eq!(back(6), Some(3)); // and back, not the first Spanish track
    assert_eq!(back(5), Some(5));
    assert_eq!(back(0), Some(0)); // plain English, not the SDH track
    assert_eq!(there(4), None); // no forced German there: Auto
    assert_eq!(back(2), None); // no Chinese there: Auto
    assert_eq!(there(-1), Some(-1)); // Off
    assert_eq!(moved(4, &fourteen, &fourteen), Some(4)); // same file
}

#[test]
fn und_matches_nothing_and_the_same_regional_tag_wins() {
    let first = || {
        json!([
            subrip("en", None),
            subrip("und", Some("Commentary")),
            subrip("zh-Hant", None)
        ])
    };
    let second = || {
        json!([{ "language": "en", "codec": "subrip", "forced": true }, subrip("en", None),
            subrip("und", Some("Spanish")), subrip("zh-Hans", None), subrip("zh-Hant", None)])
    };
    assert_eq!(carry(0, first(), second()), Some(1)); // a full English pick stays full, not forced
    assert_eq!(carry(1, first(), second()), None);
    assert_eq!(carry(2, first(), second()), Some(4)); // Traditional Chinese, not the first Chinese track
    let taiwan = json!([subrip("zh-TW", None)]);
    assert_eq!(carry(0, taiwan, second()), Some(4)); // the script its region writes
}

#[test]
fn an_unplayable_track_is_never_the_match_and_external_tracks_keep_their_combined_index() {
    let external =
        |language: &str| json!({ "language": language, "codec": "subrip", "external": true });
    let first = || json!([subrip("en", None), external("fr")]);
    // An embedded track with no codec cannot play (Android 461240c6d), so the external English one is chosen.
    let second = json!([{ "language": "en", "codec": "" }, external("en")]);
    assert_eq!(carry(1, first(), second), Some(0));
    // External tracks come first in combined indexes: French external is 0 on the first file.
    let third = json!([subrip("de", None), external("fr")]);
    assert_eq!(carry(0, first(), third), Some(0));
}

#[test]
fn a_pick_moves_to_the_same_language_tag_and_title() {
    let picked = || json!([{ "language": "es-419", "codec": "srt", "title": "Latin American" }]);
    let next = json!([{ "language": "es", "codec": "srt" }, { "language": "es_419", "codec": "srt" },
        { "language": "es-419", "codec": "srt", "title": "Spanish (LATIN American)" },
        { "language": "en", "codec": "srt", "external": true }]);
    assert_eq!(carry(0, picked(), next), Some(3));
    let impaired = json!([{ "language": "es", "codec": "srt", "title": "SDH" }]);
    assert_eq!(carry(0, picked(), impaired), None);
    let untagged = json!([{ "language": "und", "codec": "srt" }]);
    assert_eq!(carry(0, untagged, picked()), None);
    assert_eq!(carry(5, picked(), picked()), None);
    assert_eq!(carry(-1, picked(), json!([])), Some(-1));
}

#[test]
fn a_pick_keeps_its_format_when_several_tracks_fit() {
    // The server orders text tracks first here; a PGS pick stays PGS.
    let next = || json!([{ "language": "en", "codec": "subrip" }, { "language": "en", "codec": "hdmv_pgs_subtitle" }]);
    let picked = |codec: &str| json!([{ "language": "en", "codec": codec }]);
    assert_eq!(carry(0, picked("pgs"), next()), Some(1));
    assert_eq!(carry(0, picked("srt"), next()), Some(0));
    // No track in that format: any format does.
    assert_eq!(carry(0, picked("ass"), next()), Some(0));
    // The title still says more than the format.
    let titled = json!([{ "language": "es", "codec": "pgs", "title": "Castilian" }]);
    let next = json!([{ "language": "es", "codec": "pgs", "title": "Latin American" },
        { "language": "es", "codec": "srt", "title": "Castilian" }]);
    assert_eq!(carry(0, titled, next), Some(1));
    // Same title twice: the format decides.
    let titled = json!([{ "language": "en", "codec": "pgs", "title": "English" }]);
    let next = json!([{ "language": "en", "codec": "srt", "title": "English" },
        { "language": "en", "codec": "pgs", "title": "English" }]);
    assert_eq!(carry(0, titled, next), Some(1));
}

#[test]
fn a_blank_title_leaves_the_embedded_title_to_name_the_variant() {
    let forced = json!([{ "language": "en", "codec": "srt", "title": " ", "embedded_title": "English Forced" }]);
    let sdh = json!([{ "language": "en", "codec": "srt", "title": "", "embedded_title": "SDH" }]);
    let next = || {
        json!([{ "language": "en", "codec": "srt" }, { "language": "en", "codec": "srt", "forced": true },
            { "language": "en", "codec": "srt", "hearing_impaired": true }])
    };
    assert_eq!(carry(0, forced, next()), Some(1));
    assert_eq!(carry(0, sdh, next()), Some(2));
}
