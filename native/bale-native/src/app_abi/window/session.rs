//! The app's session (bale_core::app_session) as the window runs it: what the way between the pages and the pages want of it
//! is done here ([`bale_app::session_calls`]), what waits for a server runs on a thread of its own, and what changes is told to
//! the pages and to the host, whose player follows. Everything is on the UI thread, but for what [`Hears`] hears.

use std::sync::{Arc, mpsc};

use bale_app::host::{SignInDevice, Told};
use bale_app::in_session::household;
use bale_app::in_session::kept::{self, Keeper};
use bale_app::navigation::Event;
use bale_app::navigation::host::{Answer, Call, Host, Taken, Taker, Viewer};
use bale_app::navigation::target::{Facts, Needs, Target};
use bale_app::session_calls::{self, Done, Sessions};
use bale_app::window::host::Ask;
use bale_core::abi_api::ApiSession;
use bale_core::app_session::{self, Listener, News};
use bale_core::app_storage;
use bale_core::connection_speed::Why;
use bale_core::sign_in::SignIn;
#[cfg(feature = "debug-probes")]
use bale_core::sign_in::Viewer as WhoActs;
use ui::log;
use ui::win::UiThread;

use super::{
    answer, connection, guarded, happen, keys, log_refused, questions, run, this_xbox, way, with,
};
use crate::abi::app_abi::{calls, create, tell};
use crate::abi::player;
use crate::console;

pub struct Session;

/// The login that is open and who acts with it, by their numbers. Another viewer has others.
#[cfg(feature = "debug-probes")]
pub type Whose = Option<(u64, Option<WhoActs>)>;

/// Everything that is signed in, or made up.
pub fn sessions() -> Sessions {
    Sessions {
        app: app_session::here().cloned(),
        #[cfg(feature = "debug-probes")]
        made_up: app_session::preview::latest(),
        #[cfg(not(feature = "debug-probes"))]
        made_up: None,
    }
}

/// The open login.
pub fn open() -> Option<Arc<ApiSession>> {
    app_session::here()?.client()
}

/// The open login and its profile; None when no server is open.
pub fn viewer() -> Option<Viewer> {
    let session = open()?;
    let known = session.sign_in().map(|sign_in| sign_in.known());
    Some(Viewer {
        session: session.id(),
        profile: known.and_then(|known| known.profile),
    })
}

/// What a server gets to know of this Xbox.
pub fn device() -> SignInDevice {
    if let Some(device) = with(|window| window.device.clone()).flatten() {
        return device;
    }
    let device = this_xbox::sign_in_device();
    with(|window| window.device.clone_from(&device));
    device.unwrap_or_default()
}

impl Host for Session {
    fn viewer(&self) -> Option<Viewer> {
        viewer()
    }

    fn make(&mut self, target: &Target, from: Option<u64>) -> Option<u64> {
        let session = session_for(target, from)?;
        session_calls::page_comes(target, &session);
        let mut facts = target.needs().and_then(kept_facts).unwrap_or_default();
        let app = app_session::here().map(Arc::as_ref);
        household::start(target, &mut facts, &session, app);
        let profile = viewer().and_then(|viewer| viewer.profile);
        let made = create(session, target.start(profile.as_deref(), facts));
        made.inspect_err(|error| log::write(&format!("no page {}: {error}", target.kind())))
            .ok()
    }

    fn call(&mut self, call: Call) -> Answer {
        does(call)
    }

    fn takes_back(&mut self, whose: Taker) -> Taken {
        let is_taken = match whose {
            Taker::Layer => keys::layer_takes_back(),
            Taker::Page(page) => return keys::page_takes_back(page),
            // The host has the debug server's sample of Home, which is in the player's place.
            Taker::Player => {
                player::takes_back()
                    || answer::<Answer>(&Ask::PlayerBack).is_some_and(|answer| answer.is_done)
            }
            Taker::Menu(shell) => run::back(shell, true, false),
            Taker::Bar(shell) => run::back(shell, false, keys::page_has_focus()),
        };
        if is_taken { Taken::Yes } else { Taken::No }
    }
}

/// What this Xbox kept for a new page. None: nobody is signed in, or it can't be read.
fn kept_facts(needs: Needs) -> Option<Facts> {
    let keeper = Keeper::of(open()?.as_ref());
    let languages = || console::here().map(console::Console::languages);
    let languages = || languages().unwrap_or_default();
    let facts = kept::facts(&needs, &keeper, app_storage::here(), languages);
    facts.inspect_err(|error| log_refused(*error)).ok()
}

/// The login that a page reads with. Pages about accounts have none, and made-up profiles are nobody's.
fn session_for(target: &Target, from: Option<u64>) -> Option<Arc<ApiSession>> {
    let of_opener = || from.and_then(run::session_of);
    if target.is_nobodys() {
        return Some(Arc::new(ApiSession::of_nobody()));
    }
    if target.is_sample_household() {
        // A profile's form shares the household of the page that opened it.
        return Some(of_opener().unwrap_or_else(|| Arc::new(ApiSession::of_nobody())));
    }
    of_opener().or_else(open)
}

// ---- What is wanted of it

/// Does a call: the session's and the window's questions here, the others at the host.
pub fn does(call: Call) -> Answer {
    let done = |is_done| Answer {
        is_done,
        ..Answer::default()
    };
    match call {
        Call::OpenPage => return finish(open_page()),
        Call::AskToLeave => return done(questions::ask_to_leave()),
        Call::AskToSignOut => {
            questions::ask_to_sign_out();
            return done(true);
        }
        Call::CloseQuestion => {
            questions::close();
            return done(true);
        }
        _ => {}
    }
    match session_calls::call(call, &sessions()) {
        Ok(done) => finish(done),
        Err(call) => match *call {
            Call::MakePlayer { page, play } => Answer {
                is_done: player::prepared::prepare(page, play),
                ..Answer::default()
            },
            Call::LoadPlay {
                page,
                content_id,
                library,
            } => {
                player::prepared::load(page, content_id, library);
                Answer::default()
            }
            call => ask_host(call),
        },
    }
}

fn ask_host(call: Call) -> Answer {
    let is_shell = matches!(call, Call::ShellComes);
    let answer = answer(&Ask::Call(call)).unwrap_or_default();
    if is_shell {
        player::session::replay_at_launch();
        connection::follow_network();
        connection::check(Why::SignIn);
    }
    answer
}

/// The first time this also reads what is saved, before anything else asks for it.
fn open_page() -> Done {
    let opening = app_session::open_page(device().headers);
    let app = app_session::here();
    if let (Some(app), Some(ui)) = (app, with(|window| window.ui.clone())) {
        app.listen(Box::new(Hears(ui)));
    }
    session_calls::page_to_open(opening, app.map(Arc::as_ref))
}

/// Passes on what came of something.
pub fn finish(done: Done) -> Answer {
    for note in &done.notes {
        log::write(note);
    }
    #[cfg(feature = "debug-probes")]
    follow();
    for (page, told) in done.tells {
        tell(page, told);
    }
    if let Some(event) = done.event {
        happen(event);
    }
    if let (Some(later), Some(ui)) = (done.later, with(|window| window.ui.clone())) {
        let run = move || {
            let done = later();
            ui.post(move || _ = guarded("what a server said", || finish(done)));
        };
        if let Err(error) = calls::on_a_thread(run) {
            log::write(&format!("the session: no thread: {error}"));
        }
    }
    done.answer
}

/// Says to the host whom the debug server goes by now, when that is somebody else.
#[cfg(feature = "debug-probes")]
fn follow() {
    let whose = open().map(|session| {
        let viewer = session.sign_in().map(|sign_in| sign_in.known().viewer);
        (session.id(), viewer)
    });
    if with(|window| window.told.replace(whose) != Some(whose)) == Some(true) {
        super::ask(&Ask::Session);
    }
}

// ---- What happens to it

/// What the session says, on any thread.
struct Hears(UiThread);

impl Listener for Hears {
    fn heard(&self, news: News) {
        match news {
            News::List => list_changed_later(&self.0, false),
            News::Reachability => {
                (self.0).post(|| _ = guarded("the server's silence", tell_reachability));
            }
            News::ServerVersion => {
                let known = app_session::here().and_then(|app| app.known().server_version);
                let version = known.as_deref().unwrap_or("unknown");
                log::write(&format!("Server version {version}"));
            }
            News::Network => log::write("film network: another network"),
        }
    }

    fn login_over(&self, sign_in: &Arc<SignIn>) {
        let (done, is_done) = mpsc::channel::<()>();
        let sign_in = Arc::clone(sign_in);
        self.0.post_urgent(move || {
            guarded("a login that is over", || login_over(&sign_in));
            drop(done);
        });
        // It ends when that has run, or never will.
        _ = is_done.recv();
    }
}

/// TvAppNavigation.kt collects TokenManager.sessionExpired outside every page and route. It is no sign-out (AccountEntry.kt
/// needsSignIn): the account stays saved and asks to sign in again.
fn login_over(sign_in: &Arc<SignIn>) {
    let Some(app) = app_session::here() else {
        return;
    };
    let is_over = app.expire(sign_in);
    #[cfg(feature = "debug-probes")]
    follow();
    match is_over {
        Ok(true) => happen(Event::LoginOver),
        Ok(false) => {}
        Err(error) => log::write(&format!("Session expiry navigation: {error}")),
    }
}

fn tell_reachability() {
    let is_offline = app_session::here().is_some_and(|app| app.known().is_unreachable);
    let shell = with(|window| window.stage.shell().map(|shell| shell.app)).flatten();
    if let Some(shell) = shell {
        tell(shell, Told::Reachability { is_offline });
    }
}

/// The servers and accounts are others than before: the page about them gets them.
fn list_changed_later(ui: &UiThread, is_sample: bool) {
    ui.post(move || _ = guarded("the saved servers", || tell_list(is_sample)));
}

fn tell_list(is_sample: bool) {
    let page = with(|window| window.stage.page().map(|page| page.app)).flatten();
    let shows_it =
        |target: &Target| target.is_nobodys() && target.is_sample_connection() == is_sample;
    let page = page.filter(|page| way(|way| way.target(*page).is_some_and(shows_it)) == Some(true));
    let sessions = sessions();
    if let (Some(page), Some(list)) = (page, sessions.list(is_sample)) {
        tell(page, Told::Saved(Box::new((*list.state()).clone())));
    }
}

/// Each of the debug server's previews of the pages about accounts has servers and accounts of its own.
#[cfg(feature = "debug-probes")]
pub fn begin_preview(event: &Event) {
    use bale_app::navigation::Preview;
    let is_about_accounts = matches!(
        event,
        Event::DebugPreview {
            preview: Preview::Accounts | Preview::ChangeAccount | Preview::SignIn { .. }
        }
    );
    if let (true, Some(ui)) = (is_about_accounts, with(|window| window.ui.clone())) {
        app_session::preview::renew(move || list_changed_later(&ui, true));
    }
}
