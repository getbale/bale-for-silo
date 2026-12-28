//! Whole commands against a server of their own.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use bale_core::api::Stop;
use bale_core::home_layout::new_id;
use bale_core::test_http::{Reply, Request, TestServer};
use serde_json::{Value, json};

use crate::failure::{Done, Failure};
use crate::play_plan;
use crate::session::Session;
use crate::setting::Change;
use crate::sign_in::login;

/// A folder that goes with the test.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        let folder = std::env::temp_dir().join(format!("bale-cli-{}", new_id()));
        fs::create_dir(&folder).unwrap();
        Self(folder)
    }

    /// Signed in on this server.
    fn session(&self, server: &TestServer) -> Session {
        let path = self.0.join("session.json");
        let kept = json!({ "Server": server.base, "RefreshToken": "refresh-1", "ProfileId": null });
        fs::write(&path, kept.to_string()).unwrap();
        Session::resume(path, Arc::default()).unwrap()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn answer(body: &Value) -> Reply {
    Reply::Full {
        status: 200,
        headers: vec![("Content-Type".into(), "application/json".into())],
        body: body.to_string().into_bytes(),
    }
}

fn tokens() -> Value {
    json!({ "access_token": "access", "refresh_token": "refresh-2", "expires_in": 3600,
        "user": { "id": "u1", "username": "somebody", "role": "user" } })
}

fn text(out: Vec<u8>) -> String {
    String::from_utf8(out).unwrap()
}

#[test]
fn an_approved_code_signs_in_and_is_kept() {
    let polls = AtomicUsize::new(0);
    let server = TestServer::start(move |request| match request.path() {
        "/api/v2/auth/device/start" => {
            answer(&json!({ "device_code": "device", "user_code": "1234",
            "verification_uri": "https://silo.example/activate", "expires_in": 60, "interval": 1 }))
        }
        "/api/v2/auth/device/poll" => match polls.fetch_add(1, Ordering::Relaxed) {
            0 => answer(&json!({ "status": "pending", "opened": true })),
            _ => answer(&json!({ "status": "approved", "tokens": tokens(), "profile_id": "p1" })),
        },
        _ => Reply::status(404),
    });
    let folder = Folder::new();
    let path = folder.0.join("new/session.json");
    let mut out = Vec::new();
    login(&server.base, path.clone(), &Stop::default(), &mut out).unwrap();
    let out = text(out);
    assert!(
        out.contains("enter 1234") && out.contains("Link opened"),
        "{out}"
    );
    assert!(out.contains("Signed in as somebody, profile p1"), "{out}");
    assert!(
        !out.contains("refresh-2") && !out.contains("device_code"),
        "{out}"
    );
    let kept: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(kept["RefreshToken"], "refresh-2");
    assert_eq!(kept["ProfileId"], "p1");
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
}

#[test]
fn a_refused_code_ends_the_wait() {
    let server = TestServer::start(|request| match request.path() {
        "/api/v2/auth/device/start" => {
            answer(&json!({ "device_code": "device", "user_code": "1234", "interval": 1 }))
        }
        _ => answer(&json!({ "status": "denied" })),
    });
    let folder = Folder::new();
    let path = folder.0.join("session.json");
    let done = login(
        &server.base,
        path.clone(),
        &Stop::default(),
        &mut Vec::new(),
    );
    assert!(matches!(done, Err(Failure::Said(why)) if why == "Not signed in: denied"));
    assert!(!path.exists());
}

#[test]
fn a_login_that_the_server_ended_is_forgotten() {
    let server = TestServer::start(|_| {
        Reply::Full {
        status: 401,
        headers: vec![("Content-Type".into(), "application/problem+json".into())],
        body: br#"{"type":"https://silo.example/problems/invalid_token","title":"Unauthorized","status":401}"#.to_vec(),
    }
    });
    let folder = Folder::new();
    let path = folder.0.join("session.json");
    let kept = json!({ "Server": server.base, "RefreshToken": "refresh-1" });
    fs::write(&path, kept.to_string()).unwrap();
    assert!(Session::resume(path.clone(), Arc::default()).is_err());
    assert!(!path.exists());
    assert_eq!(server.requests().len(), 1);
}

#[test]
fn a_setting_is_written_and_cleared_as_the_profile() {
    let server = TestServer::start(playing);
    let folder = Folder::new();
    let session = folder.session(&server);
    let mut out = Vec::new();
    for (value, is_for_device) in [("false", true), ("clear", false)] {
        let change = Change::read("ui.title_art", value, is_for_device).unwrap();
        change.make(&session, "Bale Test", &mut out).unwrap();
    }
    let said = "ui.title_art set for Bale Test\nui.title_art cleared for Bale Test\n";
    assert_eq!(text(out), said);
    let requests = server.requests();
    let mut of_setting = requests.iter().filter(|it| it.target.contains("title_art"));
    let (set, cleared) = (of_setting.next().unwrap(), of_setting.next().unwrap());
    assert_eq!((&*set.method, &*cleared.method), ("PUT", "DELETE"));
    let sent: Value = serde_json::from_slice(&set.body).unwrap();
    assert_eq!(sent["value"], json!(false));
    for request in [set, cleared] {
        let mut headers = request.headers.iter();
        assert!(headers.any(|(name, id)| name.eq_ignore_ascii_case("X-Profile-Id") && id == "p2"));
    }
}

#[test]
fn a_profile_is_named_unless_there_is_only_one() {
    let act = |names: &'static [&str], wanted: Option<&str>| {
        let server = TestServer::start(move |request| match request.path() {
            "/api/v2/profiles" => {
                let mut profiles = Vec::new();
                for name in names {
                    profiles.push(json!({ "id": format!("of {name}"), "name": name }));
                }
                answer(&json!({ "items": profiles }))
            }
            _ => playing(request),
        });
        let folder = Folder::new();
        let session = folder.session(&server);
        match session.act_as_wanted(wanted) {
            Ok(()) => session.profile_id().unwrap(),
            Err(Failure::Said(why)) => why,
            Err(_) => unreachable!(),
        }
    };
    assert_eq!(act(&["A", "B"], Some("B")), "of B");
    assert_eq!(act(&["A", "B"], Some("C")), "No profile named C.");
    assert_eq!(act(&["A", "B"], None), "Name a profile in BALE_PROFILE.");
    assert_eq!(act(&["A"], None), "of A");
}

/// What a server answers that lets everything play as its own HLS stream.
fn playing(request: &Request) -> Reply {
    let stream = json!({ "url": "/api/v2/playback/transcode/s1/v.m3u8?st=GRANT", "protocol": "hls",
        "container": "mpegts", "mime_type": "application/vnd.apple.mpegurl" });
    let subtitle = json!({ "mode": "sidecar", "track_id": "t",
        "artifact": { "url": "/api/v2/stream/s1/t.vtt?st=GRANT", "format": "vtt" },
        "inventory": [{ "combined_index": 0, "track_id": "t", "url": "/t?st=GRANT" }] });
    match request.path() {
        "/api/v2/auth/refresh" => answer(&tokens()),
        "/api/v2/account/me" => answer(&json!({ "id": "u1", "username": "somebody" })),
        "/api/v2/profiles" => answer(&json!({ "items": [
            { "id": "p1", "name": "Somebody", "is_primary": true }, { "id": "p2", "name": "Bale Test" }] })),
        "/api/v2/playback/capabilities" => answer(&json!({ "allowed": true, "state": "available",
            "protocol_versions": [3], "installation_id": "i1",
            "features": ["sequenced_progress_v1", "sequenced_progress", "seek_reanchor_v1"] })),
        "/api/v2/catalog/items/movie-1" => answer(
            &json!({ "content_id": "movie-1", "type": "movie", "title": "A film",
            "versions": [{ "file_id": "7", "container": "mkv" }] }),
        ),
        "/api/v2/playback/start" => answer(&json!({ "outcome": "playable", "session_id": "s1",
            "playback_plan": { "session_id": "s1", "plan_id": "plan", "plan_attempt_key": "k",
                "effective_media_file_id": "7", "delivery": "server_transcode_hls", "stream": stream,
                "source": { "frame_rate": 23.976, "video_codec": "h264" }, "subtitle": subtitle } })),
        "/api/v2/playback/transcode/s1/v.m3u8" => {
            Reply::ok(b"#EXTM3U\n#EXT-X-TARGETDURATION:6\n#EXTINF:6,\na.ts?st=GRANT\n".to_vec())
        }
        _ => answer(&receipt(request)),
    }
}

/// Says that the server has taken what a play reports.
fn receipt(request: &Request) -> Value {
    let told: Value = serde_json::from_slice(&request.body).unwrap_or_default();
    match request.method.as_str() {
        "DELETE" => json!({ "outcome": "stopped", "stop_id": told["stop_id"] }),
        _ => json!({ "outcome": "applied", "accepted": told }),
    }
}

fn play(server: &TestServer, words: &[&str]) -> (String, Done) {
    let folder = Folder::new();
    let session = folder.session(server);
    let options = play_plan::Options::read(words).unwrap();
    let mut out = Vec::new();
    let done = play_plan::run(&session, "movie-1", &options, &mut out);
    (text(out), done)
}

/// That the play was started for the test profile, and stopped once.
fn assert_ended(server: &TestServer) {
    let requests = server.requests();
    let of_play = requests
        .iter()
        .filter(|it| it.path().starts_with("/api/v2/playback/"));
    let mut of_play = of_play.filter(|it| it.method != "GET");
    let start = of_play.next().unwrap();
    assert!(start.path().ends_with("/start"));
    let mut headers = start.headers.iter();
    assert!(headers.any(|(name, id)| name.eq_ignore_ascii_case("X-Profile-Id") && id == "p2"));
    let ends = of_play.filter(|it| it.path().contains("stop") || it.method == "DELETE");
    let ends: Vec<_> = ends
        .map(|it| format!("{} {}", it.method, it.path()))
        .collect();
    let all: Vec<_> = requests
        .iter()
        .map(|it| format!("{} {}", it.method, it.target))
        .collect();
    assert_eq!(ends.len(), 1, "{all:#?}");
}

#[test]
fn a_play_says_no_address_and_is_stopped() {
    let server = TestServer::start(playing);
    let (out, done) = play(&server, &["--inspect-hls"]);
    done.unwrap();
    assert!(out.contains("outcome=playable"), "{out}");
    assert!(
        out.contains("artifact=yes") && out.contains("sidecar=yes"),
        "{out}"
    );
    assert!(out.contains("source container= video=h264"), "{out}");
    assert!(out.contains("segments=1 produced_seconds=6"), "{out}");
    assert!(out.ends_with("session stopped at 0\n"), "{out}");
    assert!(!out.contains("GRANT") && !out.contains("/api/"), "{out}");
    assert_ended(&server);
}

#[test]
fn a_play_that_fails_later_is_stopped_too() {
    let server = TestServer::start(playing);
    let (out, done) = play(&server, &["--save-head", "never-written", "1"]);
    let Err(Failure::Said(why)) = done else {
        panic!("a transcode has no original: {out}");
    };
    assert_eq!(why, "head not saved: no playable original_http session");
    assert!(out.ends_with("session stopped at 0\n"), "{out}");
    assert_ended(&server);
}
