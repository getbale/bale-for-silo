use serde_json::{Value, json};

use super::plans::*;
use crate::playback_plan::PlaybackPlan;
use crate::player_subtitles::drawn::{Drawn, TextFile, has_server_subtitle, in_brief, is_embedded};

fn drawn(subtitle: Value) -> Drawn {
    Drawn::of(&with(subtitle), SERVER)
}

fn text(subtitle: Value) -> TextFile {
    match drawn(subtitle) {
        Drawn::Text(file) => file,
        other => panic!("{other:?}"),
    }
}

fn is_artifact_drawn(format: Value, mime: Value) -> Drawn {
    let fields = [("/artifact/format", format), ("/artifact/mime_type", mime)];
    drawn(changed(ass(), &fields))
}

#[test]
fn an_ass_track_is_drawn_from_its_file_with_its_own_fonts() {
    for mode in ["render", "convert"] {
        let origin = ("/artifact/timing_origin_seconds", json!(1.5));
        let file = text(changed(ass(), &[("/mode", json!(mode)), origin]));
        assert_eq!(file.address, on_server(ASS));
        assert_eq!(file.fonts, Some(on_server(FONTS)));
        assert_eq!(file.format, crate::subtitles::ASS);
        assert_eq!(file.format_name(), "ass");
        assert_eq!(file.mode, mode);
        assert_eq!(file.origin, 1.5);

        // The same bytes, whatever the time they begin at.
        assert!(file.is_same_as(&text(ass())));
        let without_fonts = changed(ass(), &[("/inventory/2/font_bundle_url", Value::Null)]);
        assert!(!file.is_same_as(&text(without_fonts)));
        let other = json!("/api/v2/stream/session/subtitles/4.ass?file_id=42");
        assert!(!file.is_same_as(&text(changed(ass(), &[("/artifact/url", other)]))));
    }
}

#[test]
fn a_file_without_a_time_to_begin_at_begins_with_the_film() {
    let field = "/artifact/timing_origin_seconds";
    assert_eq!(text(changed(ass(), &[(field, Value::Null)])).origin, 0.0);
    assert_eq!(text(changed(ass(), &[(field, json!("NaN"))])).origin, 0.0);
}

#[test]
fn off_and_burned_in_leave_nothing_to_draw() {
    for mode in ["off", "burn_in", "native", "Render"].map(Value::from) {
        assert_eq!(drawn(changed(ass(), &[("/mode", mode)])), Drawn::Nothing);
    }
    let unsaid = changed(ass(), &[("/mode", Value::Null)]);
    assert_eq!(drawn(unsaid), Drawn::Nothing);
}

#[test]
fn a_plan_without_a_file_draws_nothing() {
    let nothing = PlaybackPlan::default();
    assert_eq!(Drawn::of(&nothing, SERVER), Drawn::Nothing);
    assert_eq!(
        drawn(changed(ass(), &[("/artifact", Value::Null)])),
        Drawn::Nothing
    );
    let elsewhere = json!("https://silo.example.com/api/v2/stream/session/subtitles/3.ass");
    assert_eq!(
        drawn(changed(ass(), &[("/artifact/url", elsewhere)])),
        Drawn::Nothing
    );
}

#[test]
fn a_track_of_the_film_goes_before_a_file() {
    let mut both = ass();
    both["embedded"] = json!({ "stream_index": 2 });
    assert_eq!(drawn(both.clone()), Drawn::InFile(2));
    // And a decision that can't draw it doesn't take the file for it.
    both["mode"] = json!("convert");
    assert_eq!(drawn(both), Drawn::Nothing);
}

#[test]
fn pictures_in_the_film_are_drawn_from_their_stream() {
    for stream in [0, 3, 65535] {
        let drawn = drawn(embedded(json!("render"), json!(stream)));
        assert_eq!(drawn, Drawn::InFile(stream));
        assert!(drawn.needs_new_source());
    }
    for mode in [
        json!("off"),
        json!("burn_in"),
        json!("convert"),
        Value::Null,
    ] {
        assert_eq!(drawn(embedded(mode, json!(3))), Drawn::Nothing);
    }
    for stream in [json!(-1), json!(65536), json!(4294967299_i64), Value::Null] {
        let drawn = drawn(embedded(json!("render"), stream));
        assert_eq!(drawn, Drawn::Unplayable("stream_index"));
    }
}

#[test]
fn pictures_in_the_film_need_the_original() {
    for delivery in [json!("hls"), json!("server_remux_progressive"), Value::Null] {
        let plan = |mode: &str, stream: i64| {
            let subtitle = embedded(json!(mode), json!(stream));
            read(json!({ "delivery": delivery, "subtitle": subtitle }))
        };
        let drawn = |plan: &PlaybackPlan| Drawn::of(plan, SERVER);
        assert_eq!(drawn(&plan("render", 3)), Drawn::Unplayable("delivery"));
        assert_eq!(drawn(&plan("render", -1)), Drawn::Unplayable("delivery"));
        assert_eq!(drawn(&plan("burn_in", -1)), Drawn::Nothing);
    }
}

#[test]
fn pgs_pictures_in_the_film_are_drawn_from_the_servers_windows() {
    let drawn = drawn(embedded_pgs());
    assert_eq!(drawn, Drawn::Pictures(on_server(SUP)));
    assert!(!drawn.needs_new_source());
}

#[test]
fn only_pgs_with_a_sup_file_of_its_own_has_windows() {
    let elsewhere = "https://elsewhere.example.com/api/v2/stream/session/subtitles/1.sup";
    for (field, value) in [
        ("/inventory/1/codec", json!("dvd_subtitle")),
        ("/inventory/1/codec", json!("dvb_subtitle")),
        ("/inventory/1/codec", Value::Null),
        ("/inventory/1/url", Value::Null),
        ("/inventory/1/url", json!("")),
        (
            "/inventory/1/url",
            json!("/api/v2/stream/session/subtitles/1.vtt"),
        ),
        ("/inventory/1/url", json!(elsewhere)),
        ("/inventory/1/track_id", json!("file:42:subtitle:9")),
        ("/track_id", json!("")),
        ("/track_id", Value::Null),
    ] {
        let drawn = drawn(changed(embedded_pgs(), &[(field, value.clone())]));
        assert_eq!(drawn, Drawn::InFile(3), "{field} {value}");
    }
    let off = changed(embedded_pgs(), &[("/mode", json!("off"))]);
    assert_eq!(drawn(off), Drawn::Nothing);
    let unnumbered = changed(embedded_pgs(), &[("/embedded/stream_index", Value::Null)]);
    assert_eq!(drawn(unnumbered), Drawn::Unplayable("stream_index"));
}

#[test]
fn a_pgs_file_is_drawn_in_windows() {
    let url =
        "/api/v2/stream/session/subtitles/3.sup?file_id=42&windowed=1&position=0&duration=180";
    let fields = [
        ("/artifact/url", json!(url)),
        ("/artifact/format", json!("sup")),
        ("/artifact/mime_type", json!("application/octet-stream")),
    ];
    let drawn = drawn(changed(ass(), &fields));
    assert_eq!(drawn, Drawn::Pictures(on_server(url)));
}

#[test]
fn the_format_decides_and_the_mime_type_where_it_says_nothing() {
    for (format, mime, name) in [
        (json!("ass"), Value::Null, "ass"),
        (json!("SSA"), Value::Null, "ass"),
        (Value::Null, json!("text/x-ssa"), "ass"),
        (json!("srt"), json!("application/x-subrip"), "srt"),
        (json!("subrip"), Value::Null, "srt"),
        (Value::Null, json!("application/x-subrip"), "srt"),
        (json!("vtt"), json!("text/vtt"), "vtt"),
        (json!("webvtt"), Value::Null, "vtt"),
        (Value::Null, json!("text/vtt; charset=utf-8"), "vtt"),
        (json!("mystery"), json!("text/vtt"), "vtt"),
    ] {
        let Drawn::Text(file) = is_artifact_drawn(format, mime) else {
            panic!("no {name}");
        };
        assert_eq!(file.format_name(), name);
        // Only ASS brings fonts.
        assert_eq!(file.fonts.is_some(), name == "ass");
    }
    for (format, mime) in [
        (json!("sup"), json!("application/octet-stream")),
        (json!("pgs"), Value::Null),
        (Value::Null, json!("application/pgs")),
    ] {
        assert_eq!(
            is_artifact_drawn(format, mime),
            Drawn::Pictures(on_server(ASS))
        );
    }
    for (format, mime) in [
        (json!("dvd_subtitle"), json!("application/octet-stream")),
        (json!("sub"), Value::Null),
        (json!("idx"), Value::Null),
        (json!("dvb_subtitle"), Value::Null),
        (Value::Null, Value::Null),
    ] {
        assert_eq!(is_artifact_drawn(format, mime), Drawn::Nothing);
    }
}

#[test]
fn fonts_that_are_not_the_tracks_own_are_left_out() {
    let bundle = "/inventory/2/font_bundle_url";
    for (field, value) in [
        (bundle, json!("https://elsewhere.example.com/fonts")),
        (bundle, json!("/api/v2/stream/session/subtitles/3.ass")),
        (bundle, json!("")),
        ("/track_id", json!("file:42:subtitle:9")),
        ("/track_id", json!("")),
    ] {
        assert_eq!(text(changed(ass(), &[(field, value)])).fonts, None);
    }
}

#[test]
fn only_a_track_of_the_film_that_is_drawn_counts_as_embedded() {
    assert!(is_embedded(&with(embedded(json!("render"), json!(3)))));
    assert!(is_embedded(&with(embedded_pgs())));
    assert!(!is_embedded(&PlaybackPlan::default()));
    for mode in ["render", "convert", "burn_in"] {
        assert!(!is_embedded(&with(changed(
            ass(),
            &[("/mode", json!(mode))]
        ))));
    }
    for mode in [json!("burn_in"), json!("off"), Value::Null] {
        assert!(!is_embedded(&with(embedded(mode, json!(3)))));
    }
}

#[test]
fn a_selected_track_is_a_subtitle_of_the_servers() {
    let plan = |subtitle: Value| read(json!({ "selected_tracks": { "subtitle": subtitle } }));
    assert!(!has_server_subtitle(&PlaybackPlan::default()));
    assert!(!has_server_subtitle(&plan(Value::Null)));
    assert!(!has_server_subtitle(&plan(json!({}))));
    assert!(!has_server_subtitle(&plan(
        json!({ "id": "", "index": -1 })
    )));
    assert!(has_server_subtitle(&plan(json!({ "index": 0 }))));
    // One that is burned in is named too.
    assert!(has_server_subtitle(&plan(
        json!({ "id": "file:file:subtitle:3" })
    )));
}

#[test]
fn a_format_is_known_by_each_of_its_names() {
    use crate::subtitles::{ASS, PGS, SRT, WEBVTT, format};
    let names = [
        (None, None),
        (Some(""), None),
        (Some(" ass"), Some(ASS)),
        (Some(".SSA"), Some(ASS)),
        // What follows the dot isn't trimmed again.
        (Some(". srt"), None),
        (Some("SubRip"), Some(SRT)),
        (Some("webvtt"), Some(WEBVTT)),
        (Some("text/vtt; charset=utf-8"), None),
        (Some("sup"), Some(PGS)),
        (Some("PGS"), Some(PGS)),
        (Some("application/x-pgs"), Some(PGS)),
        (Some("hdmv_pgs_subtitle"), Some(PGS)),
        (Some("text/x-ass"), Some(ASS)),
        (Some("ttml"), None),
        (Some("..vtt"), Some(WEBVTT)),
    ];
    for (name, known) in names {
        assert_eq!(format(name, None), known, "{name:?}");
        for (mime, by_mime) in names {
            // Only a MIME type may have something behind a semicolon.
            let charset = mime == Some("text/vtt; charset=utf-8");
            let by_mime = if charset { Some(WEBVTT) } else { by_mime };
            assert_eq!(format(name, mime), known.or(by_mime), "{name:?} {mime:?}");
        }
    }
}

#[test]
fn bale_cli_names_the_file_or_the_stream() {
    let brief = |subtitle| in_brief(&with(subtitle), SERVER);
    assert_eq!(brief(ass()), "ass");
    let kind = |kind: &str| {
        let fields = [
            ("/artifact/format", json!(kind)),
            ("/artifact/mime_type", Value::Null),
        ];
        brief(changed(ass(), &fields))
    };
    assert_eq!(kind("srt"), "srt");
    assert_eq!(kind("vtt"), "vtt");
    assert_eq!(kind("sup"), "sup");
    assert_eq!(kind("dvd_subtitle"), "none");
    // Also of a track that the player draws from the server's windows.
    assert_eq!(brief(embedded_pgs()), "bitmap stream=3");
    assert_eq!(brief(embedded(json!("off"), json!(3))), "none");
    assert_eq!(in_brief(&PlaybackPlan::default(), SERVER), "none");
}
