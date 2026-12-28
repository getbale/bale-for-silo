//! The numbers of profiles that Change account shows, and that reading them changes nothing else.

use super::*;
use crate::api::Stop;

/// Home has sam and alex, who is open, and robin, who has to sign in again. Kim is on a server of their own.
struct Household {
    app: App,
    home: TestServer,
    cabin: TestServer,
    accounts: [SavedAccount; 4],
}

fn profiles(count: usize) -> Reply {
    let items = vec![r#"{"id":"p"}"#; count].join(",");
    json(format!(r#"{{"items":[{items}]}}"#))
}

fn household(
    home: impl Fn(&Request) -> Reply + Send + Sync + 'static,
    cabin: impl Fn(&Request) -> Reply + Send + Sync + 'static,
) -> Household {
    let (app, home, cabin) = (app(), TestServer::start(home), TestServer::start(cabin));
    app.uses(&cabin);
    let kim = app.add("kim");
    app.uses(&home);
    let (sam, robin, alex) = (app.add("sam"), app.add("robin"), app.add("alex"));
    let list = &app.session.list;
    list.mark_needs_sign_in(&robin.id).unwrap();
    for (account, count) in [(&alex, 1), (&sam, 2), (&kim, 4)] {
        list.record_profile_count(&account.id, count).unwrap();
    }
    Household {
        app,
        home,
        cabin,
        accounts: [alex, sam, robin, kim],
    }
}

impl Household {
    fn read(&self) -> usize {
        self.app.session.read_profile_counts(&Stop::default())
    }

    /// Of alex, sam, robin and kim.
    fn counts(&self) -> [Option<i32>; 4] {
        let count = |account: &SavedAccount| self.app.account(&account.id)?.profile_count;
        [0, 1, 2, 3].map(|at| count(&self.accounts[at]))
    }

    fn ends_soon(&self, account: &SavedAccount) {
        let long_ago = moment::text(1_000_000_000_000);
        let ends = |account: &mut SavedAccount| account.access_token_expires_at = long_ago;
        self.app
            .session
            .list
            .update_account(&account.id, ends)
            .unwrap();
    }

    fn open(&self) -> Option<String> {
        open_account(&self.app.session.list.state()).map(|account| account.id.clone())
    }
}

fn at_home(request: &Request) -> Reply {
    match bearer(request) {
        Some("alex access") => profiles(3),
        Some("sam access") => profiles(2),
        _ => Reply::status(401),
    }
}

#[test]
fn every_account_is_asked_for_with_its_own_login() {
    let of = household(at_home, |_| profiles(5));
    let stored = [0, 1, 2, 3].map(|at| of.app.stored(&of.accounts[at]));
    // Sam's is the number of before.
    assert_eq!(of.read(), 2);
    assert_eq!(of.counts(), [Some(3), Some(2), None, Some(5)]);
    let mut home = asked(&of.home);
    home.sort();
    let profiles = |bearer: &str| ("profiles".to_owned(), some(bearer));
    // Robin has to sign in again, so nobody asks for them.
    assert_eq!(home, [profiles("alex access"), profiles("sam access")]);
    assert_eq!(asked(&of.cabin), [profiles("kim access")]);
    assert_eq!(of.open(), Some(of.accounts[0].id.clone()));
    assert_eq!(
        stored,
        [0, 1, 2, 3].map(|at| of.app.stored(&of.accounts[at]))
    );
}

#[test]
fn no_answer_and_a_refused_login_leave_the_number_and_sign_nobody_out() {
    let home = |request: &Request| match bearer(request) {
        Some("alex access") => profiles(3),
        _ => Reply::status(401),
    };
    let of = household(home, |_| Reply::Drop);
    let sam = of.accounts[1].clone();
    let stored = of.app.stored(&sam);
    assert_eq!(of.read(), 1);
    assert_eq!(of.counts(), [Some(3), Some(2), None, Some(4)]);
    assert!(!of.app.account(&sam.id).unwrap().needs_sign_in);
    assert_eq!(of.app.stored(&sam), stored);
    // Its login was refused, and so was its renewal: that was one question each.
    assert_eq!(of.home.count(is_renewal), 1);
}

#[test]
fn a_login_that_ends_is_renewed_and_saved_for_its_own_account() {
    let home = |request: &Request| match bearer(request) {
        _ if is_renewal(request) => renewed(&refresh_token_of(request)),
        Some("alex access") => profiles(1),
        Some("new") => profiles(6),
        _ => Reply::status(401),
    };
    let of = household(home, |_| Reply::Drop);
    let [alex, sam, ..] = &of.accounts;
    of.ends_soon(sam);
    let before = of.app.stored(alex);
    assert_eq!(of.read(), 1);
    assert_eq!(of.counts()[1], Some(6));
    let stored = of.app.stored(sam);
    assert_eq!(stored, [some("new"), some("sam refresh 2"), None]);
    let ends = of.app.account(&sam.id).unwrap().access_token_expires_at;
    assert!(moment::milliseconds(&ends.unwrap()).unwrap() > 1_700_000_000_000);
    // Nobody else's login, nor who is open, changed.
    assert_eq!(of.app.stored(alex), before);
    assert_eq!(of.open(), Some(alex.id.clone()));
}

#[test]
fn the_open_accounts_login_is_its_own_clients_to_save() {
    let home = |request: &Request| match bearer(request) {
        _ if is_renewal(request) => renewed(&refresh_token_of(request)),
        Some("new") => profiles(3),
        _ => Reply::status(401),
    };
    let of = household(home, |_| Reply::Drop);
    let alex = &of.accounts[0];
    of.ends_soon(alex);
    let before = of.app.stored(alex);
    of.read();
    assert_eq!(of.counts()[0], Some(3));
    assert_eq!(of.app.stored(alex), before);
}

#[test]
fn a_renewed_login_never_replaces_a_newer_one_nor_brings_an_account_back() {
    let gate = Gate::default();
    let held = gate.clone();
    let answer = move |request: &Request| {
        if is_renewal(request) {
            held.wait();
            return renewed(&refresh_token_of(request));
        }
        profiles(1)
    };
    let of = household(answer.clone(), answer);
    let [_, sam, _, kim] = &of.accounts;
    of.ends_soon(sam);
    of.ends_soon(kim);
    std::thread::scope(|threads| {
        let reading = threads.spawn(|| of.read());
        wait_until("both renewals", || {
            of.home.count(is_renewal) + of.cabin.count(is_renewal) == 2
        });
        // Meanwhile sam signs in again, and kim signs out.
        let vault = &of.app.vault;
        vault.put(names::REFRESH_TOKEN, &sam.credential_key, "newer refresh");
        vault.put(names::ACCESS_TOKEN, &sam.credential_key, "newer access");
        let _ = of.app.session.sign_out_account(&kim.id, false).unwrap();
        gate.open();
        reading.join().unwrap();
    });
    let newer = [some("newer access"), some("newer refresh"), None];
    assert_eq!(of.app.stored(sam), newer);
    assert_eq!(of.app.stored(kim), [None, None, None]);
    assert_eq!(of.app.account(&kim.id), None);
}

#[test]
fn nothing_is_sent_without_a_login_or_before_the_viewer_agreed_to_http() {
    let (app, server) = (app(), TestServer::start(|_| profiles(2)));
    let list = &app.session.list;
    list.add_and_activate(&to_base_url(&server.base), None, None)
        .unwrap();
    let alex = app.add("alex");
    let sam = app.add("sam");
    app.vault.forget(names::REFRESH_TOKEN, &sam.credential_key);
    let read = || app.session.read_profile_counts(&Stop::default());
    assert_eq!(read(), 0);
    assert_eq!(asked(&server), []);
    app.session
        .list
        .approve_http(&to_base_url(&server.base))
        .unwrap();
    assert_eq!(read(), 1);
    assert_eq!(app.account(&alex.id).unwrap().profile_count, Some(2));
    assert_eq!(app.account(&sam.id).unwrap().profile_count, None);
}

#[test]
fn a_page_that_was_left_records_nothing() {
    let gate = Gate::default();
    let held = gate.clone();
    let answer = move |_: &Request| {
        held.wait();
        profiles(9)
    };
    let of = household(answer.clone(), answer);
    let stop = Stop::default();
    std::thread::scope(|threads| {
        let reading = threads.spawn(|| of.app.session.read_profile_counts(&stop));
        wait_until("a question", || !of.home.requests().is_empty());
        stop.stop();
        assert_eq!(reading.join().unwrap(), 0);
        gate.open();
    });
    assert_eq!(of.counts(), [Some(1), Some(2), None, Some(4)]);
}
