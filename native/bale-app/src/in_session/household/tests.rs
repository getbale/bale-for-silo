use bale_core::app_session::{Shown, preview};
use bale_core::app_storage::server;

use super::*;
use crate::sign_in_page::{Opens, Sample};
use crate::test_visit::home::{Home, silent};
use crate::test_visit::settings_attach;

fn page(target: &Target, home: &Home, sessions: &Sessions) -> Attach {
    let mut attach = settings_attach();
    let device = SignInDevice {
        name: "Living Room".into(),
        ..SignInDevice::default()
    };
    let session = home.app().client();
    let session = session.unwrap_or_else(|| ApiSession::of_nobody().into());
    super::attach(target, &mut attach, &session, sessions, &device);
    attach
}

fn some(text: &str) -> Option<String> {
    Some(text.to_owned())
}

#[test]
fn a_server_is_called_what_it_last_said_or_by_its_address() {
    let home = Home::new(silent);
    let name = || server_name(home.app(), &home.address);
    assert_eq!(name(), None);
    server::keep_name(home.stores(), &home.address, "Kept").unwrap();
    assert_eq!(name(), some("Kept"), "also of a server that isn't saved");
    home.app().list.learn_name(&home.address, "Saved").unwrap();
    assert_eq!(name(), some("Saved"));
    let hosts = [
        ("https://home.example", "home.example"),
        ("http://home.example:8096/silo", "home.example"),
        ("http://[2001:db8::1]:8096", "[2001:db8::1]"),
        ("http://[2001:db8::1]", "[2001:db8::1]"),
    ];
    for (address, host) in hosts {
        assert_eq!(host_name(address), host);
    }
    assert_eq!(with_path("https://home.example"), "https://home.example/");
    assert_eq!(
        with_path("https://home.example/silo"),
        "https://home.example/silo"
    );
}

#[test]
fn the_bar_names_the_profile_then_the_account() {
    let home = Home::signed_in(silent);
    let facts = || {
        let mut facts = Facts::default();
        let app = home.sessions.app.as_deref();
        start(&Target::Shell, &mut facts, &home.client(), app);
        facts
    };
    let shown = facts();
    assert_eq!(shown.name, "Alex");
    assert_eq!(shown.picture, some("https://example.com/alex.png"));
    // The port tells servers without a name apart.
    assert_eq!(shown.server, home.address.replace("http://", ""));
    home.app().list.learn_name(&home.address, "Cinema").unwrap();
    home.app()
        .keep_saved_profile("p1", Shown::default())
        .unwrap();
    let shown = facts();
    assert_eq!((&*shown.name, &*shown.server), ("?", "Cinema"));
    assert_eq!(shown.picture, None);
}

#[test]
fn another_viewer_has_another_number() {
    let home = Home::signed_in(silent);
    let number = || {
        let mut facts = Facts::default();
        let requests = Target::Requests { is_sample: false };
        start(&requests, &mut facts, &home.client(), None);
        let shell = page(&Target::Shell, &home, &home.sessions).viewer;
        assert_eq!(facts.requests_viewer, shell);
        shell
    };
    let first = number();
    assert_eq!(number(), first);
    home.app().use_profile(Some("p2".into())).unwrap();
    let second = number();
    home.app().use_profile(Some("p1".into())).unwrap();
    assert!(
        first < second && second < number(),
        "a viewer who is back is a new one"
    );
}

#[test]
fn search_knows_who_may_request_titles() {
    use bale_core::api::{Api, Stop};
    use bale_core::request_calls::{self, ViewerArguments};
    use bale_core::test_http::{Reply, TestServer};
    let home = Home::signed_in(silent);
    let requester = || page(&Target::Search, &home, &home.sessions).requester;
    assert_eq!(requester(), None, "nobody has asked");
    let session = home.client();
    let ask = |allowed: bool| {
        let answer = serde_json::json!({ "requests_enabled": true, "allowed": allowed, "state": "available" });
        let server = TestServer::start(move |_| Reply::Full {
            status: 200,
            headers: Vec::new(),
            body: answer.to_string().into_bytes(),
        });
        let api = Api {
            server: &server.base,
            headers: &[],
            stop: &Stop::default(),
        };
        let viewer = requests_viewer(&session);
        request_calls::status(api, &session.memory.requests, &ViewerArguments { viewer }).unwrap();
        viewer
    };
    let viewer = ask(true);
    assert_eq!(requester(), Some(viewer));
    // Another viewer is asked for anew.
    home.app().use_profile(Some("p2".into())).unwrap();
    assert_eq!(requester(), None);
    let next = ask(true);
    assert!(next > viewer);
    assert_eq!(requester(), Some(next));
    ask(false);
    assert_eq!(requester(), None);
}

#[test]
fn settings_shows_who_and_where() {
    let home = Home::signed_in(silent);
    let xbox = || {
        page(&Target::Settings, &home, &home.sessions)
            .on_this_xbox
            .unwrap()
    };
    let shown = xbox();
    assert_eq!(shown.server_name, "127.0.0.1");
    assert_eq!(shown.server_address, format!("{}/", home.address));
    assert_eq!(shown.profile_name, some("Alex"));
    assert_eq!((shown.username, shown.saved_username), (None, some("alex")));
    home.app().list.learn_name(&home.address, "Cinema").unwrap();
    assert_eq!(xbox().server_name, "Cinema");
}

#[test]
fn whos_watching_starts_on_whoever_was_there_last() {
    use bale_core::app_storage::device;
    let home = Home::signed_in(silent);
    let closed = Target::who_is_watching(false, some("p1"));
    let last = || page(&closed, &home, &home.sessions).last_viewer.unwrap();
    let viewer = last();
    assert_eq!((viewer.profile, viewer.account), (some("p1"), some("alex")));
    assert!(viewer.reads_account && viewer.is_offer_open);
    // The one that is open comes before the one that was closed for this page.
    home.app().use_profile(some("p2")).unwrap();
    assert_eq!(last().profile, some("p2"));
    // Then the account's last pick, and then the closed one.
    home.app().use_profile(None).unwrap();
    home.app().forget_profile(None).unwrap();
    assert_eq!(last().profile, some("p1"));
    device::set_remember_offer_answered(home.stores(), true).unwrap();
    assert!(!last().is_offer_open);
    let sample = Target::Profiles {
        adds: false,
        opened: None,
        is_sample: true,
        opens_pad: false,
    };
    assert!(page(&sample, &home, &home.sessions).last_viewer.is_none());
}

#[test]
fn the_pages_about_accounts_get_the_list_or_a_made_up_one() {
    let home = Home::signed_in(silent);
    home.app().list.learn_name(&home.address, "Cinema").unwrap();
    preview::renew(|| {});
    let sessions = Sessions {
        made_up: preview::latest(),
        ..home.sessions.clone()
    };
    for is_sample in [false, true] {
        let sample = is_sample.then_some(Sample::Nearby);
        let sign_in = Target::SignIn {
            opens: Opens::Address,
            chooses: false,
            sample,
        };
        let pages = [
            Target::Accounts { is_sample },
            Target::ChangeAccount { is_sample },
            sign_in.clone(),
        ];
        for target in pages {
            let saved = page(&target, &home, &sessions).saved.unwrap();
            assert_eq!(saved.accounts.len(), if is_sample { 3 } else { 1 });
        }
        let asks = page(&sign_in, &home, &sessions).sign_in.unwrap();
        assert_eq!(asks.device.name, "Living Room");
        let name = (!is_sample).then(|| "Cinema".to_owned());
        assert_eq!(
            asks.server_name, name,
            "a made-up server is not the open one"
        );
    }
    let unreadable = page(
        &Target::ChangeAccount { is_sample: false },
        &home,
        &Sessions::default(),
    );
    assert!(unreadable.saved.is_none());
}
