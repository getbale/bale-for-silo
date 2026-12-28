//! Which addresses a film may have, and what a plan says about its stream.

use serde_json::{Value, json};

use crate::api::answer::Field;
use crate::film_media::{Media, resolve};
use crate::film_opening::StreamKind;
use crate::models::PlaybackPlan;

const SERVER: &str = "https://silo.example.com";

pub fn plan(value: Value) -> PlaybackPlan {
    PlaybackPlan::of(&value).unwrap()
}

#[test]
fn only_the_servers_own_media_routes_are_taken() {
    for raw in [
        "/api/v2/stream/session/file.mp4",
        "/api/v2/playback/transcode/session/master.m3u8",
        "/api/v2/stream/session/file.mp4?seek=204.5",
        "/api/v2/stream/session/file.mp4?seek=0",
        "/api/v2/stream/session/file.mp4?seek=1e2",
        "/api/v2/stream/session/file.mp4?%73eek=2%2E5",
        "/api/v2/playback/transcode/session/master.m3u8?st=abc.def-_",
        "/api/v2/playback/transcode/session/master.m3u8?st=abc&seek=12",
        "/api/v2/stream/session/file.mp4?seek=12&st=abc",
        "/api/v2/stream/session?seek=118.5&remux_range=refuse",
        "/api/v2/stream/session?remux_range=refuse&st=token",
    ] {
        assert_eq!(resolve(Some(raw), SERVER), Some(format!("{SERVER}{raw}")));
    }
}

#[test]
fn anything_else_is_refused() {
    assert_eq!(resolve(None, SERVER), None);
    for raw in [
        "",
        " \t ",
        "https://silo.example.com/api/v2/stream/session/file.mp4",
        "http://elsewhere.example.com/api/v2/stream/session/file.mp4",
        "//silo.example.com/api/v2/stream/session/file.mp4",
        "api/v2/stream/session/file.mp4",
        "/api/v2/account/me",
        "/api/v2/stream",
        "/api/v2/streaming/file.mp4",
        "/api/v2/stream/session/file.mp4#fragment",
        "/api/v2/stream/session/file.mp4#",
        "/api/v2/stream/session%2ffile.mp4",
        "/api/v2/stream/session%2Ffile.mp4",
        "/api/v2/stream/session%5cfile.mp4",
        "/api/v2/stream/session%5Cfile.mp4",
        "/api/v2/stream/session\\file.mp4",
        "/api/v2/stream/./file.mp4",
        "/api/v2/stream/../stream/file.mp4",
        "/api/v2/stream/%2e/file.mp4",
        "/api/v2/stream/%2E%2e/stream/file.mp4",
        "/api/v2/stream/.%2e/stream/file.mp4",
        "/api/v2/stream/file.mp4?",
        "/api/v2/stream/file.mp4?seek",
        "/api/v2/stream/file.mp4?seek=",
        "/api/v2/stream/file.mp4?seek=-1",
        "/api/v2/stream/file.mp4?seek=NaN",
        "/api/v2/stream/file.mp4?seek=Infinity",
        "/api/v2/stream/file.mp4?seek=1e999",
        "/api/v2/stream/file.mp4?seek=1,5",
        "/api/v2/stream/file.mp4?token=not-allowed",
        "/api/v2/stream/file.mp4?Seek=1",
        "/api/v2/stream/file.mp4?seek=1&seek=2",
        "/api/v2/stream/file.mp4?seek=1&%73eek=2",
        "/api/v2/stream/file.mp4?seek=1&other=2",
        "/api/v2/stream/file.mp4?seek=1&",
        "/api/v2/stream/file.mp4?st=",
        "/api/v2/stream/file.mp4?st=%20",
        "/api/v2/stream/file.mp4?st",
        "/api/v2/stream/file.mp4?st=a&st=b",
        "/api/v2/stream/file.mp4?st=a&other=b",
        "/api/v2/stream/file.mp4?ST=a",
        "/api/v2/stream/session?remux_range=allow",
        "/api/v2/stream/session?remux_range=refuse&remux_range=refuse",
        "/api/v2/stream/session?remux_range=",
    ] {
        assert_eq!(resolve(Some(raw), SERVER), None, "{raw}");
    }
}

#[test]
fn the_servers_own_path_stays_and_the_ends_are_trimmed() {
    for server in ["https://h/silo", "https://h/silo/"] {
        let raw = "  /api/v2/stream/session/file.mp4?seek=2\n";
        assert_eq!(
            resolve(Some(raw), server).as_deref(),
            Some("https://h/silo/api/v2/stream/session/file.mp4?seek=2")
        );
        let twice = "/silo/api/v2/stream/session/file.mp4";
        assert_eq!(resolve(Some(twice), server), None);
    }
    for server in [
        "ftp://h/silo",
        "https://user@h/silo",
        "https://user:password@h/silo",
        "https://h/silo?other=1",
        "https://h/silo#fragment",
        "/silo",
    ] {
        let raw = "/api/v2/stream/session/file.mp4";
        assert_eq!(resolve(Some(raw), server), None, "{server}");
    }
}

#[test]
fn what_cant_stand_in_an_address_is_escaped_and_a_signed_query_stays() {
    let raw = "/api/v2/stream/a b/ü.mp4?st=a%2Bb+c=d ü";
    assert_eq!(
        resolve(Some(raw), SERVER).unwrap(),
        format!("{SERVER}/api/v2/stream/a%20b/%C3%BC.mp4?st=a%2Bb+c=d%20%C3%BC")
    );
}

#[test]
fn hls_is_told_by_protocol_delivery_or_path() {
    let kind = |protocol, delivery, url| {
        let plan =
            plan(json!({ "delivery": delivery, "stream": { "url": url, "protocol": protocol } }));
        Media::of(&plan, SERVER).unwrap().kind
    };
    let master = "/api/v2/stream/session/master";
    let list = "/api/v2/stream/session/master.M3U8?seek=0";
    let remux = Some("Server_Remux_Progressive");
    let original = Some("original_http");
    assert_eq!(kind(Some("HLS"), original, master), StreamKind::Hls);
    assert_eq!(
        kind(Some("http"), Some("transcoded_HLS"), master),
        StreamKind::Hls
    );
    assert_eq!(kind(Some("http"), original, list), StreamKind::Hls);
    assert_eq!(kind(Some("hls"), remux, master), StreamKind::Hls);
    assert_eq!(kind(Some("http"), remux, master), StreamKind::Progressive);
    assert_eq!(kind(Some("http"), original, master), StreamKind::File);
    assert_eq!(kind(None, None, master), StreamKind::File);
}

#[test]
fn a_debug_file_is_a_file_from_anywhere() {
    let plan = plan(
        json!({ "stream": { "mime_type": "video/x-matroska" }, "source": { "duration_seconds": 12.5 } }),
    );
    let media = Media::debug_file("http://192.0.2.1/film.mkv".into(), &plan);
    assert_eq!(media.kind, StreamKind::File);
    assert_eq!(media.address, "http://192.0.2.1/film.mkv");
    assert_eq!(media.duration, Some(12.5));
    assert_eq!(media.mime_type.as_deref(), Some("video/x-matroska"));
}
