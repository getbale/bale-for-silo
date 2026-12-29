//! Which account is open, and who leaves.

use bale_core::app_session::preview;
use bale_core::app_session::saved_list::open_account;

use super::*;
use crate::host::{NewServer, ReadyServer};

fn switch(account: Option<&str>, is_sample: bool) -> Call {
    Call::SwitchAccount {
        server: None,
        account: account.map(str::to_owned),
        is_sample,
    }
}

fn is_open(account: &str, is_sample: bool) -> Call {
    Call::IsOpenAccount {
        account: account.to_owned(),
        is_sample,
    }
}

fn sign_out_of(account: &str, is_sample: bool) -> Call {
    Call::SignOutAccount {
        account: account.to_owned(),
        removes_server: false,
        is_sample,
    }
}

/// `is_done` and `was_open` of the end of an account.
fn over(done: &Done) -> (bool, bool) {
    match done.event {
        Some(Event::AccountSignedOut { is_done, was_open }) => (is_done, was_open),
        ref other => panic!("{other:?}"),
    }
}

/// With the made-up accounts of a new preview.
fn with_samples() -> Home {
    let mut home = Home::signed_in(silent);
    preview::renew(|| {});
    home.sessions.made_up = preview::latest();
    home
}

#[test]
fn another_account_takes_the_place_of_the_open_one() {
    let home = Home::new(silent);
    let sam = home.add("sam");
    let alex = home.add("alex");
    home.connect();
    assert!(home.does(is_open(&alex.id, false)).is_done());
    let done = home.does(switch(Some(&sam.id), false));
    assert!(done.is_done() && done.says("Account switched; add=false"));
    assert!(home.does(is_open(&sam.id, false)).is_done());
    assert!(!home.does(is_open(&alex.id, false)).is_done());
    assert!(home.app().client().is_none(), "its client is let go");
}

#[test]
fn somebody_new_signs_in_where_no_account_is_open() {
    let home = Home::signed_in(silent);
    let done = home.does(Call::SwitchAccount {
        server: Some(home.server_id()),
        account: None,
        is_sample: false,
    });
    assert!(done.is_done() && done.says("add=true"));
    assert!(open_account(&home.app().list.state()).is_none());
}

#[test]
fn an_account_that_is_gone_cant_be_opened() {
    let home = Home::signed_in(silent);
    let done = home.does(switch(Some("nobody"), false));
    assert!(done.answer.has_failed && done.says("Account change failed"));
    assert_eq!(home.profile().as_deref(), Some("p1"), "nothing changes");
}

#[test]
fn signing_out_goes_on_once_the_server_has_heard_of_it() {
    let home = Home::signed_in(silent);
    let done = home.does(Call::SignOut {
        removes_server: false,
    });
    assert!(done.event.is_none() && done.says("Sign out committed removeServer=false accounts=1"));
    assert!(home.app().client().is_none(), "it is over here at once");
    assert_eq!(home.server.count(is_logout), 0);
    assert!(matches!(done.rest().event, Some(Event::SignedOut)));
    assert_eq!(home.server.count(is_logout), 1);
}

/// Its other accounts end there too, but the next page waits for the open one alone.
#[test]
fn a_server_that_goes_ends_its_other_accounts_after_the_next_page_came() {
    let home = Home::new(silent);
    home.add("sam");
    home.add("alex");
    home.connect();
    let done = home.does(Call::SignOut {
        removes_server: true,
    });
    assert!(done.says("Sign out committed removeServer=true accounts=2"));
    let over = done.rest();
    assert!(matches!(over.event, Some(Event::SignedOut)));
    let tried = |request: &Request| request.path().ends_with("/auth/refresh");
    assert_eq!(home.server.count(tried), 0);
    let rest = over.rest();
    assert_eq!(home.server.count(tried), 1);
    assert!(rest.says("Background sign-out unavailable accounts=1"));
    assert!(rest.event.is_none() && rest.later.is_none());
}

#[test]
fn signing_out_goes_on_too_when_it_fails() {
    let done = call(
        Call::SignOut {
            removes_server: true,
        },
        &Sessions::default(),
    );
    let done = done.ok().unwrap();
    assert!(done.says("Sign out failed") && done.later.is_none());
    assert!(matches!(done.event, Some(Event::SignedOut)));
}

#[test]
fn an_account_that_isnt_open_leaves_without_a_trace_of_the_open_one() {
    let home = Home::new(|request| {
        if request.path().ends_with("/auth/refresh") {
            return home::json(&json!({ "access_token": "new", "refresh_token": "next" }));
        }
        home::silent(request)
    });
    let sam = home.add("sam");
    let alex = home.add("alex");
    home.connect();
    let done = home.does(sign_out_of(&sam.id, false));
    assert!(done.says("Account signed out open=false removeServer=false"));
    assert!(!home.has_login(&sam) && home.has_login(&alex));
    let rest = done.rest();
    assert_eq!(over(&rest), (true, false));
    assert!(rest.says("Background sign-out unavailable accounts=1"));
    assert!(home.client().sign_in().unwrap().known().is_signed_in);
}

#[test]
fn the_open_account_can_leave_from_the_list_too() {
    let home = Home::signed_in(silent);
    let alex = open_account(&home.app().list.state()).unwrap().id.clone();
    let done = home.does(sign_out_of(&alex, false));
    assert!(done.says("Sign out committed"));
    assert_eq!(over(&done.rest()), (true, true));
    assert_eq!(home.server.count(is_logout), 1);
}

#[test]
fn an_unknown_account_cant_leave() {
    let home = Home::signed_in(silent);
    let done = home.does(sign_out_of("nobody", false));
    assert_eq!(over(&done), (false, false));
    assert!(done.says("Account sign-out failed") && done.later.is_none());
}

#[test]
fn a_removed_server_takes_the_open_login_with_it() {
    let home = Home::signed_in(silent);
    let server = home.server_id();
    let remove = |server: &str| {
        home.does(Call::RemoveServer {
            server: server.to_owned(),
            is_sample: false,
        })
    };
    let failed = remove("nowhere");
    assert!(failed.answer.has_failed && failed.says("Saved server removal failed"));
    let done = remove(&server);
    assert!(done.is_done() && done.answer.was_open);
    assert!(done.says("Saved server removed active=true accounts=1"));
    assert!(home.app().list.state().entries.is_empty());
    assert_eq!(home.server.count(is_logout), 0);
    assert!(done.rest().event.is_none(), "nobody waits for the server");
    assert_eq!(home.server.count(is_logout), 1);
}

#[test]
fn a_page_gets_the_list_before_it_hears_what_came_of_its_wish() {
    let home = Home::signed_in(silent);
    let done = home.does(Call::AccountsChanged {
        page: 4,
        is_done: false,
        is_sample: false,
    });
    let [
        (4, Told::Saved(saved)),
        (4, Told::AccountsChanged { is_done: false }),
    ] = &done.tells[..]
    else {
        panic!("{:?}", done.tells);
    };
    assert_eq!(**saved, *home.app().list.state());
}

// ---- The server that sign-in chose

#[test]
fn a_new_server_is_saved_and_takes_the_place_of_the_open_one() {
    let home = Home::signed_in(silent);
    let save = |address: &str| {
        home.does(Call::SaveServer {
            address: address.to_owned(),
            server: NewServer {
                name: Some("Cinema".into()),
                id: Some("cinema".into()),
            },
            is_sample: false,
        })
    };
    let done = save("https://cinema.example/");
    assert!(done.is_done() && done.says("Server selection committed; account open=false"));
    assert!(home.app().client().is_none());
    let done = home.does(Call::ServerReady {
        page: 4,
        address: "https://cinema.example/".into(),
        can_go_back: true,
        is_sample: false,
    });
    let [(4, Told::Saved(_)), (4, Told::ServerReady(ready))] = &done.tells[..] else {
        panic!("{:?}", done.tells);
    };
    let expected = ReadyServer {
        address: "https://cinema.example".into(),
        name: Some("Cinema".into()),
        can_go_back: true,
    };
    assert_eq!(*ready, expected);
}

#[test]
fn a_server_without_encryption_needs_the_viewers_word_first() {
    let home = Home::new(silent);
    let address = "http://192.0.2.1:8096".to_owned();
    assert!(home.app().list.requires_http_approval(&address));
    let done = home.does(Call::ApproveHttp {
        address: address.clone(),
        is_sample: false,
    });
    assert!(done.is_done() && done.says("HTTP exact-origin consent saved preview=false"));
    assert!(!home.app().list.requires_http_approval(&address));
}

#[test]
fn a_list_that_cant_be_read_takes_no_server() {
    let calls = [
        Call::ApproveHttp {
            address: "http://192.0.2.1".into(),
            is_sample: false,
        },
        Call::SaveServer {
            address: "https://cinema.example".into(),
            server: NewServer::default(),
            is_sample: false,
        },
        Call::ServerReady {
            page: 4,
            address: "https://cinema.example".into(),
            can_go_back: false,
            is_sample: false,
        },
    ];
    for wish in calls {
        let done = call(wish, &Sessions::default()).ok().unwrap();
        assert!(done.answer.has_failed && done.tells.is_empty());
        assert!(done.says("HTTP consent or selection failed"));
    }
}

// ---- The debug server's previews

#[test]
fn made_up_accounts_change_and_the_login_stays() {
    let home = with_samples();
    let made_up = home.sessions.made_up.clone().unwrap();
    let sam = open_account(&made_up.state()).unwrap().clone();
    let alex = made_up
        .state()
        .accounts
        .iter()
        .find(|a| a.id != sam.id)
        .unwrap()
        .clone();
    assert!(home.does(is_open(&sam.id, true)).is_done());
    assert!(home.does(switch(Some(&alex.id), true)).is_done());
    assert!(home.does(is_open(&alex.id, true)).is_done());
    let done = home.does(sign_out_of(&alex.id, true));
    assert_eq!(over(&done), (true, false));
    assert!(done.later.is_none(), "there is no server");
    let done = home.does(Call::RemoveServer {
        server: sam.server_id.clone(),
        is_sample: true,
    });
    assert!(done.is_done() && !done.answer.was_open && done.later.is_none());
    let address = "http://192.0.2.1".to_owned();
    let approve = Call::ApproveHttp {
        address: address.clone(),
        is_sample: true,
    };
    assert!(home.does(approve).is_done());
    let save = Call::SaveServer {
        address: address.clone(),
        server: NewServer::default(),
        is_sample: true,
    };
    assert!(home.does(save).is_done());
    assert!(!made_up.requires_http_approval(&address));
    assert!(home.app().list.requires_http_approval(&address));
    assert_eq!(home.profile().as_deref(), Some("p1"));
    assert_eq!(home.app().list.state().accounts.len(), 1);
}
