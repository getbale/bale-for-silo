//! Whose player it is: when a viewer's session is prepared, kept and given up, and what becomes of the stops from before.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use serde_json::json;

use super::player::*;
use crate::api_session::ApiSession;
use crate::app_storage::StoreError;
use crate::player_session::error::SessionError;
use crate::player_session::journal::Place;
use crate::player_session::keeper::{Around, Deferred, Keeper, Prepared};
use crate::player_session::reporter_queue::{Job, Reported};
use crate::player_session::viewer::Viewer;
use crate::sign_in::tests::signed_in;
use crate::test_http::{Reply, Request, TestServer};

const CAPABILITIES: &str = "/api/v2/playback/capabilities";
const ME: &str = "/api/v2/account/me";
const FIRST_HEAD_START: u64 = 1000;

struct App {
    session: Mutex<Option<Arc<ApiSession>>>,
    login: Mutex<Result<String, StoreError>>,
    journal: PathBuf,
    deferred: Mutex<Vec<Deferred>>,
}

impl Around for Arc<App> {
    fn session(&self) -> Option<Arc<ApiSession>> {
        self.session.lock().unwrap().clone()
    }

    fn login_id(&self) -> Result<String, SessionError> {
        let login = self.login.lock().unwrap().clone();
        login.map_err(|_| SessionError::Impossible("Playback needs a saved account."))
    }

    fn journal(&self) -> Result<Option<PathBuf>, SessionError> {
        Ok(Some(self.journal.clone()))
    }

    fn deferred(&self, when: Deferred, _: SessionError) {
        self.deferred.lock().unwrap().push(when);
    }
}

/// An app that somebody signed in to.
struct Setting {
    server: TestServer,
    folder: Folder,
    app: Arc<App>,
    keeper: Keeper,
}

fn account(request: &Request) -> Option<Reply> {
    let is_me = request.path() == ME;
    is_me.then(|| reply(200, json!({ "id": "account", "username": "somebody" })))
}

fn setting(answer: impl Fn(&Request) -> Option<Reply> + Send + Sync + 'static) -> Setting {
    let server = TestServer::start(move |request| {
        let special = answer(request).or_else(|| account(request));
        special.unwrap_or_else(|| agreeable(request))
    });
    let folder = Folder::new();
    let app = Arc::new(App {
        session: Mutex::new(Some(login(&server))),
        login: Mutex::new(Ok("login".into())),
        journal: folder.journal(),
        deferred: Mutex::default(),
    });
    let keeper = Keeper::new(Box::new(app.clone()), NEVER, FIRST_HEAD_START);
    Setting {
        server,
        folder,
        app,
        keeper,
    }
}

fn login(server: &TestServer) -> Arc<ApiSession> {
    Arc::new(signed_in(&server.base, |_| {
        panic!("nothing is renewed here")
    }))
}

impl Setting {
    fn session(&self) -> Arc<ApiSession> {
        self.app.session.lock().unwrap().clone().unwrap()
    }

    fn prepare(&self) -> Result<Arc<Prepared>, SessionError> {
        self.keeper.prepare(&self.session(), None)
    }

    fn paths(&self) -> Vec<String> {
        let requests = self.server.requests();
        requests.iter().map(|it| it.path().to_owned()).collect()
    }
}

fn says(result: Result<Arc<Prepared>, SessionError>) -> &'static str {
    match result {
        Err(SessionError::Impossible(why)) => why,
        Err(_) => "something else",
        Ok(_) => "nothing",
    }
}

fn report(viewer: &Viewer, job: Job) -> Result<Reported, SessionError> {
    let (sender, heard) = std::sync::mpsc::channel();
    viewer.report(job, viewer.begin(), move |answer| {
        sender.send(answer).unwrap()
    });
    heard.recv().unwrap()
}

fn attach(viewer: &Viewer) {
    let place = Place {
        position: 12.0,
        is_paused: false,
    };
    let session = "session".to_owned();
    report(viewer, Job::Attach { session, place }).unwrap();
}

#[test]
fn a_viewer_is_prepared_once() {
    let setting = setting(|_| None);
    let first = setting.prepare().unwrap();
    assert_eq!(setting.paths(), [ME, CAPABILITIES]);
    assert_eq!(first.installation, "installation");
    assert_eq!(first.profile, "profile");
    assert!(Arc::ptr_eq(&first, &setting.prepare().unwrap()));
    assert_eq!(setting.paths().len(), 2);
}

#[test]
fn the_journal_says_whose_it_is() {
    let setting = setting(|_| None);
    attach(&setting.prepare().unwrap().viewer);
    let owner = &setting.folder.entry()["owner"];
    assert_eq!(
        *owner,
        super::player::owner(&format!("{}/", setting.server.base))
    );
}

#[test]
fn a_start_that_was_asked_for_early_asks_only_once() {
    let setting = setting(|_| None);
    let head_start = setting.keeper.begin_start().unwrap();
    let session = setting.session();
    let prepared = setting.keeper.prepare(&session, Some(&head_start));
    let prepared = prepared.unwrap();
    let number = head_start.of(&prepared.viewer);
    assert_eq!(number, Some(FIRST_HEAD_START));
    // The start itself takes the same answer.
    let stop = prepared.viewer.begin();
    let offer = prepared.viewer.plays().offer(number, None, &stop).unwrap();
    assert!(offer.is_early);
    let capabilities = setting.server.count(|it| it.path() == CAPABILITIES);
    assert_eq!(capabilities, 1);
}

#[test]
fn nothing_is_asked_early_when_nobody_can_play() {
    let setting = setting(|_| None);
    setting.session().sign_in().unwrap().use_profile(None, None);
    assert!(setting.keeper.begin_start().is_none());
    assert_eq!(says(setting.prepare()), "Playback needs an active profile.");
    *setting.app.session.lock().unwrap() = None;
    assert!(setting.keeper.begin_start().is_none());
    setting.keeper.replay_at_launch();
    assert_eq!(setting.paths().len(), 0);
    assert_eq!(setting.app.deferred.lock().unwrap().len(), 0);
}

#[test]
fn somebody_elses_early_answer_is_not_taken() {
    let setting = setting(|_| None);
    let head_start = setting.keeper.begin_start().unwrap();
    wait_until(|| !setting.server.requests().is_empty());
    let sign_in = setting.session().sign_in().unwrap().clone();
    sign_in.use_profile(Some("other".into()), None);
    let session = setting.session();
    let prepared = setting.keeper.prepare(&session, Some(&head_start));
    assert_eq!(head_start.of(&prepared.unwrap().viewer), None);
    let capabilities = setting.server.count(|it| it.path() == CAPABILITIES);
    assert_eq!(capabilities, 2);
}

#[test]
fn another_profile_gets_a_player_of_its_own_and_the_journal() {
    let setting = setting(|_| None);
    let first = setting.prepare().unwrap();
    attach(&first.viewer);
    let sign_in = setting.session().sign_in().unwrap().clone();
    sign_in.use_profile(Some("other".into()), None);
    let second = setting.prepare().unwrap();
    assert_eq!(second.profile, "other");
    assert!(!first.viewer.is_current() && second.viewer.is_current());
    assert!(!first.viewer.has_journal());
    let late = report(&first.viewer, Job::Replay {});
    assert!(matches!(late, Err(SessionError::Api(_))));
}

#[test]
fn what_a_viewer_asks_ends_with_them() {
    let setting = setting(|_| None);
    let viewer = setting.prepare().unwrap().viewer.clone();
    let stop = viewer.begin();
    assert!(!stop.is_stopped());
    viewer.close();
    assert!(stop.is_stopped());
    assert!(viewer.begin().is_stopped());
}

/// The same profile after a sign-in is another login: its journal entries aren't the last one's.
#[test]
fn a_new_sign_in_is_prepared_anew() {
    let setting = setting(|_| None);
    let first = setting.prepare().unwrap();
    *setting.app.login.lock().unwrap() = Ok("another".into());
    let second = setting.prepare().unwrap();
    assert!(!Arc::ptr_eq(&first, &second));
    attach(&second.viewer);
    assert_eq!(setting.folder.entry()["owner"]["login_id"], "another");
}

#[test]
fn a_login_that_is_not_the_open_one_is_not_prepared() {
    let setting = setting(|_| None);
    let last = setting.session();
    *setting.app.session.lock().unwrap() = Some(login(&setting.server));
    let refused = setting.keeper.prepare(&last, None);
    assert_eq!(says(refused), "The playback viewer changed.");
    assert_eq!(setting.paths().len(), 0);
}

/// Somebody else is chosen while the server is asked.
#[test]
fn a_viewer_who_leaves_meanwhile_is_not_prepared() {
    for asked in [ME, CAPABILITIES] {
        let place = Arc::new(Mutex::new(None::<Arc<ApiSession>>));
        let leaves = place.clone();
        let setting = setting(move |request| {
            let leaving = (request.path() == asked).then(|| leaves.lock().unwrap().take());
            if let Some(session) = leaving.flatten() {
                let sign_in = session.sign_in().unwrap().clone();
                sign_in.use_profile(Some("other".into()), None);
            }
            None
        });
        *place.lock().unwrap() = Some(setting.session());
        assert!(setting.prepare().is_err());
        assert!(!setting.folder.journal().exists());
        // The next one is prepared as if nothing had been.
        assert_eq!(setting.prepare().unwrap().profile, "other");
    }
}

#[test]
fn a_server_that_says_too_little_prepares_nobody() {
    let nameless = setting(|request| {
        (request.path() == CAPABILITIES).then(|| {
            let mut offered = capabilities();
            offered["installation_id"] = json!(" ");
            reply(200, offered)
        })
    });
    assert_eq!(
        says(nameless.prepare()),
        "The server has no installation id."
    );
    let accountless =
        setting(|request| (request.path() == ME).then(|| reply(200, json!({ "id": "" }))));
    assert_eq!(
        says(accountless.prepare()),
        "Load the signed-in account before creating a playback reporter."
    );
}

#[test]
fn a_login_that_was_never_saved_plays_nothing() {
    let setting = setting(|_| None);
    *setting.app.login.lock().unwrap() = Err(StoreError(1));
    assert_eq!(says(setting.prepare()), "Playback needs a saved account.");
}

/// A session that was left open by the app's end, as the next start finds it.
fn left_open(setting: &Setting) {
    let last = Keeper::new(Box::new(setting.app.clone()), NEVER, 0);
    attach(&last.prepare(&setting.session(), None).unwrap().viewer);
}

#[test]
fn a_launch_sends_the_stops_that_are_left() {
    let setting = setting(|_| None);
    left_open(&setting);
    setting.keeper.replay_at_launch();
    let stops = setting.server.count(|it| it.method == "DELETE");
    assert_eq!(stops, 1);
    assert_eq!(setting.folder.entry()["terminal"], true);
    assert_eq!(setting.app.deferred.lock().unwrap().len(), 0);
}

#[test]
fn a_stop_that_fails_again_holds_up_no_start() {
    let setting = setting(|request| {
        (request.method == "DELETE").then(|| problem(503, "unavailable", json!(null)))
    });
    left_open(&setting);
    setting.prepare().unwrap();
    assert_eq!(*setting.app.deferred.lock().unwrap(), [Deferred::AtAStart]);
    setting.keeper.replay_at_launch();
    assert_eq!(
        *setting.app.deferred.lock().unwrap(),
        [Deferred::AtAStart, Deferred::AtTheLaunch]
    );
}

#[test]
fn a_launch_that_is_refused_is_only_noted() {
    let setting = setting(|_| Some(Reply::status(403)));
    setting.keeper.replay_at_launch();
    assert_eq!(
        *setting.app.deferred.lock().unwrap(),
        [Deferred::AtTheLaunch]
    );
}

/// The journal has their names from before (`Uri.AbsoluteUri`): what was left unsent is sent by whoever has the same name.
#[test]
fn a_server_under_a_path_owns_its_stops_from_before() {
    let setting = setting(|request| {
        let is_me = request.path() == format!("/silo{ME}");
        is_me.then(|| reply(200, json!({ "id": "account", "username": "somebody" })))
    });
    let address = format!("{}/silo", setting.server.base);
    let session = Arc::new(signed_in(&address, |_| panic!("nothing is renewed here")));
    *setting.app.session.lock().unwrap() = Some(session);
    attach(&setting.prepare().unwrap().viewer);
    let owner = &setting.folder.entry()["owner"];
    assert_eq!(*owner, super::player::owner(&address));
}
