use super::*;
use crate::api::Stop;
use crate::test_http::{Reply as Sent, TestServer};
use serde_json::json;

const V2: &str = r#"{ "api_major": 2, "server_version": "1f11c118+dirty", "contract_digest": "",
    "links": { "openapi": "/openapi", "capabilities": "/capabilities" } }"#;

fn api(server: &str) -> Api<'_> {
    static STOP: std::sync::OnceLock<Stop> = std::sync::OnceLock::new();
    Api {
        server,
        headers: &[],
        stop: STOP.get_or_init(Stop::default),
    }
}

/// A server that answers everything so.
fn always(status: u16, body: impl Into<Vec<u8>>) -> TestServer {
    let body = body.into();
    TestServer::start(move |_| Sent::Full {
        status,
        headers: Vec::new(),
        body: body.clone(),
    })
}

fn moved(to: &str) -> Sent {
    Sent::Full {
        status: 307,
        headers: vec![("Location".into(), to.into())],
        body: Vec::new(),
    }
}

#[test]
fn only_a_whole_v2_contract_is_a_server_bale_can_use() {
    let with = |change: &dyn Fn(&mut Value)| {
        let mut info: Value = serde_json::from_str(V2).unwrap();
        change(&mut info);
        info.to_string()
    };
    for (status, body, usable) in [
        (200, V2.to_owned(), true),
        (200, format!("\u{feff}{V2}"), true),
        (200, with(&|info| info["more"] = json!([1])), true),
        (201, V2.to_owned(), false),
        (404, V2.to_owned(), false),
        (200, "<html>proxy</html>".to_owned(), false),
        (200, format!("[{V2}]"), false),
        (200, String::new(), false),
        (200, with(&|info| info["api_major"] = json!(1)), false),
        (200, with(&|info| info["api_major"] = json!("2")), false),
        (200, with(&|info| info["api_major"] = json!(2.0)), false),
        (
            200,
            with(&|info| info["server_version"] = json!(null)),
            false,
        ),
        (200, with(&|info| info["contract_digest"] = json!(7)), false),
        (200, with(&|info| info["links"] = json!("/openapi")), false),
        (
            200,
            with(&|info| info["links"]["openapi"] = json!(null)),
            false,
        ),
        (
            200,
            with(&|info| info["links"] = json!({ "openapi": "/openapi" })),
            false,
        ),
    ] {
        let server = always(status, body.clone());
        assert_eq!(info(api(&server.base)).unwrap(), usable, "{status} {body}");
    }
    let gone = TestServer::start(|_| Sent::Drop);
    assert!(!info(api(&gone.base)).unwrap());
}

#[test]
fn a_version_is_only_a_plain_build_name() {
    let long = "x".repeat(65);
    for (version_, plain) in [
        ("1f11c118", true),
        ("1f11c118+dirty", true),
        ("unavailable", true),
        ("v2.0-rc_1", true),
        (&long[1..], true),
        (&long, false),
        ("", false),
        ("a b", false),
        ("1.0\n", false),
        ("ü", false),
    ] {
        let server = always(200, json!({ "server_version": version_ }).to_string());
        let expected = plain.then(|| version_.to_owned());
        assert_eq!(version(api(&server.base)).unwrap(), expected, "{version_}");
    }
    for (status, body) in [
        (200, r#"{ "server_version": 2 }"#),
        (200, "<html>"),
        (503, V2),
    ] {
        let server = always(status, body);
        assert_eq!(version(api(&server.base)).unwrap(), None, "{status} {body}");
    }
}

#[test]
fn a_name_is_kept_as_written_and_shown_without_the_space_around_it() {
    let body = json!({ "server_id": " id ", "server_name": " Family Media ", "mark_url": " /mark?v=1 ", "accent_color": "\t" });
    let server = always(200, body.to_string());
    let base = format!("{}/silo", server.base);
    let some = |value: &str| Some(value.to_owned());
    assert_eq!(
        identity(api(&base), &Rules::UNKNOWN_SERVER).unwrap(),
        some(" id ")
    );
    assert_eq!(
        name(api(&base), &Rules::UNKNOWN_SERVER).unwrap(),
        some(" Family Media ")
    );
    let expected = Branding {
        server_name: some("Family Media"),
        mark_url: Some(format!("{base}/mark?v=1")),
        accent_color: None,
    };
    assert_eq!(branding(api(&base)).unwrap(), Some(expected));
    let targets: Vec<_> = server.requests().into_iter().map(|r| r.target).collect();
    assert_eq!(
        targets,
        [
            "/silo/api/v2/system/identity",
            "/silo/api/v2/theme/branding",
            "/silo/api/v2/theme/branding"
        ]
    );
}

#[test]
fn a_server_that_says_nothing_of_itself_is_no_error() {
    for (status, body, says_nothing) in [
        (200, "{}", false),
        (
            299,
            r#"{ "server_name": 42, "server_id": null, "mark_url": [] }"#,
            false,
        ),
        (200, "[]", true),
        (200, "null", true),
        (200, "not JSON", true),
        (404, r#"{ "server_name": "X", "server_id": "X" }"#, true),
    ] {
        let server = always(status, body);
        let api = api(&server.base);
        let nothing = Branding {
            server_name: None,
            mark_url: None,
            accent_color: None,
        };
        assert_eq!(branding(api).unwrap(), (!says_nothing).then_some(nothing));
        assert_eq!(
            name(api, &Rules::UNKNOWN_SERVER).unwrap(),
            None,
            "{status} {body}"
        );
        assert_eq!(
            identity(api, &Rules::UNKNOWN_SERVER).unwrap(),
            None,
            "{status} {body}"
        );
    }
    let gone = TestServer::start(|_| Sent::Drop);
    assert_eq!(branding(api(&gone.base)).unwrap(), None);
    assert_eq!(name(api(&gone.base), &Rules::UNKNOWN_SERVER).unwrap(), None);
}

/// LanServerProbe: an address that may be anything can't send Bale elsewhere, or keep it reading.
#[test]
fn only_a_chosen_server_may_redirect_or_say_much() {
    let elsewhere = always(200, V2);
    let to = format!("{}/x", elsewhere.base);
    let server = TestServer::start(move |_| moved(&to));
    assert!(info(api(&server.base)).unwrap());
    assert_eq!(
        branding(api(&server.base)).unwrap().unwrap().server_name,
        None
    );
    let followed = elsewhere.requests().len();
    assert_eq!(followed, 2);
    assert_eq!(version(api(&server.base)).unwrap(), None);
    assert_eq!(
        name(api(&server.base), &Rules::UNKNOWN_SERVER).unwrap(),
        None
    );
    assert_eq!(
        identity(api(&server.base), &Rules::UNKNOWN_SERVER).unwrap(),
        None
    );
    assert_eq!(elsewhere.requests().len(), followed);

    let body = |length: usize| {
        let start = r#"{"server_name":"Silo","server_id":"id","more":""#;
        format!("{start}{}\"}}", "x".repeat(length - start.len() - 2))
    };
    for (length, whole) in [(64 * 1024, true), (64 * 1024 + 1, false)] {
        let server = always(200, body(length));
        assert_eq!(
            name(api(&server.base), &Rules::UNKNOWN_SERVER)
                .unwrap()
                .is_some(),
            whole
        );
        assert_eq!(
            identity(api(&server.base), &Rules::UNKNOWN_SERVER)
                .unwrap()
                .is_some(),
            whole
        );
        let branding = branding(api(&server.base)).unwrap().unwrap();
        assert_eq!(branding.server_name.as_deref(), Some("Silo"));
    }
}

#[test]
fn a_caller_that_left_gets_no_answer() {
    let server = always(200, V2);
    let stop = Stop::default();
    stop.stop();
    let api = Api {
        stop: &stop,
        ..api(&server.base)
    };
    assert!(matches!(info(api), Err(ApiError::Stopped)));
    assert!(matches!(version(api), Err(ApiError::Stopped)));
    assert!(matches!(branding(api), Err(ApiError::Stopped)));
    assert!(server.requests().is_empty());
}

#[test]
fn a_mark_is_a_picture_of_the_server_itself() {
    let server = "https://media.example.com/silo";
    for (address, expected) in [
        (
            "assets/mark.png",
            "https://media.example.com/silo/assets/mark.png",
        ),
        (
            " /assets/mark.png?v=1 ",
            "https://media.example.com/silo/assets/mark.png?v=1",
        ),
        (
            "https://MEDIA.EXAMPLE.COM:443/mark.png",
            "https://MEDIA.EXAMPLE.COM:443/mark.png",
        ),
        (
            "//media.example.com/x.png",
            "https://media.example.com/media.example.com/x.png",
        ),
        (
            "///media.example.com/x.png",
            "https://media.example.com/x.png",
        ),
    ] {
        assert_eq!(
            asset(server, address).as_deref(),
            Some(expected),
            "{address}"
        );
    }
    for address in [
        "",
        " ",
        "https://other.example.com/mark.png",
        "///other.example.com/mark.png",
        "https://media.example.com.other.example/mark.png",
        "http://media.example.com/mark.png",
        "https://media.example.com:8443/mark.png",
        "https://user:password@media.example.com/mark.png",
        "https://media.example.com@other.example.com/mark.png",
        "file:///mark.png",
        "data:image/png;base64,AAAA",
        "javascript:alert(1)",
    ] {
        assert_eq!(asset(server, address), None, "{address}");
    }
    assert_eq!(
        asset("http://10.0.0.1:8090", "/m").as_deref(),
        Some("http://10.0.0.1:8090/m")
    );
    // Not even its own upgrade: the server says which address it has.
    assert_eq!(
        asset("http://media.example.com", "https://media.example.com/m"),
        None
    );
}

/// Whatever comes with another status than success is no answer: not a proxy's page, nor a problem that has the same members.
#[test]
fn only_a_good_answer_says_who_a_server_is() {
    let body = json!({ "server_version": "2", "server_id": "id", "server_name": "Silo" });
    for status in [
        200, 201, 299, 301, 304, 400, 401, 403, 404, 429, 500, 502, 503,
    ] {
        let sent = if status == 304 {
            String::new()
        } else {
            body.to_string()
        };
        let server = always(status, sent);
        let api = api(&server.base);
        let some = |value: &str| (status < 300).then(|| value.to_owned());
        assert_eq!(version(api).unwrap(), some("2"), "{status}");
        let rules = &Rules::UNKNOWN_SERVER;
        assert_eq!(identity(api, rules).unwrap(), some("id"), "{status}");
        assert_eq!(name(api, rules).unwrap(), some("Silo"), "{status}");
        // Also a busy server is asked once.
        assert_eq!(server.requests().len(), 3, "{status}");
    }
}
