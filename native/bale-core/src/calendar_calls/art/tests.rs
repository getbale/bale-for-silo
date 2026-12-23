use super::*;
use crate::api::Stop;
use crate::landing_calls::tests::{api, ok};
use crate::settings_calls::tests::arguments;
use crate::test_http::{Reply, TestServer};
use serde_json::{Value, json};

const HOST: &str = "https://art.example/";

fn address(name: &str) -> Option<Address> {
    Resolver::new("https://s").resolve(Some(&format!("{HOST}{name}")))
}

fn card(change: Value) -> ArtCard {
    let mut json = json!({
        "id": "e", "type": "episode", "series_id": " s ", "watched": false, "poster": format!("{HOST}poster"),
    });
    let changes = change.as_object().unwrap().clone();
    json.as_object_mut().unwrap().extend(changes);
    arguments(json)
}

fn rules(episode_images: &str, title_art: Option<bool>) -> ArtRules {
    let widths = arguments(json!({ "poster": 1, "backdrop": 640, "logo": 300, "still": 2 }));
    let settings = json!({ "title_art": title_art, "episode_images": episode_images });
    ArtRules::new(&widths, arguments(settings))
}

/// The art as `kind name`, with the poster behind a logo.
fn text(art: &CardArt) -> String {
    let name = |address: &Address| address.url().trim_start_matches(HOST).to_owned();
    let art_text = art.art.as_ref().map_or("none".into(), |art| {
        let poster = art
            .poster
            .as_ref()
            .map(|poster| format!(" over {}", name(poster)));
        format!(
            "{} {}{}",
            art.kind.name(),
            name(&art.address),
            poster.unwrap_or_default()
        )
    });
    if art.stand_in {
        format!("{art_text}?")
    } else {
        art_text
    }
}

/// Chooses with these details, None for one that can't be read; and what was looked up.
fn chosen(
    card: &ArtCard,
    rules: &ArtRules,
    episode: Option<Detail>,
    title: Option<Detail>,
) -> (String, Vec<String>) {
    let asked = std::cell::RefCell::new(Vec::new());
    let art = choose(card, rules, |lookup| {
        asked.borrow_mut().push(lookup.id.clone());
        Ok::<_, ()>(match lookup.part {
            Part::Episode => episode.clone(),
            Part::Title { .. } => title.clone(),
        })
    });
    (text(&art.unwrap()), asked.into_inner())
}

fn episode(still: bool, wide: bool, started: Option<bool>) -> Detail {
    Detail {
        still: address("still").filter(|_| still),
        wide: address("series").filter(|_| wide),
        started,
        logo: None,
    }
}

fn title(wide: bool, logo: bool) -> Detail {
    Detail {
        wide: address("wide").filter(|_| wide),
        logo: address("logo").filter(|_| logo),
        ..Detail::default()
    }
}

#[test]
fn an_episode_shows_its_still_then_its_series_art_then_the_poster() {
    let show = rules("show", Some(true));
    let of = |own: Detail, series: Detail| chosen(&card(json!({})), &show, Some(own), Some(series));
    let nothing = || title(false, false);
    for (own, series, expected, asked) in [
        (
            episode(true, true, None),
            title(true, true),
            "still still",
            vec!["e"],
        ),
        (
            episode(true, true, Some(false)),
            title(true, true),
            "still still",
            vec!["e"],
        ),
        (
            episode(false, true, None),
            title(true, true),
            "wide series",
            vec!["e"],
        ),
        (
            episode(false, false, None),
            title(true, true),
            "wide wide",
            vec!["e", "s"],
        ),
        (
            episode(false, false, None),
            title(false, true),
            "logo logo over poster",
            vec!["e", "s"],
        ),
        (
            episode(false, false, None),
            nothing(),
            "poster poster",
            vec!["e", "s"],
        ),
    ] {
        let (art, lookups) = of(own, series);
        assert_eq!(
            (art.as_str(), lookups),
            (expected, asked.into_iter().map(str::to_owned).collect())
        );
    }
    // No title art: the poster itself.
    let plain = rules("show", Some(false));
    let (art, _) = chosen(
        &card(json!({})),
        &plain,
        Some(Detail::default()),
        Some(title(false, true)),
    );
    assert_eq!(art, "poster poster");
    // Until the setting is known it shows.
    let unknown = rules("unknown", None);
    let (art, _) = chosen(
        &card(json!({ "poster": null })),
        &unknown,
        Some(Detail::default()),
        Some(title(false, true)),
    );
    assert_eq!(art, "logo logo");
}

#[test]
fn a_protected_still_shows_only_once_the_episode_was_started() {
    let hide = rules("hide_unwatched", Some(true));
    let own = |started| Some(episode(true, false, started));
    let series = || Some(title(true, false));
    // Not watched by the calendar: the still isn't even read.
    let (art, asked) = chosen(&card(json!({})), &hide, own(Some(true)), series());
    assert_eq!((art.as_str(), asked.len()), ("wide wide", 1));
    let watched = card(json!({ "watched": true }));
    for (started, expected) in [
        (Some(true), "still still"),
        (None, "still still"),
        (Some(false), "wide wide"),
    ] {
        assert_eq!(
            chosen(&watched, &hide, own(started), series()).0,
            expected,
            "{started:?}"
        );
    }
}

#[test]
fn what_cannot_be_read_leaves_a_stand_in() {
    let show = rules("show", Some(true));
    let of = |own, series| chosen(&card(json!({})), &show, own, series).0;
    assert_eq!(of(None, Some(title(true, false))), "wide wide?");
    assert_eq!(of(None, None), "poster poster?");
    assert_eq!(of(Some(Detail::default()), None), "poster poster?");
    let bare = card(json!({ "type": "movie", "poster": null }));
    assert_eq!(chosen(&bare, &show, None, None).0, "none?");
}

#[test]
fn only_what_names_a_title_is_looked_up() {
    let show = rules("show", Some(true));
    let asked = |change: Value| {
        let all = (Some(Detail::default()), Some(Detail::default()));
        chosen(&card(change), &show, all.0, all.1).1
    };
    assert_eq!(asked(json!({ "type": "season_premiere" })), ["s"]);
    assert_eq!(asked(json!({ "type": "movie" })), ["e"]);
    assert_eq!(asked(json!({ "series_id": " " })), ["e"]);
    assert_eq!(
        asked(json!({ "type": "season_premiere", "series_id": null })),
        [""; 0]
    );
    assert_eq!(asked(json!({ "type": "special" })), [""; 0]);
}

#[test]
fn a_detail_gives_the_pictures_of_its_own_kind() {
    let detail = |json: Value, part: Part| {
        let answer = read_answer(json.to_string().as_bytes()).unwrap();
        Detail::of(&answer, part, &Resolver::new("https://art.example"))
    };
    let own = |change: Value| {
        let mut json = json!({
            "type": "episode", "poster_url": "/still", "backdrop_url": "/back", "series_backdrop_url": "/series", "logo_url": "/logo",
        });
        json.as_object_mut()
            .unwrap()
            .extend(change.as_object().unwrap().clone());
        detail(json, Part::Episode)
    };
    let still = |change: Value| own(change).still.map(|still| still.url().to_owned());
    // An older detail doesn't say that its poster is the still.
    assert_eq!(own(json!({})), episode(true, true, None));
    assert_eq!(still(json!({ "poster_is_episode_still": false })), None);
    assert_eq!(
        still(json!({ "poster_is_episode_still": false, "backdrop_is_episode_still": true }))
            .unwrap(),
        "https://art.example/back"
    );
    assert_eq!(
        still(json!({ "backdrop_url": null, "backdrop_is_episode_still": true })).unwrap(),
        "https://art.example/still"
    );
    assert_eq!(own(json!({ "type": "Episode" })), Detail::default());

    let started = |change: Value| own(change).started;
    assert_eq!(
        started(json!({ "user_data": { "played": false }, "user_state": { "played": true } })),
        Some(false)
    );
    assert_eq!(
        started(json!({ "user_state": { "played": true } })),
        Some(true)
    );
    assert_eq!(
        started(json!({ "user_data": { "is_in_progress": true } })),
        Some(true)
    );
    assert_eq!(
        started(json!({ "user_data": {}, "position_seconds": 0.5 })),
        Some(true)
    );
    assert_eq!(
        started(json!({ "user_data": { "position_seconds": 0 }, "position_seconds": 5 })),
        Some(false)
    );

    let title = detail(
        json!({ "type": "series", "poster_url": "/still", "backdrop_url": "/wide", "logo_url": "/logo" }),
        Part::Title { logo_width: 1 },
    );
    assert_eq!(title, self::title(true, true));
}

#[test]
fn the_call_asks_for_the_widths_of_the_card_and_a_missing_title_is_an_answer() {
    let server = TestServer::start(|request| match request.path() {
        "/api/v2/catalog/items/e%2F1" => ok(json!({ "type": "episode" })),
        _ => Reply::status(404),
    });
    let stop = Stop::default();
    let memory = ArtMemory::default();
    let ask = |settings: Value| {
        let arguments = arguments(json!({
            "card": card(json!({ "id": "e/1" })), "settings": settings,
            "widths": { "poster": 1, "backdrop": 640, "logo": 300, "still": 2 },
        }));
        art(api(&server, &stop), &memory, &arguments)
    };
    let answer = ask(json!({ "title_art": true, "episode_images": "show" })).unwrap();
    assert_eq!(text(&answer), "poster poster");
    let targets: Vec<_> = server
        .requests()
        .into_iter()
        .map(|request| request.target)
        .collect();
    assert_eq!(
        targets,
        [
            "/api/v2/catalog/items/e%2F1?backdrop_width=640&poster_width=640",
            "/api/v2/catalog/items/s?backdrop_width=640&logo_width=300",
        ]
    );
    ask(json!({ "title_art": false, "episode_images": "show" })).unwrap();
    assert_eq!(server.requests().len(), 2, "both answers are remembered");
}

#[test]
fn a_refused_login_ends_the_call_and_other_failures_do_not() {
    for (status, body, expected) in [
        (401, "{}", None),
        (403, "{}", Some("poster poster?")),
        (500, "", Some("poster poster?")),
        (200, "", Some("poster poster?")),
        (200, "{", Some("poster poster?")),
        (200, "null", Some("poster poster")),
        (404, "", Some("poster poster")),
    ] {
        let server = TestServer::start(move |_| Reply::Full {
            status,
            headers: Vec::new(),
            body: body.into(),
        });
        let arguments = arguments(json!({
            "card": card(json!({})), "settings": { "title_art": true, "episode_images": "show" },
            "widths": { "poster": 1, "backdrop": 640, "logo": 300, "still": 2 },
        }));
        let answer = art(
            api(&server, &Stop::default()),
            &ArtMemory::default(),
            &arguments,
        );
        match expected {
            Some(expected) => assert_eq!(text(&answer.unwrap()), expected, "{status} {body}"),
            None => assert!(answer.unwrap_err().is_login_rejected()),
        }
    }
}
