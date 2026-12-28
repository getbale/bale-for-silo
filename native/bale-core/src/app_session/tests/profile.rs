//! The profile that is open, and the way back to the one that a switch has closed.

use super::*;
use crate::api::ApiError;

/// Alex's profile "p1" is open, shown as One.
struct Open {
    app: App,
    server: TestServer,
    alex: SavedAccount,
    client: Arc<ApiSession>,
}

fn open(answer: impl Fn(&Request) -> Reply + Send + Sync + 'static) -> Open {
    let (app, server) = (app(), TestServer::start(answer));
    app.uses(&server);
    let alex = app.add("alex");
    let client = app.client();
    let proof = some("proof");
    app.session.open_profile("p1", proof, shown("One")).unwrap();
    Open {
        app,
        server,
        alex,
        client,
    }
}

fn silent() -> Open {
    open(|_| Reply::status(503))
}

/// The server lets the closed profile open again.
fn willing() -> Open {
    open(|_| json(r#"{"items":[]}"#))
}

impl Open {
    fn profile(&self) -> Option<String> {
        sign_in(&self.client).known().profile
    }

    /// The saved pick, and how it is shown.
    fn pick(&self) -> (Option<String>, Option<String>) {
        let saved = self.app.account(&self.alex.id).unwrap();
        (saved.profile_id, saved.profile_name)
    }

    fn check(&self) -> Result<bool, ApiError> {
        self.app.session.check_closed_profile().unwrap().ask()
    }
}

#[test]
fn a_switch_closes_the_profile_and_the_viewer_can_go_back_once_the_server_agrees() {
    let open = willing();
    let session = &open.app.session;
    assert_eq!(session.close_profile(), Ok(some("p1")));
    assert_eq!((open.profile(), session.shown()), (None, Shown::default()));
    // Nobody is remembered, and the proof of the PIN is in memory only.
    assert_eq!(open.pick(), (None, None));
    assert_eq!(open.app.stored(&open.alex)[2], None);
    // Not before the server was asked.
    assert_eq!(session.reopen_profile(), Ok(false));

    assert!(open.check().unwrap());
    let requests = open.server.requests();
    let mut requests = requests.iter();
    let request = requests.find(|request| request.path() == "/api/v2/user/libraries");
    let request = request.unwrap();
    let header = |name: &str| {
        let mut headers = request.headers.iter();
        let found = headers.find(|(header, _)| header.eq_ignore_ascii_case(name));
        found.map(|(_, value)| value.clone())
    };
    assert_eq!(header("X-Profile-Id"), some("p1"));
    assert_eq!(header("X-Profile-Token"), some("proof"));
    assert_eq!(open.profile(), None, "the check opens nothing");

    assert_eq!(session.reopen_profile(), Ok(true));
    assert_eq!(open.profile(), some("p1"));
    assert_eq!(session.shown(), shown("One"));
    assert_eq!(open.pick(), (some("p1"), some("One")));
    assert_eq!(open.app.stored(&open.alex)[2], some("proof"));
    // Once.
    assert_eq!(session.reopen_profile(), Ok(false));
}

#[test]
fn a_server_that_refuses_the_closed_profile_leaves_no_way_back() {
    for status in [403, 404] {
        let open = open(move |_| Reply::status(status));
        let session = &open.app.session;
        session.close_profile().unwrap();
        let check = session.check_closed_profile().unwrap();
        assert!(matches!(check.ask(), Err(ApiError::Refused(it)) if it.status == status));
        // It is asked once.
        let asked_before = asked(&open.server).len();
        assert!(!check.ask().unwrap());
        assert_eq!(asked(&open.server).len(), asked_before);
        session.refuse_closed_profile(&check);
        assert!(session.check_closed_profile().is_none());
        assert_eq!(session.reopen_profile(), Ok(false));
        assert_eq!(open.profile(), None);
    }
}

#[test]
fn nothing_leads_back_without_an_open_profile() {
    let open = silent();
    let session = &open.app.session;
    session.leave_profile().unwrap();
    assert_eq!(session.close_profile(), Ok(None));
    assert!(session.check_closed_profile().is_none());
}

#[test]
fn whoever_is_chosen_meanwhile_wins_over_the_closed_profile() {
    let open = willing();
    let session = &open.app.session;
    session.close_profile().unwrap();
    assert!(open.check().unwrap());
    session.open_profile("p2", None, shown("Two")).unwrap();
    assert_eq!(session.reopen_profile(), Ok(false));
    session.use_profile(None).unwrap();
    assert_eq!(session.reopen_profile(), Ok(false));
    assert_eq!(open.profile(), None);
}

#[test]
fn another_account_has_no_way_back_to_the_closed_profile() {
    let open = willing();
    let session = &open.app.session;
    session.close_profile().unwrap();
    let check = session.check_closed_profile().unwrap();
    let sam = open.app.add("sam");
    open.app.open(&sam);
    // The question is over with the client: nobody is asked for it.
    let asked_before = asked(&open.server).len();
    assert!(!check.ask().unwrap());
    assert_eq!(asked(&open.server).len(), asked_before);
    assert!(session.check_closed_profile().is_none());
    assert_eq!(session.reopen_profile(), Ok(false));
}

#[test]
fn a_page_that_gives_up_ends_the_question() {
    let gate = Gate::default();
    let held = gate.clone();
    let open = open(move |request| {
        if request.path().ends_with("/user/libraries") {
            held.wait();
        }
        json(r#"{"items":[]}"#)
    });
    let session = &open.app.session;
    session.close_profile().unwrap();
    let check = session.check_closed_profile().unwrap();
    std::thread::scope(|threads| {
        let asking = threads.spawn(|| check.ask());
        wait_until("the question", || !asked(&open.server).is_empty());
        session.forget_closed_profile();
        assert!(!asking.join().unwrap().unwrap());
        gate.open();
    });
    assert_eq!(session.reopen_profile(), Ok(false));
}

#[test]
fn an_older_question_says_nothing_of_a_profile_that_was_closed_later() {
    let open = willing();
    let session = &open.app.session;
    session.close_profile().unwrap();
    let old = session.check_closed_profile().unwrap();
    session.open_profile("p2", None, shown("Two")).unwrap();
    session.close_profile().unwrap();
    assert!(!old.ask().unwrap());
    session.refuse_closed_profile(&old);
    assert!(open.check().unwrap());
    assert_eq!(session.reopen_profile(), Ok(true));
    assert_eq!(open.profile(), some("p2"));
}

#[test]
fn what_the_viewer_changes_of_the_open_profile_is_shown_and_saved() {
    let open = silent();
    let session = &open.app.session;
    session.keep_saved_profile("p2", shown("Two")).unwrap();
    assert_eq!(session.shown(), shown("One"));
    session.keep_saved_profile("p1", shown("Uno")).unwrap();
    assert_eq!(session.shown(), shown("Uno"));
    assert_eq!(open.pick(), (some("p1"), some("Uno")));
}

#[test]
fn a_deleted_profile_is_forgotten_and_acts_no_more_when_it_was_open() {
    let open = silent();
    let session = &open.app.session;
    session.forget_deleted_profile("p2").unwrap();
    assert_eq!(
        (open.profile(), session.shown()),
        (some("p1"), shown("One"))
    );
    session.forget_deleted_profile("p1").unwrap();
    assert_eq!((open.profile(), session.shown()), (None, Shown::default()));
    assert_eq!(open.pick(), (None, None));
    assert_eq!(open.app.stored(&open.alex)[2], None);
}

#[test]
fn the_login_stays_when_the_open_profile_is_gone() {
    let open = silent();
    open.app.session.leave_profile().unwrap();
    assert_eq!(open.profile(), None);
    assert_eq!(open.app.session.shown(), Shown::default());
    assert_eq!(open.pick(), (None, None));
    assert_eq!(open.app.stored(&open.alex)[1], some("alex refresh"));
}

#[test]
fn without_a_client_nobody_can_be_chosen() {
    let app = app();
    let session = &app.session;
    let refused = Err(SessionError::NotOpen);
    assert_eq!(session.use_profile(some("p1")), refused);
    assert_eq!(session.open_profile("p1", None, shown("One")), refused);
    assert_eq!(session.close_profile(), Ok(None));
    assert_eq!(session.reopen_profile(), Ok(false));
    assert_eq!(session.shown(), Shown::default());
}
