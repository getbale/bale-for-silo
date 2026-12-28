//! What goes out before Home is there.

use bale_core::api::Stop;
use bale_core::artwork_settings::ArtworkSettings;
use bale_core::landing_calls::{HomeArguments, home_for_a_page};
use bale_core::page_calls::Widths;
use bale_core::saved_servers::to_base_url;
use bale_core::test_http::Reply;

use super::*;
use crate::navigation::target::Target;

const CONTRACT: &str = "/api/v2/settings/contract/capabilities";
const SECTIONS: &str = "/api/v2/home/sections";
const BADGES: &str = "/api/v2/settings/overlay-config";

/// A server with an empty Home that knows every setting.
fn server(request: &Request) -> Reply {
    match request.path() {
        CONTRACT => home::json(&json!({
            "api_version": 1, "manifest_revision": 17, "supports_batched_effective": true
        })),
        path if path.starts_with("/api/v2/home/") || path.starts_with("/api/v2/settings/") => {
            home::json(&json!({}))
        }
        _ => Reply::status(404),
    }
}

impl Home {
    fn paths(&self) -> Vec<String> {
        let requests = self.server.requests();
        let paths = requests.iter().map(|it| it.path().to_owned());
        // Which version the server has is asked beside this.
        paths.filter(|path| path != "/api/v2/system/info").collect()
    }

    fn count(&self, path: &str) -> usize {
        self.paths().iter().filter(|asked| *asked == path).count()
    }

    fn chooses(&self, id: &str) {
        let profile = Viewer {
            id: id.into(),
            name: id.into(),
            picture: None,
        };
        let proof = None;
        let done = self.does(Call::OpenProfile { profile, proof });
        assert!(done.is_done());
    }

    /// Home comes on screen, and reads.
    fn home_reads(&self) {
        let session = self.client();
        let arguments = HomeArguments {
            widths: Widths::TV,
            known: ArtworkSettings::default(),
            shown: None,
        };
        let read = session.with_login(&Stop::default(), |api| {
            home_for_a_page(api, &session.memory, &arguments)
        });
        read.unwrap();
    }
}

#[test]
fn while_nobody_is_chosen_only_what_needs_no_profile_is_asked_for() {
    let home = Home::signed_in(server);
    home.does(Call::UseProfile { id: None });
    let done = home.does(Call::PrepareHome).rest();
    assert!(done.says("Early, what the settings are: read"));
    assert_eq!(home.paths(), [CONTRACT]);
    assert!(home.does(Call::ReadHome).later.is_none(), "nobody acts");
    // Again for the next choice: it is known.
    home.does(Call::PrepareHome).rest();
    assert_eq!(home.paths(), [CONTRACT]);
}

#[test]
fn home_takes_what_was_read_when_the_profile_was_chosen() {
    let home = Home::signed_in(server);
    home.does(Call::PrepareHome).rest();
    home.chooses("p2");
    let done = home.does(Call::ReadHome).rest();
    assert!(done.says("Early, Home's rows: read"));
    let asked = home.paths().len();
    assert_eq!(
        asked, 6,
        "each of Home's requests once, and two for the badges"
    );
    assert_eq!(home.count(BADGES), 1);
    assert!(home.client().memory.look.known().1.badges.is_some());
    for target in [Target::Shell, Target::Home] {
        page_comes(&target, &home.client());
    }
    home.home_reads();
    assert_eq!(home.paths().len(), asked);
}

#[test]
fn how_many_cards_a_row_may_have_is_kept_for_the_next_login() {
    use bale_core::app_storage::server::{keep_row_limit, row_limit};
    let home = Home::signed_in(server);
    let address = to_base_url(&home.address);
    keep_row_limit(home.stores(), &address, 30).unwrap();
    home.does(Call::ReadHome).rest();
    let with_limit = |request: &Request| request.target.contains("item_limit=20");
    assert!(home.server.requests().iter().any(with_limit));
    // This server has no limit any more.
    assert_eq!(home.count(SECTIONS), 2);
    assert!(matches!(row_limit(home.stores(), &address), Ok(Some(0))));
    home.does(Call::ReadHome).rest();
    assert_eq!(home.count(SECTIONS), 3);
}

#[test]
fn a_page_that_comes_before_home_may_change_it() {
    let home = Home::signed_in(server);
    home.does(Call::ReadHome).rest();
    page_comes(&Target::Settings, &home.client());
    home.home_reads();
    assert_eq!(home.count(SECTIONS), 2);
}

#[test]
fn a_profile_that_is_chosen_again_is_asked_about_again() {
    let home = Home::signed_in(server);
    home.does(Call::ReadHome).rest();
    home.does(Call::CloseProfile);
    home.chooses("p1");
    home.does(Call::ReadHome).rest();
    assert_eq!(home.count(SECTIONS), 2);
    home.home_reads();
    assert_eq!(home.count(SECTIONS), 2);
}

#[test]
fn a_failure_is_only_noted_until_home_shows_it() {
    let home = Home::signed_in(silent);
    let done = home.does(Call::ReadHome).rest();
    assert!(done.is_done() && done.says("Early, Home's rows: refused with 404"));
    // The viewer left before the request went out.
    let late = home.does(Call::ReadHome);
    home.does(Call::CloseProfile);
    assert!(late.rest().notes.is_empty());
}

#[test]
fn without_a_login_nothing_is_asked() {
    let home = Home::new(silent);
    for call in [Call::PrepareHome, Call::ReadHome] {
        let done = home.does(call);
        assert!(done.is_done() && done.later.is_none());
    }
}
