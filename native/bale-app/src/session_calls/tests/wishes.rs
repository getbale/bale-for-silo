//! What the pages on screen want of the session.

use std::sync::Arc;

use bale_core::api::Stop;
use bale_core::api_session::ApiSession;
use bale_core::app_session::preview;
use bale_core::app_storage::{device, server};
use bale_core::server_probe::Branding;

use super::*;
use crate::host::{Request as Wish, Setting};
use crate::navigation::target::Target;

struct Page {
    target: Target,
    session: Arc<ApiSession>,
    is_on_screen: bool,
    is_current: bool,
    stop: Arc<Stop>,
}

impl Page {
    fn new(target: Target, home: &Home) -> Self {
        let session = home.app().client();
        Self {
            target,
            session: session.unwrap_or_else(|| Arc::new(ApiSession::of_nobody())),
            is_on_screen: true,
            is_current: true,
            stop: Arc::default(),
        }
    }

    fn wants(&self, wish: &Wish, home: &Home) -> Option<Done> {
        let from = From {
            page: 4,
            target: &self.target,
            session: &self.session,
            is_on_screen: self.is_on_screen,
            is_current: self.is_current,
            stop: &self.stop,
        };
        does(wish, &from, &home.sessions)
    }
}

fn who_is_watching(home: &Home) -> Page {
    Page::new(Target::who_is_watching(false, None), home)
}

fn sign_in(home: &Home) -> Page {
    Page::new(Target::ChangeAccount { is_sample: false }, home)
}

fn named(request: &Request) -> bale_core::test_http::Reply {
    if request.path().ends_with("/account/me") || request.path().ends_with("/users/me") {
        return home::json(&json!({ "id": "u-alex", "username": "alexandra", "role": "user" }));
    }
    silent(request)
}

/// The names that the page is told.
fn names(done: &Done) -> Vec<Option<&str>> {
    fn name((page, told): &(u64, Told)) -> Option<&str> {
        match (page, told) {
            (4, Told::Account { username }) => username.as_deref(),
            other => panic!("{other:?}"),
        }
    }
    done.tells.iter().map(name).collect()
}

fn saved_name(home: &Home) -> Option<String> {
    home.app().list.state().accounts[0].username.clone()
}

#[test]
fn the_accounts_name_is_read_and_kept() {
    for target in [Target::Settings, Target::who_is_watching(false, None)] {
        let home = Home::signed_in(named);
        let page = Page::new(target, &home);
        let done = page.wants(&Wish::ReadAccount, &home).unwrap();
        assert!(done.tells.is_empty(), "the server is asked first");
        assert_eq!(names(&done.rest()), [Some("alexandra")]);
        assert_eq!(saved_name(&home).as_deref(), Some("alexandra"));
    }
}

#[test]
fn a_name_that_comes_too_late_changes_nothing() {
    let read = |change: &dyn Fn(&Home, &Page)| {
        let home = Home::signed_in(named);
        let page = Page::new(Target::Settings, &home);
        let done = page.wants(&Wish::ReadAccount, &home).unwrap();
        change(&home, &page);
        let done = done.rest();
        (names(&done).len(), saved_name(&home))
    };
    let unchanged = (0, Some("alex".to_owned()));
    let closed = read(&|_, page| page.stop.stop());
    let other_profile = read(&|home, _| home.app().use_profile(Some("p2".into())).unwrap());
    let other_login = read(&|home, _| _ = home.connect());
    assert_eq!(
        [closed, other_profile, other_login],
        [(); 3].map(|()| unchanged.clone())
    );
}

#[test]
fn whos_watching_is_the_accounts_whichever_profile_is_open() {
    let home = Home::signed_in(named);
    let done = who_is_watching(&home)
        .wants(&Wish::ReadAccount, &home)
        .unwrap();
    home.app().use_profile(None).unwrap();
    assert_eq!(names(&done.rest()), [Some("alexandra")]);
}

#[test]
fn a_page_stays_without_the_name_when_the_server_doesnt_say_it() {
    let home = Home::signed_in(silent);
    let page = who_is_watching(&home);
    let done = page.wants(&Wish::ReadAccount, &home).unwrap().rest();
    assert!(done.tells.is_empty() && done.says("Account name: refused with 404"));
}

#[test]
fn only_the_page_on_screen_and_of_this_viewer_changes_the_session() {
    let home = Home::signed_in(silent);
    let deleted = Wish::ProfileDeleted { id: "p1".into() };
    let mut page = who_is_watching(&home);
    page.is_on_screen = false;
    page.wants(&deleted, &home).unwrap();
    page.is_on_screen = true;
    page.is_current = false;
    page.wants(&deleted, &home).unwrap();
    let made_up = Target::ProfileEditor {
        profile: None,
        is_sample: true,
    };
    Page::new(made_up, &home).wants(&deleted, &home).unwrap();
    assert_eq!(home.profile().as_deref(), Some("p1"));
    assert_eq!(home.app().shown().name.as_deref(), Some("Alex"));
    page.is_current = true;
    assert!(page.wants(&deleted, &home).unwrap().is_done());
    assert_eq!(
        (home.profile(), home.app().shown()),
        (None, Shown::default())
    );
}

#[test]
fn a_changed_profile_is_shown_anew_when_it_is_the_open_one() {
    let home = Home::signed_in(silent);
    let page = who_is_watching(&home);
    let saved = |id: &str, name: &str| {
        let profile = Viewer {
            id: id.into(),
            name: name.into(),
            picture: None,
        };
        page.wants(&Wish::ProfileSaved { profile }, &home).unwrap();
        home.app().shown().name.unwrap()
    };
    assert_eq!(saved("p2", "Kim"), "Alex");
    assert_eq!(saved("p1", "Alexandra"), "Alexandra");
}

#[test]
fn the_shell_and_whos_watching_say_how_many_profiles_there_are() {
    let home = Home::signed_in(silent);
    for (target, count) in [
        (Target::Shell, 3),
        (Target::who_is_watching(false, None), 4),
    ] {
        let page = Page::new(target, &home);
        page.wants(&Wish::ProfileCount { count }, &home).unwrap();
        let saved = home.app().list.state().accounts[0].profile_count;
        assert_eq!(saved, i32::try_from(count).ok());
    }
}

#[test]
fn how_bale_starts_is_asked_once() {
    let home = Home::signed_in(silent);
    let wish = Wish::SaveSetting {
        setting: Setting::OpensLastProfile,
        value: Some("true".into()),
    };
    assert!(!device::remember_offer_answered(home.stores()).unwrap());
    who_is_watching(&home).wants(&wish, &home).unwrap();
    assert!(home.opens_last_profile());
    assert!(device::remember_offer_answered(home.stores()).unwrap());
    // Settings says whether it could be kept, which is the host's.
    assert!(
        Page::new(Target::Settings, &home)
            .wants(&wish, &home)
            .is_none()
    );
}

#[test]
fn a_login_can_be_made_only_for_a_server_that_the_viewer_agreed_to() {
    let home = Home::new(silent);
    let connect = |address: &str| {
        let address = address.to_owned();
        let done = sign_in(&home).wants(&Wish::Connect { address }, &home);
        done.unwrap().is_done()
    };
    assert!(!connect("http://192.0.2.1:8096"));
    assert!(home.app().client().is_none());
    assert!(connect(&home.address));
    let first = home.client().id();
    assert!(connect(&format!("{}/", home.address)));
    assert_eq!(home.client().id(), first, "it is there already");
}

#[test]
fn how_a_server_presents_itself_is_kept_also_without_a_colour() {
    let home = Home::new(silent);
    let keep = |name: Option<&str>, accent: Option<&str>| {
        let wish = Wish::KeepBranding {
            address: home.address.clone(),
            branding: Branding {
                server_name: name.map(str::to_owned),
                mark_url: None,
                accent_color: accent.map(str::to_owned),
            },
        };
        assert!(sign_in(&home).wants(&wish, &home).unwrap().is_done());
        let name = server::name(home.stores(), &home.address).unwrap();
        (name, server::accent(home.stores(), &home.address).unwrap())
    };
    let some = |text: &str| Some(text.to_owned());
    assert_eq!(
        keep(Some("Cinema"), Some("#ff0000")),
        (some("Cinema"), some("#ff0000"))
    );
    let saved = home.app().list.state().entries[0].fetched_name.clone();
    assert_eq!(saved, some("Cinema"));
    // The name stays, and the colour is known to be none.
    assert_eq!(keep(None, None), (some("Cinema"), some("")));
}

#[test]
fn a_server_that_nobody_signed_in_to_is_forgotten() {
    let home = Home::new(silent);
    let mut page = sign_in(&home);
    page.is_on_screen = false;
    let server = home.server_id();
    let wish = Wish::ForgetServer { server };
    page.wants(&wish, &home).unwrap();
    assert_eq!(home.app().list.state().entries.len(), 1);
    page.is_on_screen = true;
    let done = page.wants(&wish, &home).unwrap();
    assert!(done.says("Change server: forgot a server without an account"));
    assert!(home.app().list.state().entries.is_empty());
}

#[test]
fn the_numbers_of_profiles_are_read_for_every_account() {
    let home = Home::signed_in(|request| {
        if request.path().ends_with("/profiles") {
            let profile = |id: &str| json!({ "id": id, "name": id });
            return home::json(&json!({ "items": [profile("p1"), profile("p2")] }));
        }
        silent(request)
    });
    let page = sign_in(&home);
    let done = page.wants(&Wish::ReadProfileCounts, &home).unwrap().rest();
    assert!(done.says("changed=1"), "{:?}", done.notes);
    assert_eq!(home.app().list.state().accounts[0].profile_count, Some(2));
}

#[test]
fn a_preview_of_the_accounts_never_touches_the_login() {
    let mut home = Home::signed_in(silent);
    preview::renew(|| {});
    home.sessions.made_up = preview::latest();
    let page = Page::new(Target::ChangeAccount { is_sample: true }, &home);
    let done = page.wants(&Wish::ReadProfileCounts, &home).unwrap().rest();
    assert!(done.says("changed=2"));
    let before = home.client().id();
    let address = "https://cinema.example".to_owned();
    let connect = Wish::Connect {
        address: address.clone(),
    };
    let branding = Wish::KeepBranding {
        address: address.clone(),
        branding: Branding {
            server_name: Some("Cinema".into()),
            mark_url: None,
            accent_color: None,
        },
    };
    for wish in [connect, branding] {
        assert!(!page.wants(&wish, &home).unwrap().is_done());
    }
    assert_eq!(home.client().id(), before);
    assert_eq!(server::name(home.stores(), &address).unwrap(), None);
}

#[test]
fn the_rest_is_the_hosts() {
    let home = Home::signed_in(silent);
    let title = "Movies".to_owned();
    for page in [who_is_watching(&home), sign_in(&home)] {
        let wish = Wish::Page {
            title: title.clone(),
        };
        assert!(page.wants(&wish, &home).is_none());
    }
    let count = Wish::ProfileCount { count: 2 };
    assert!(sign_in(&home).wants(&count, &home).is_none());
}
