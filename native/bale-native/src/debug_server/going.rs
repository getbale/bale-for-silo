//! The window and the player for the commands that go somewhere (`bale_app::debug_server::going`).

use std::sync::mpsc::{RecvTimeoutError, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bale_app::debug_server::answer::Answer;
use bale_app::debug_server::going::{Act, AskedFile, NoTitle, Scene, Window};
use bale_app::host::Told;
use bale_app::navigation::Event;
use bale_app::navigation::host::Viewer;
use bale_app::player_flow::debug::{Command, DEBUG_FILE, DebugFile, NO_PIPELINE};
use bale_app::player_flow::request::PlayRequest;
use bale_app::player_host::debug_file;
use bale_core::api::{ApiError, Stop};
use bale_core::catalog::title::Title;
use bale_core::title_calls::TitleArguments;
use bale_core::title_choice::Launch;

use super::ui_thread::ask_within;
use super::{Server, screen};
use crate::abi::app_abi::window::{self, session as login, shown};
use crate::abi::app_abi::{calls, run, tell};
use crate::abi::focus_first_action;
use crate::abi::player::prepared::{self, Prepared};
use crate::abi::player::{self, debug_commands};

/// Held by the one command that is on its way.
static WAY: Mutex<()> = Mutex::new(());

impl Window for Server {
    fn way(&self) -> &Mutex<()> {
        &WAY
    }

    fn scene(&self, limit_ms: u64) -> Result<Scene, Answer> {
        ask_within(&self.ui, Duration::from_millis(limit_ms), scene)
    }

    fn act(&self, act: Act, limit_ms: u64) -> Result<(), Answer> {
        ask_within(&self.ui, Duration::from_millis(limit_ms), || do_it(act))
    }

    fn command_player(&self, player: u64, command: Command, limit_ms: u64) -> Option<Answer> {
        let until = Instant::now() + Duration::from_millis(limit_ms);
        let (sender, answer) = channel();
        let begins = move || debug_commands::command(player, command, sender);
        ask_within(&self.ui, Duration::from_millis(limit_ms), begins).ok()?;
        let left = until.saturating_duration_since(Instant::now());
        match answer.recv_timeout(left) {
            Ok(answer) => Some(answer),
            Err(RecvTimeoutError::Disconnected) => Some(Answer::conflict(NO_PIPELINE)),
            Err(RecvTimeoutError::Timeout) => None,
        }
    }

    fn read_title(&self, page: u64, id: &str, limit_ms: u64) -> Result<Arc<Title>, NoTitle> {
        let limit = Duration::from_millis(limit_ms);
        let session = ask_within(&self.ui, limit, move || run::session_of(page));
        // The page is gone, which whoever asks looks at first.
        let session = session
            .map_err(|_| NoTitle::TimedOut)?
            .ok_or(NoTitle::Gone)?;
        let arguments = TitleArguments::for_page(id.to_owned(), None);
        let stop = Arc::new(Stop::default());
        let stops = Arc::clone(&stop);
        let (sender, answer) = channel();
        let reads = calls::on_a_thread(move || {
            let titles = &session.memory.titles;
            let title = session.with_login(&stops, |api| titles.title_now(api, &arguments));
            _ = sender.send(title);
        });
        reads.map_err(|_| NoTitle::Failed)?;
        match answer.recv_timeout(limit) {
            Ok(Ok(title)) => Ok(title),
            Ok(Err(ApiError::Refused(refusal))) if refusal.status == 404 => Err(NoTitle::Gone),
            Ok(Err(_)) | Err(RecvTimeoutError::Disconnected) => Err(NoTitle::Failed),
            Err(RecvTimeoutError::Timeout) => {
                stop.stop();
                Err(NoTitle::TimedOut)
            }
        }
    }
}

// ---- On the window's thread

fn scene() -> Scene {
    let window = shown::shown().unwrap_or_default();
    let is_title = window.kind.as_deref() == Some("title") && !window.has_player;
    Scene {
        viewer: viewer(),
        title: window.page.filter(|_| is_title),
        player: player::coming(),
        screen: screen::outline(),
    }
}

/// None: nobody is signed in.
fn viewer() -> Option<Viewer> {
    let session = login::open()?;
    let is_signed_in = session.sign_in()?.known().is_signed_in;
    login::viewer().filter(|_| is_signed_in)
}

fn do_it(act: Act) {
    match act {
        Act::OpenHome => window::happen(Event::DebugHome),
        Act::OpenTitle(id) => window::happen(Event::DebugTitle { id }),
        Act::OpenFile(file) => open_file(file),
        Act::PickFile { page, file } => tell(page, Told::PickFile { file }),
        Act::Play { page, start } => tell(page, Told::Play { start }),
        Act::FocusPlay { page } => _ = run::handle_of(page).map(focus_first_action),
    }
}

fn open_file(file: AskedFile) {
    let Some(title) = debug_file::title(None) else {
        return;
    };
    let mut request = PlayRequest::new(Launch {
        file_id: Some(DEBUG_FILE.to_owned()),
        edition_id: None,
        audio_index: None,
        subtitle_index: None,
        starts_over: false,
    });
    request.place = file.start;
    request.keeps_place = true;
    request.debug_file = Some(Arc::new(DebugFile {
        plan: debug_file::plan(&file.address, None),
        subtitle: file.subtitle,
    }));
    prepared::put(Prepared {
        title,
        library: None,
        request,
        episode_number_end: None,
    });
    window::happen(Event::DebugPlayer);
}
