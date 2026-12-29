//! What comes of each wish, on a device and a server of the test's own. The rules of the session itself have theirs in
//! bale_core::app_session.

mod accounts;
mod early;
mod wishes;

use bale_core::app_session::handover;
use bale_core::app_session::{Opened, Shown};
use bale_core::test_http::Request;
use serde_json::json;

use super::*;
use crate::host::Viewer;
use crate::test_visit::home::{self, Home, silent};
use crate::text_fields::Text;

impl Home {
    fn does(&self, call: Call) -> Done {
        super::call(call, &self.sessions).unwrap_or_else(|_| panic!("is the session's"))
    }
}

impl Done {
    /// The rest, which waits for a server.
    fn rest(self) -> Done {
        (self.later.expect("nothing waits"))()
    }

    fn is_done(&self) -> bool {
        self.answer.is_done && !self.answer.has_failed
    }

    fn says(&self, text: &str) -> bool {
        let mut lines = self.notes.iter().chain(&self.failures);
        lines.any(|line| line.contains(text))
    }
}

fn opening(opens: Opens) -> Result<Opening, SessionError> {
    Ok(Opening {
        is_start: true,
        read: Some(Opened {
            servers: 1,
            accounts: 2,
            pruned: 3,
        }),
        opens,
    })
}

#[test]
fn the_saved_accounts_lead_to_a_page_and_a_login_is_opened_for_it() {
    let home = Home::new(silent);
    let leads = [
        (Opens::ChangeAccount, Lead::ChangeAccount),
        (Opens::Address, Lead::Address),
        (Opens::Login, Lead::Login),
    ];
    for (opens, lead) in leads {
        let done = page_to_open(opening(opens), home.sessions.app.as_deref());
        assert_eq!(done.answer.opens, Some(lead));
        assert!(home.app().client().is_none(), "nobody is signed in");
        assert!(done.says("servers=1 accounts=2 pruned=3") && done.says("launch=true"));
    }
    home.add("alex");
    let opens = home.app().open_page();
    let done = page_to_open(opens.and_then(opening), home.sessions.app.as_deref());
    assert_eq!(done.answer.opens, Some(Lead::Account));
    let sign_in = home.client().sign_in().unwrap().known();
    assert!(sign_in.is_signed_in);
}

#[test]
fn a_start_that_fails_opens_nothing() {
    let home = Home::new(silent);
    home.add("alex");
    let failed = page_to_open(Err(SessionError::NotOpen), home.sessions.app.as_deref());
    let server = "http://192.0.2.1".to_owned();
    let app = home.sessions.app.as_deref();
    let not_agreed = page_to_open(opening(Opens::Account { server }), app);
    for done in [failed, not_agreed] {
        assert!(done.answer.has_failed && done.answer.opens.is_none());
        assert!(done.says("Connection startup blocked"));
        assert!(!done.says("192.0.2.1"), "addresses are not for the log");
    }
    assert!(home.app().client().is_none());
}

#[test]
fn a_saved_login_goes_on_without_a_question() {
    let home = Home::new(silent);
    let open = || {
        home.does(Call::OpenSaved {
            address: home.address.clone(),
        })
    };
    let done = open();
    assert!(
        !done.is_done() && !done.answer.has_failed,
        "nobody is saved"
    );
    let alex = home.add("alex");
    assert!(open().is_done());
    assert!(home.client().sign_in().unwrap().known().is_signed_in);
    home.app().list.mark_needs_sign_in(&alex.id).unwrap();
    assert!(!open().is_done(), "the login doesn't count any more");
}

#[test]
fn a_profile_opens_with_its_name_and_picture() {
    let home = Home::signed_in(silent);
    let profile = Viewer {
        id: "p2".into(),
        name: "Kim".into(),
        picture: None,
    };
    let proof = Some(Text("proof".into()));
    let done = home.does(Call::OpenProfile { profile, proof });
    assert!(done.is_done());
    assert_eq!(home.profile().as_deref(), Some("p2"));
    let kim = Shown {
        name: Some("Kim".into()),
        picture: None,
    };
    assert_eq!(home.app().shown(), kim);
}

#[test]
fn the_last_profile_opens_by_itself_only_when_the_viewer_wants_that() {
    use bale_core::app_storage::device;
    let home = Home::signed_in(silent);
    let automatic = || home.does(Call::AutomaticProfile).answer.profile;
    device::set_opens_last_profile(home.stores(), false).unwrap();
    assert_eq!(automatic(), None);
    device::set_opens_last_profile(home.stores(), true).unwrap();
    assert_eq!(automatic().as_deref(), Some("p1"));
}

#[test]
fn nobody_acts_or_somebody_without_a_question() {
    let home = Home::signed_in(silent);
    assert!(home.does(Call::UseProfile { id: None }).is_done());
    assert_eq!(home.profile(), None);
    let id = Some("p1".to_owned());
    assert!(home.does(Call::UseProfile { id }).is_done());
    assert_eq!(home.profile().as_deref(), Some("p1"));
}

/// Whether the closed profile may open again.
fn checked(done: Done) -> bool {
    match done.event {
        Some(Event::ClosedProfileChecked { is_valid }) => is_valid,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_closed_profile_opens_again_once_the_server_agrees() {
    let home = Home::signed_in(|_| home::json(&json!({ "items": [] })));
    let closed = home.does(Call::CloseProfile);
    assert_eq!(closed.answer.profile.as_deref(), Some("p1"));
    assert_eq!(
        (home.profile(), home.app().shown()),
        (None, Shown::default())
    );
    let done = home.does(Call::CheckClosedProfile);
    assert!(
        done.is_done() && done.event.is_none(),
        "the server is asked first"
    );
    assert!(checked(done.rest()));
    assert!(home.does(Call::ReopenProfile).is_done());
    assert_eq!(home.profile().as_deref(), Some("p1"));
    assert_eq!(home.app().shown().name.as_deref(), Some("Alex"));
}

#[test]
fn a_closed_profile_stays_closed_when_the_server_doesnt_say() {
    let home = Home::signed_in(silent);
    home.does(Call::CloseProfile);
    let done = home.does(Call::CheckClosedProfile).rest();
    assert!(done.says("Switch Profile return failed: refused with 404"));
    assert!(!checked(done));
    let done = home.does(Call::ReopenProfile);
    assert!(!done.is_done() && !done.answer.has_failed);
    // Nothing is left to ask about, and an answer comes all the same.
    assert!(!checked(home.does(Call::CheckClosedProfile)));
}

#[test]
fn nothing_leads_back_to_a_forgotten_profile() {
    let home = Home::signed_in(|_| home::json(&json!({ "items": [] })));
    home.does(Call::CloseProfile);
    let done = home.does(Call::CheckClosedProfile);
    assert!(home.does(Call::ForgetClosedProfile).is_done());
    assert!(!checked(done.rest()), "the answer comes too late");
    assert!(!home.does(Call::ReopenProfile).is_done());
}

#[test]
fn nobody_acts_as_a_deleted_profile() {
    let home = Home::signed_in(silent);
    let done = home.does(Call::LeaveProfile);
    assert!(done.is_done() && done.says("Active profile deleted"));
    assert_eq!(
        (home.profile(), home.app().shown()),
        (None, Shown::default())
    );
    let automatic = home.does(Call::AutomaticProfile);
    assert_eq!(automatic.answer.profile, None);
}

#[test]
fn a_new_login_is_kept_for_the_open_server() {
    let home = Home::new(silent);
    home.connect();
    let login = handover::Login {
        address: home.address.clone(),
        tokens: serde_json::from_value(json!({
            "access_token": "access", "refresh_token": "refresh", "expires_in": 3600,
            "user": { "id": "u-kim", "username": "kim", "role": "user" }
        }))
        .unwrap(),
        profile: None,
        proof: None,
    };
    let ticket = handover::give(login);
    let done = home.does(Call::KeepLogin { ticket });
    assert!(done.is_done() && done.says("Sign-in session saved"));
    let state = home.app().list.state();
    assert_eq!(state.accounts[0].username.as_deref(), Some("kim"));
    assert!(home.has_login(&state.accounts[0]));
    // It is worth nothing twice.
    let again = home.does(Call::KeepLogin { ticket });
    assert!(again.answer.has_failed && again.says("Sign-in save failed"));
}

#[test]
fn what_is_not_the_sessions_comes_back() {
    for other in [Call::OpenPage, Call::ShellComes, Call::AskToLeave] {
        assert!(call(other, &Sessions::default()).is_err());
    }
}

#[test]
fn without_a_session_nothing_is_done_and_nothing_breaks() {
    let nobody = Sessions::default();
    let calls = [
        Call::OpenSaved {
            address: "https://home.example".into(),
        },
        Call::AutomaticProfile,
        Call::UseProfile { id: None },
        Call::CloseProfile,
        Call::ReopenProfile,
        Call::LeaveProfile,
        Call::KeepLogin { ticket: 1 },
    ];
    for wish in calls {
        let shown = format!("{wish:?}");
        let done = call(wish, &nobody).ok().unwrap();
        assert!(!done.is_done() && done.later.is_none(), "{shown}");
    }
    let done = call(Call::CheckClosedProfile, &nobody).ok().unwrap();
    assert!(!checked(done));
}

fn is_logout(request: &Request) -> bool {
    request.path().ends_with("/auth/logout")
}
