//! What each page starts with, and what is told apart of it.

use serde_json::json;

use super::super::target::{Facts, Needs};
use super::*;
use crate::grid_page::source::Source;
use crate::host::Start;
use crate::sign_in_page::Sample;

fn every_page() -> Vec<Target> {
    let is_sample = false;
    vec![
        Target::Shell,
        Target::Grid {
            source: Source::History {},
            keeps_choices: false,
        },
        Target::Person { id: "7".to_owned() },
        Target::Search,
        Target::Calendar,
        Target::Home,
        Target::Recommended {
            library_id: "films".to_owned(),
            title: "Films".to_owned(),
            media_scope: None,
        },
        Target::ForYou,
        Target::Requests { is_sample },
        Target::RequestTitle {
            media_type: "movie".to_owned(),
            tmdb_id: 7,
        },
        title("film"),
        who_is_watching(),
        Target::ProfileEditor {
            profile: None,
            is_sample,
        },
        Target::ProfilePicture {
            profile: None,
            is_sample,
        },
        Target::Settings,
        Target::HomeSections,
        Target::Accounts { is_sample },
        Target::ChangeAccount { is_sample },
        Target::sign_in(Opens::Address, false),
    ]
}

/// The kinds of the pages for which this holds.
fn kinds(holds: impl Fn(&Target) -> bool) -> Vec<String> {
    let pages = every_page().into_iter().filter(holds);
    pages.map(|page| page.kind().into_owned()).collect()
}

#[test]
fn the_debug_server_tells_the_pages_apart() {
    let names = [
        "shell",
        "grid",
        "person",
        "search",
        "calendar",
        "home",
        "recommended",
        "foryou",
        "requests",
        "request-title type=movie tmdb=7",
        "title",
        "profiles",
        "profile-editor",
        "profile-picture",
        "settings",
        "home-sections",
        "accounts",
        "change-account",
        "sign-in",
    ];
    assert_eq!(kinds(|_| true), names);
}

#[test]
fn some_pages_differ() {
    let own_bar = [
        "profiles",
        "profile-editor",
        "profile-picture",
        "change-account",
        "sign-in",
    ];
    assert_eq!(kinds(Target::has_own_bar), own_bar);
    let mut places_focus = vec!["search", "calendar"];
    places_focus.extend(own_bar);
    assert_eq!(kinds(Target::places_focus), places_focus);
    let nobodys = ["accounts", "change-account", "sign-in"];
    assert_eq!(kinds(Target::is_nobodys), nobodys);
    assert_eq!(kinds(Target::covers_at_once), ["settings"]);
    let art = ["calendar", "home", "title", "home-sections"];
    assert_eq!(kinds(Target::reads_art), art);
    assert_eq!(kinds(|page| !page.has_gradient()), ["shell", "title"]);
    assert!(kinds(Target::is_sample).is_empty());
}

#[test]
fn some_need_what_only_the_host_knows() {
    let needs: Vec<_> = every_page().iter().filter_map(Target::needs).collect();
    let requests = || Needs::Requests;
    let wanted = [Needs::Shell, Needs::Calendar, requests(), requests()];
    assert_eq!(needs, wanted);
    let names: Vec<_> = needs.iter().map(|needs| json!(needs)).collect();
    let of = |of: &str| json!({ "of": of });
    assert_eq!(names[..3], [of("shell"), of("calendar"), of("requests")]);
}

#[test]
fn the_pages_start_with_what_opened_them_and_with_the_hosts_facts() {
    let facts = Facts {
        filter: Some("{}".to_owned()),
        preserve: true,
        languages: vec!["de".to_owned()],
        requests_viewer: 3,
        name: "Sam".to_owned(),
        server: "Home server".to_owned(),
        picture: None,
    };
    let start = |target: &Target| target.start(Some("sam"), facts.clone());

    let Start::Shell(shell) = start(&Target::Shell) else {
        panic!("not the shell");
    };
    assert_eq!(shell.profile.as_deref(), Some("sam"));
    assert_eq!((&*shell.name, &*shell.server), ("Sam", "Home server"));

    let library = Target::of_root(Root::Grid {
        source: Source::History {},
    });
    let Start::Grid(grid) = start(&library) else {
        panic!("not a grid");
    };
    assert_eq!((&*grid.viewer, grid.preserve), ("sam", true));
    assert_eq!(grid.filter.as_deref(), Some("{}"));

    let Start::Calendar(calendar) = start(&Target::Calendar) else {
        panic!("not the Calendar");
    };
    assert_eq!(calendar.languages, ["de"]);
    let Start::Requests(requests) = start(&Target::Requests { is_sample: false }) else {
        panic!("not Requests");
    };
    assert!(requests.viewer == 3 && !requests.is_sample);

    let series = Target::Title(Title {
        id: "series".to_owned(),
        kind: Some("series".to_owned()),
        season: Some(2),
        episode: Some("episode".to_owned()),
        library: Some("shows".to_owned()),
        is_similar: true,
    });
    let Start::Title(series) = start(&series) else {
        panic!("not a title");
    };
    assert_eq!((&*series.id, series.season), ("series", Some(2)));
    assert_eq!(series.episode.as_deref(), Some("episode"));
    assert_eq!(series.library.as_deref(), Some("shows"));

    let sign_in = Target::SignIn {
        opens: Opens::Address,
        chooses: true,
        sample: Some(Sample::Code),
    };
    assert!(sign_in.is_sample_connection() && !sign_in.is_sample_household());
    let Start::SignIn(sign_in) = start(&sign_in) else {
        panic!("not sign-in");
    };
    assert_eq!(sign_in.sample, Some(Sample::Code));
}

/// What a page asks of the host itself stays the host's.
#[test]
fn the_host_keeps_what_leads_nowhere() {
    let url = "https://home".to_owned();
    let requests = [
        Request::PreparePlayer,
        Request::Link { url },
        Request::FocusPage,
        Request::OpenAgain,
        Request::FindServers { on: true },
    ];
    for request in &requests {
        assert!(!Navigation::takes(request), "{request:?}");
    }
}
