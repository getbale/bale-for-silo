use serde_json::{Value, json};

use super::profiles::{CreateArguments, DeleteArguments, PinArguments, UpdateArguments};
use super::*;
use crate::api::Stop;
use crate::test_http::{Reply, Request, TestServer};

mod recorded_answers;

/// In every body that is sent and every answer below, so that no failure may contain it.
const SECRET: &str = "s3cret";

fn reply(status: u16, content_type: &str, body: &str) -> Reply {
    Reply::Full {
        status,
        headers: vec![("content-type".into(), content_type.into())],
        body: body.as_bytes().to_vec(),
    }
}

fn arguments<T: serde::de::DeserializeOwned>(arguments: Value) -> T {
    serde_json::from_value(arguments).ok().unwrap()
}

fn json<T: serde::Serialize>(result: Result<T, ApiError>) -> Result<Value, ApiError> {
    result.map(|result| serde_json::to_value(result).unwrap())
}

/// Each call by its name, with `SECRET` in all it can be given.
fn call(name: &str, server: &str) -> Result<Value, ApiError> {
    let stop = Stop::default();
    let headers = [("Authorization".to_owned(), format!("Bearer {SECRET}"))];
    let api = Api {
        server,
        headers: &headers,
        stop: &stop,
    };
    let id = "p/1 é".to_owned();
    let body = json!({ "pin": SECRET }).to_string();
    match name {
        "sign_in.providers" => json(sign_in::providers(api)),
        "sign_in.password" => json(sign_in::password(
            api,
            &arguments(json!({ "username": "fox", "password": SECRET })),
        )),
        "device.capability" => json(device::capability(api)),
        "device.start" => json(device::start(
            api,
            &arguments(json!({ "name": "Xbox \"é\"", "platform": "xbox" })),
        )),
        "device.poll" => json(device::poll(api, &arguments(json!({ "code": SECRET })))),
        "device.cancel" => json(device::cancel(api, &arguments(json!({ "code": SECRET })))),
        "session.refresh" => json(session::refresh(
            api,
            &arguments(json!({ "refresh_token": SECRET })),
        )),
        "session.logout" => json(session::logout(api)),
        "account.me" => json(session::account(api)),
        "account.libraries" => json(profiles::libraries(api)),
        "profiles.list" => json(profiles::list(api)),
        "profiles.verify_pin" => json(profiles::verify_pin(
            api,
            &PinArguments {
                id,
                pin: SECRET.into(),
            },
        )),
        "profiles.create" => json(profiles::create(api, &CreateArguments { body })),
        "profiles.update" => json(profiles::update(api, &UpdateArguments { id, body })),
        "profiles.delete" => json(profiles::delete(api, &DeleteArguments { id })),
        _ => unreachable!("{name}"),
    }
}

/// Name, method, path, body, and whether the call reads its answer.
fn calls() -> [(&'static str, &'static str, &'static str, String, bool); 15] {
    let pin = json!({ "pin": SECRET }).to_string();
    let refresh = json!({ "refresh_token": SECRET }).to_string();
    let profile = "/api/v2/profiles/p%2F1%20%C3%A9";
    let verify = "/api/v2/profiles/p%2F1%20%C3%A9/verify-pin";
    let login = json!({ "username": "fox", "password": SECRET }).to_string();
    let device = json!({ "device_name": "Xbox \"é\"", "device_platform": "xbox" }).to_string();
    let code = json!({ "device_code": SECRET }).to_string();
    let none = String::new;
    [
        (
            "sign_in.providers",
            "GET",
            "/api/v2/auth/providers",
            none(),
            true,
        ),
        (
            "sign_in.password",
            "POST",
            "/api/v2/auth/login",
            login,
            true,
        ),
        (
            "device.capability",
            "GET",
            "/api/v2/auth/device/capability",
            none(),
            true,
        ),
        (
            "device.start",
            "POST",
            "/api/v2/auth/device/start",
            device,
            true,
        ),
        (
            "device.poll",
            "POST",
            "/api/v2/auth/device/poll",
            code.clone(),
            true,
        ),
        (
            "device.cancel",
            "POST",
            "/api/v2/auth/device/cancel",
            code,
            true,
        ),
        (
            "session.refresh",
            "POST",
            "/api/v2/auth/refresh",
            refresh,
            true,
        ),
        (
            "session.logout",
            "POST",
            "/api/v2/auth/logout",
            none(),
            false,
        ),
        ("account.me", "GET", "/api/v2/account/me", none(), true),
        (
            "account.libraries",
            "GET",
            "/api/v2/user/libraries",
            none(),
            true,
        ),
        ("profiles.list", "GET", "/api/v2/profiles", none(), true),
        ("profiles.verify_pin", "POST", verify, pin.clone(), true),
        (
            "profiles.create",
            "POST",
            "/api/v2/profiles",
            pin.clone(),
            true,
        ),
        ("profiles.update", "PATCH", profile, pin, true),
        ("profiles.delete", "DELETE", profile, none(), false),
    ]
}

#[test]
fn each_call_makes_its_one_request() {
    let server = TestServer::start(|_| reply(200, "application/json", "{}"));
    for (name, method, path, body, _) in calls() {
        let before = server.requests().len();
        assert!(call(name, &server.base).is_ok(), "{name}");
        let requests: Vec<Request> = server.requests().split_off(before);
        assert_eq!(requests.len(), 1, "{name}");
        let request = &requests[0];
        assert_eq!((&*request.method, &*request.target), (method, path));
        assert_eq!(request.body, body.as_bytes(), "{name}");
    }
}

#[test]
fn a_call_gives_what_bale_reads() {
    let answer = json!({
        "access_token": "a", "refresh_token": "r", "expires_in": 3600, "other": SECRET,
        "id": "u", "username": "fox", "role": " Admin ", "email": SECRET, "name": "Kids", "has_pin": true,
        "allowed_library_ids": ["b", null], "valid": true, "profile_token": "proof", "max_profiles": 5,
        "items": [
            { "id": "late", "sort_order": 2, "type": "movies", "name": "L" },
            { "id": "soon", "sort_order": 1 },
            { "id": "none" },
            7,
        ],
    });
    let server = TestServer::start(move |_| reply(200, "application/json", &answer.to_string()));
    let get = |name| call(name, &server.base).ok().unwrap();

    assert_eq!(
        get("session.refresh"),
        json!({ "access_token": "a", "refresh_token": "r", "expires_in": 3600 })
    );
    assert_eq!(
        get("account.me"),
        json!({ "id": "u", "username": "fox", "role": "admin" })
    );
    assert_eq!(get("profiles.verify_pin"), json!("proof"));
    assert_eq!(get("session.logout"), Value::Null);
    assert_eq!(get("profiles.delete"), Value::Null);

    let libraries = get("account.libraries");
    let ids: Vec<&Value> = libraries
        .as_array()
        .unwrap()
        .iter()
        .map(|l| &l["id"])
        .collect();
    assert_eq!(
        ids,
        [&json!("none"), &Value::Null, &json!("soon"), &json!("late")]
    );
    assert_eq!(
        libraries[3],
        json!({ "id": "late", "name": "L", "type": "movies", "sort_order": 2 })
    );

    let list = get("profiles.list");
    assert_eq!(list["max_profiles"], 5);
    assert_eq!(list["profiles"].as_array().unwrap().len(), 4);
    assert_eq!(list["profiles"][0]["id"], "late");
    for name in ["profiles.create", "profiles.update"] {
        let profile = get(name);
        assert_eq!(
            (&profile["name"], &profile["has_pin"]),
            (&json!("Kids"), &json!(true))
        );
        assert_eq!(profile["allowed_library_ids"], json!(["b", null]));
        assert_eq!(profile["avatar"], Value::Null);
    }
}

#[test]
fn a_sign_in_gives_what_bale_reads() {
    let login = json!({ "access_token": "a", "refresh_token": "r", "expires_in": 3600,
        "user": { "id": "u", "username": "fox", "role": "USER", "email": SECRET } });
    let mut answer = json!({
        "password_login": false,
        "items": [
            { "id": "local", "mode": "credentials", "display_name": "Local" },
            { "id": "o", "mode": "oauth" },
            { "id": "p", "mode": "oauth", "display_name": "Second" },
            { "id": "d", "mode": "credentials", "display_name": "Directory" },
        ],
        "state": "not_configured", "cancel": true, "revision": SECRET,
        "device_code": "dc", "user_code": "4821", "verification_uri": "https://a", "expires_at": "soon", "interval": 5,
        "status": "Approved", "opened": true, "poll_after": 3, "profile_id": "p7", "tokens": login,
    });
    for (name, value) in login.as_object().unwrap() {
        answer[name] = value.clone();
    }
    let server = TestServer::start(move |_| reply(200, "application/json", &answer.to_string()));
    let get = |name| call(name, &server.base).ok().unwrap();

    assert_eq!(
        get("sign_in.providers"),
        // The first of its kind counts, with or without a name.
        json!({ "password_available": false, "provider_name": null, "directory_name": "Directory" })
    );
    let user = json!({ "id": "u", "username": "fox", "role": "user" });
    let tokens =
        json!({ "access_token": "a", "refresh_token": "r", "expires_in": 3600, "user": user });
    assert_eq!(get("sign_in.password"), tokens);
    // A renewal doesn't say whose login it is.
    assert_eq!(get("session.refresh").get("user"), None);
    assert_eq!(
        get("device.capability"),
        json!({ "state": "not_configured", "cancel": true, "opened_signal": null })
    );
    assert_eq!(
        get("device.start"),
        json!({ "device_code": "dc", "user_code": "4821", "verification_uri": "https://a", "verification_uri_complete": null,
            "expires_at": "soon", "expires_in": 3600, "interval": 5 })
    );
    assert_eq!(
        get("device.poll"),
        json!({ "status": "approved", "opened": true, "poll_after": 3, "profile_id": "p7", "profile_token": null, "tokens": tokens })
    );
    assert_eq!(get("device.cancel"), Value::Null);
}

#[test]
fn an_answer_without_a_body_is_none() {
    let server = TestServer::start(|_| Reply::status(204));
    for (name, ..) in calls() {
        let result = call(name, &server.base).ok().unwrap();
        let expected = match name {
            "sign_in.providers" => {
                json!({ "password_available": true, "provider_name": null, "directory_name": null })
            }
            "profiles.list" => json!({ "profiles": [], "max_profiles": null }),
            _ => Value::Null,
        };
        assert_eq!(result, expected, "{name}");
    }
}

#[test]
fn a_pin_is_right_only_with_a_proof() {
    for (answer, proof) in [
        (
            json!({ "valid": true, "profile_token": "proof" }),
            json!("proof"),
        ),
        (
            json!({ "valid": false, "profile_token": "proof" }),
            Value::Null,
        ),
        (json!({ "profile_token": "proof" }), Value::Null),
        (
            json!({ "valid": "true", "profile_token": "proof" }),
            Value::Null,
        ),
        (json!({ "valid": true, "profile_token": " " }), Value::Null),
        (json!({ "valid": true }), Value::Null),
    ] {
        let body = answer.to_string();
        let server = TestServer::start(move |_| reply(200, "application/json", &body));
        assert_eq!(
            call("profiles.verify_pin", &server.base).ok().unwrap(),
            proof
        );
    }
}

/// The renewal ends the session only on a refusal that the server meant (`SiloClient.RejectsRefresh`), so what some other
/// machine put under its number is told apart.
#[test]
fn only_the_servers_own_refusal_ends_the_login() {
    let blocked = r#"{ "title": "Blocked" }"#;
    for (status, content_type, body, unreadable) in [
        (400, "application/problem+json", "{}", false),
        (401, "application/json", "", false),
        (400, "text/html", "<html>", true),
        (401, "text/html", "<html>", true),
        (401, "application/json", "{", true),
        // The server never says 403 to a renewal; a proxy that blocks the request does.
        (403, "text/html", "<html>", true),
        (403, "application/json", "", true),
        (403, "application/json", "{}", true),
        (403, "application/problem+json", blocked, false),
    ] {
        let server = TestServer::start(move |_| reply(status, content_type, body));
        assert_eq!(
            refused_renewal(&server.base),
            (status, unreadable),
            "{body}"
        );
    }
}

/// Another host, where a renewal was sent on to, knows nothing about this login.
#[test]
fn another_hosts_refusal_does_not_end_the_login() {
    for status in [400, 401, 403] {
        let problem = r#"{ "title": "Sign in" }"#;
        let other = TestServer::start(move |_| reply(status, "application/problem+json", problem));
        let target = format!("{}/login", other.base);
        let server = TestServer::start(move |_| Reply::Full {
            status: 302,
            headers: vec![("location".into(), target.clone())],
            body: Vec::new(),
        });
        assert_eq!(refused_renewal(&server.base), (status, true));
    }
}

/// The status of a renewal's refusal, and whether it is somebody else's.
fn refused_renewal(server: &str) -> (u16, bool) {
    match call("session.refresh", server) {
        Err(ApiError::Refused(refusal)) => (refusal.status, refusal.unreadable),
        _ => panic!("not refused"),
    }
}

#[test]
fn no_failure_contains_a_secret() {
    // The server's own library repeats what it was sent when it refuses it.
    let refusal = json!({
        "type": "x/invalid", "title": "Invalid", "detail": "Look again", "status": 422,
        "errors": [{ "location": "body.pin", "value": SECRET }], "access_token": SECRET,
    });
    let refusal = refusal.to_string();
    let broken = format!("{{\"access_token\": \"{SECRET}\", \"refresh_token\": {SECRET}");
    let page = format!("<p>{SECRET}</p>");
    for (name, .., reads) in calls() {
        for status in [400, 401, 403, 404, 422, 500, 418] {
            for (content_type, body) in [
                ("application/problem+json", refusal.clone()),
                ("application/json", broken.clone()),
                ("text/html", page.clone()),
            ] {
                let server = TestServer::start(move |_| reply(status, content_type, &body));
                assert_harmless(name, call(name, &server.base));
            }
        }
        for (content_type, body) in [
            ("application/json", broken.clone()),
            ("text/html", page.clone()),
        ] {
            let server = TestServer::start(move |_| reply(200, content_type, &body));
            let result = call(name, &server.base);
            if reads {
                assert_harmless(name, result);
            } else {
                assert!(result.is_ok(), "{name}");
            }
        }
        let server = TestServer::start(|_| Reply::Drop);
        assert_harmless(name, call(name, &server.base));
    }
}

fn assert_harmless(name: &str, result: Result<Value, ApiError>) {
    let Err(error) = result else {
        panic!("{name} did not fail");
    };
    assert!(!format!("{error:?}").contains(SECRET), "{name}");
}
