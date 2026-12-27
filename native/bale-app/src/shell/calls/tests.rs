use bale_core::account_calls::profiles::UserLibrary;
use bale_core::api::Stop;
use bale_core::app_storage::memory;
use bale_core::test_http::{Reply, TestServer};
use serde_json::{Value, json};

use super::*;
use crate::page::Call as _;
use crate::test_visit::saved::account;

fn json_reply(body: &Value) -> Reply {
    Reply::Full {
        status: 200,
        headers: vec![("content-type".into(), "application/json".into())],
        body: body.to_string().into_bytes(),
    }
}

fn tabs() -> Vec<LibraryTab> {
    let library = |id: &str, kind: &str| UserLibrary {
        id: Some(id.into()),
        name: None,
        kind: Some(kind.into()),
        sort_order: None,
    };
    library_tabs(vec![library("films", "movies"), library("shows", "series")])
}

#[test]
fn a_tabs_library_is_kept_for_the_account_and_the_profile() {
    let stores = memory::open();
    let sam = account("sam", "first", 1);
    keep(&stores, &sam, Some("one"), LibraryType::Movies, "kids").unwrap();
    let read = |account, profile| chosen(&stores, account, Some(profile), &tabs()).unwrap();
    let kept = Chosen::from([(LibraryType::Movies, "kids".to_owned())]);
    assert_eq!(read(&sam, "one"), kept);
    assert!(read(&sam, "two").is_empty());
    let robin = account("robin", "first", 1);
    assert!(read(&robin, "one").is_empty());
}

/// What a server that says this of its colour leaves in the store, asked `times` times, and the requests it got.
fn accent_kept(stores: &Stores, answer: Value, times: usize) -> (Option<String>, usize) {
    let server = TestServer::start(move |request| {
        assert_eq!(request.path(), "/api/v2/theme/branding");
        // It tells everyone, so it hears nothing of who asks.
        let mut headers = request.headers.iter();
        assert!(!headers.any(|(name, _)| name.eq_ignore_ascii_case("authorization")));
        json_reply(&answer)
    });
    let stop = Stop::default();
    let login = [("authorization".to_owned(), "Bearer t".to_owned())];
    let api = Api {
        server: &server.base,
        headers: &login,
        stop: &stop,
    };
    for _ in 0..times {
        read_accent(api, stores).unwrap();
    }
    let kept = server::accent(stores, &server.base).unwrap();
    (kept, server.requests().len())
}

#[test]
fn the_servers_colour_is_read_once_and_kept() {
    let stores = memory::open();
    let blue = json!({ "accent_color": "#80c0ff" });
    assert_eq!(accent_kept(&stores, blue, 2), (Some("#80c0ff".into()), 1));
    // It has none: that is kept too.
    let plain = json!({ "server_name": "Cinema" });
    assert_eq!(accent_kept(&stores, plain, 2), (Some(String::new()), 1));
    // It doesn't say, and is asked again when Bale starts the next time.
    assert_eq!(accent_kept(&stores, Value::Null, 2), (None, 1));
}

#[test]
fn a_colour_that_is_known_is_not_asked_for() {
    let stores = memory::open();
    let server = TestServer::start(|_| panic!("nothing is asked"));
    server::keep_accent(&stores, &server.base, None).unwrap();
    let stop = Stop::default();
    let api = Api {
        server: &server.base,
        headers: &[],
        stop: &stop,
    };
    read_accent(api, &stores).unwrap();
    assert!(server.requests().is_empty());
}

#[test]
fn a_choice_and_the_tabs_outlive_the_visit_and_the_rest_ends_with_it() {
    let libraries = Call::Libraries { profile: None };
    let keeps = Call::KeepLibrary {
        profile: None,
        tab: LibraryType::Movies,
        library: "kids".into(),
    };
    let probe = Call::HasCollections {
        library: "kids".into(),
    };
    let requests = Call::Requests { viewer: 1 };
    let outlives = |call: &Call| (call.outlives_the_visit(), call.ends_with_the_page());
    assert_eq!(outlives(&libraries), (true, true));
    assert_eq!(outlives(&Call::Profiles), (true, true));
    assert_eq!(outlives(&keeps), (true, false));
    for look in [
        Call::Ratings,
        Call::Badges { has_profile: true },
        Call::ServerAccent,
    ] {
        assert_eq!(outlives(&look), (true, true));
    }
    assert_eq!(outlives(&probe), (false, false));
    assert_eq!(outlives(&requests), (false, false));
    // Only the question about requests takes the place of the one before it.
    assert_eq!(requests.group(), Some(REQUESTS));
    assert_eq!(probe.group(), None);
}

#[test]
fn the_log_gets_the_servers_words_about_requests_and_ratings() {
    let report = |call: Call, answer: Value| {
        let server = TestServer::start(move |_| json_reply(&answer));
        let stop = Stop::default();
        let api = Api {
            server: &server.base,
            headers: &[],
            stop: &stop,
        };
        let answer = call.make(api, &Memory::default()).unwrap();
        call.report(&answer)
    };
    let refused = json!({ "requests_enabled": true, "allowed": false, "state": "available" });
    assert_eq!(
        report(Call::Requests { viewer: 1 }, refused).unwrap(),
        "enabled=false, requests_enabled=true, allowed=false, state=available, follow_supported=null, remove_failed_supported=null"
    );
    let sources = json!([{ "source": "imdb" }, { "source": "rt_critic" }]);
    let ratings = |state| json!({ "state": state, "sources": sources });
    let shown = report(Call::Ratings, ratings("available"));
    assert_eq!(shown.unwrap(), "imdb,rt_critic");
    assert_eq!(report(Call::Ratings, ratings("disabled")).unwrap(), "none");
    let collections = Call::HasCollections {
        library: "7".into(),
    };
    assert!(report(collections, json!({ "items": [] })).is_none());
}
