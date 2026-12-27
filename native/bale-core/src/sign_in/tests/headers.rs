use super::*;

fn names_and_values(headers: Headers) -> Vec<String> {
    let lines = headers
        .iter()
        .map(|(name, value)| format!("{name}: {value}"));
    lines.collect()
}

#[test]
fn a_request_names_the_device_then_the_login_and_the_profile() {
    let sign_in = login(is_never_asked);
    sign_in.use_profile(Some("viewer".into()), Some("proof".into()));
    let viewer = ActingAs::Viewer(sign_in.known().viewer);
    let all = [
        "X-Silo-Device-Id: device",
        "Authorization: Bearer old",
        "X-Profile-Id: viewer",
        "X-Profile-Token: proof",
    ];
    let sent = |acting: &ActingAs| {
        names_and_values(sign_in.headers(acting, &Stop::default(), None).unwrap())
    };
    assert_eq!(sent(&ActingAs::Current), all);
    assert_eq!(sent(&viewer), all);
    // The household's list doesn't name the profile, which may be deleted, but keeps the proof of its PIN.
    assert_eq!(sent(&ActingAs::Household), [all[0], all[1], all[3]]);
}

#[test]
fn a_blank_profile_or_proof_is_not_named() {
    let sign_in = login(is_never_asked);
    for (profile, proof) in [(Some(" "), Some("")), (None, Some("\t")), (Some(""), None)] {
        sign_in.use_profile(profile.map(Into::into), proof.map(Into::into));
        assert_eq!(sent(&sign_in, None).unwrap().len(), 2);
    }
    sign_in.use_profile(None, Some("proof".into()));
    let lines = names_and_values(sent(&sign_in, None).unwrap());
    assert_eq!(lines[2..], ["X-Profile-Token: proof"]);
}

#[test]
fn without_a_token_a_request_names_only_the_device() {
    let sign_in = login(is_never_asked);
    sign_in.sign_in(Fresh {
        profile: Some("viewer".into()),
        ..Fresh::default()
    });
    assert_eq!(sent(&sign_in, None).unwrap(), *sign_in.device());
    sign_in.sign_in(Fresh {
        tokens: Tokens {
            access_token: Some(String::new()),
            ..Tokens::default()
        },
        ..Fresh::default()
    });
    assert_eq!(sent(&sign_in, None).unwrap(), *sign_in.device());
    sign_in.forget();
    assert_eq!(sent(&sign_in, None).unwrap(), *sign_in.device());
}

#[test]
fn a_renewal_and_a_device_code_carry_no_login() {
    for path in [
        "/api/v2/auth/refresh",
        "/silo/api/v2/auth/refresh",
        "/silo/api/v2/auth/device/poll",
    ] {
        assert!(is_without_login(path), "{path}");
    }
    for path in [
        "/api/v2/profiles",
        "/api/v2/auth/login",
        "/api/v2/auth/logout",
    ] {
        assert!(!is_without_login(path), "{path}");
    }
}

/// A play belongs to the viewer who started it, also when that viewer comes back.
#[test]
fn a_request_for_a_viewer_is_not_sent_once_somebody_else_acts() {
    let changes: [fn(&SignIn); 4] = [
        |login| login.use_profile(Some("other".into()), None),
        |login| login.use_profile(Some("profile".into()), None),
        |login| login.restore(saved()),
        |login| login.forget(),
    ];
    for change in changes {
        let sign_in = login(is_never_asked);
        let viewer = ActingAs::Viewer(sign_in.known().viewer);
        assert!(sign_in.check(&viewer).is_ok());
        change(&sign_in);
        for rejected in [None, Some("another")] {
            let headers = sign_in.headers(&viewer, &Stop::default(), rejected);
            // Nobody is signed in any more: there is nothing left that must not be sent.
            let is_anonymous = rejected.is_some() && held(&sign_in).0.is_none();
            match headers {
                Ok(headers) => assert!(is_anonymous && token(&headers).is_none()),
                Err(why) => assert!(matches!(why, NoLogin::OtherViewer)),
            }
        }
    }
}

#[test]
fn a_token_is_found_whatever_the_case_of_its_names() {
    let headers = |name: &str, value: &str| vec![(name.to_owned(), value.to_owned())];
    assert_eq!(token(&headers("authorization", "bearer a b")), Some("a b"));
    assert_eq!(token(&headers("Authorization", "Basic abc")), None);
    assert_eq!(token(&headers("Authorization", "Bearer")), None);
    assert_eq!(token(&headers("X-Other", "Bearer abc")), None);
}
