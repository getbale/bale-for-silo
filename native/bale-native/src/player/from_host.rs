//! What the program says to the player, through [`crate::program`]. Everything comes from the UI thread, and may come from inside
//! something that the program is asked. An error is an HRESULT; E_HANDLE: the visit is over.

use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

use bale_app::player_face::{Console, Opened, PlayerFace};
use bale_app::player_flow::order::{Event, Leave};
use bale_app::player_host::{Answer, Opening};
use bale_core::api_session::ApiSession;
use bale_core::player_subtitles::layout::Panel;
use bale_core::title_choice::AudioCapabilities;
use ui::win::UiThread;
use windows::UI::Composition::{Compositor, ContainerVisual};

use super::super::app_abi::window::session as login;
use super::super::{E_HANDLE, E_UNEXPECTED};
use super::controls::Controls;
use super::host::Host;
use super::prepared::{self, Prepared};
use super::subtitle_place::SubtitlePlace;
use super::subtitles::Subtitles;
use super::visit::{Beginning, Visit};
use super::{add, guarded, happen, next_number, visit, with};
use crate::console;

/// Opens the visit that the window made ready. `size`: of the place for the subtitles. None: nothing was made ready, and there
/// is nothing to play.
pub fn open(
    opening: Opening,
    host: Host,
    place: SubtitlePlace,
    size: Panel,
) -> Result<Option<u64>, i32> {
    let Some(prepared) = prepared::take() else {
        return Ok(None);
    };
    let begun = guarded(|| begin(prepared, opening, host, (place, size)));
    let begun = begun.ok_or(E_UNEXPECTED)?;
    begun.map(Some).map_err(|error| error.code().0)
}

fn begin(
    prepared: Prepared,
    opening: Opening,
    host: Host,
    (place, size): (SubtitlePlace, Panel),
) -> windows_core::Result<u64> {
    let ui = UiThread::current()?;
    let session = login::open();
    let server = session.as_ref().map(|session| session.address().to_owned());
    let session = session.unwrap_or_else(|| Arc::new(ApiSession::of_nobody()));
    let request = &prepared.request;
    let opened = Opened {
        title: Arc::clone(&prepared.title),
        library: prepared.library.clone(),
        file: request.launch.file_id.clone(),
        override_position: request.place,
        keeps_place: request.keeps_place,
        episode_number_end: prepared.episode_number_end,
        is_debug_url: request.debug_file.is_some(),
    };
    let console = Console {
        clock: opening.clock,
        server: server
            .as_ref()
            .map_or_else(String::new, |server| format!("{server}/")),
        display: console::here().and_then(console::Console::display_match),
        audio: AudioCapabilities::of_bale(),
    };
    let face = PlayerFace::new(opened, console, session.memory.settings.clone());
    let number = next_number();
    let beginning = Beginning {
        number,
        host: host.clone(),
        ui: ui.clone(),
        session,
        title: prepared.title,
        library: prepared.library,
        request: prepared.request,
        controls: Controls::new(face),
        subtitles: Subtitles::new(number, ui, host, place, size),
    };
    add(Rc::new(Visit::new(beginning, server)));
    Ok(number)
}

fn tell(player: u64, event: Event) -> Result<(), i32> {
    // What it says next may end it.
    visit(player).ok_or(E_HANDLE)?;
    happen(player, event);
    Ok(())
}

/// The place is on screen: the film starts.
pub fn loaded(player: u64) -> Result<(), i32> {
    tell(player, Event::Loaded)
}

/// It left the screen. The visit ends on its own from here.
pub fn left(player: u64) -> Result<(), i32> {
    super::left(player);
    tell(player, Event::LeaveScreen)
}

/// Windows suspends the app, and waits until the host is told that it can (`Ask::FinishSuspend`). An error: there is nothing to
/// wait for.
pub fn suspend(player: u64) -> Result<(), i32> {
    tell(player, Event::Suspend(Leave::Suspended))
}

pub fn resume(player: u64, is_in_background: bool) -> Result<(), i32> {
    tell(player, Event::Resume { is_in_background })
}

/// The answer to the question with this `number`. Each gets one, from inside the question or later.
pub fn answered(player: u64, number: u64, answer: Answer) -> Result<(), i32> {
    with(player, |visit| visit.host_answered(number, answer)).ok_or(E_HANDLE)
}

/// The visual for the film's picture (`Ask::ShowPicture`), of this size in pixels.
pub fn show_film(
    player: u64,
    film: u64,
    visual: ContainerVisual,
    size: (u32, u32),
) -> Result<(), i32> {
    let shown = with(player, |visit| visit.show_film(film, visual, size));
    shown.map(drop).ok_or(E_HANDLE)
}

/// The place for the subtitles has another size or scale. The film's size in it isn't read.
pub fn resize_subtitles(player: u64, size: Panel) -> Result<(), i32> {
    let resized = with(player, |visit| {
        visit.subtitles.resized(size);
        // After whatever is under way.
        visit.lay_out_subtitles();
    });
    resized.ok_or(E_HANDLE)
}

/// The place for the error (`Ask::OpenError`), of which [`resize_error`] says the size. `assets`: the app's own files.
pub fn open_error(
    player: u64,
    compositor: &Compositor,
    root: ContainerVisual,
    assets: &Path,
) -> Result<(), i32> {
    let opened = with(player, |visit| visit.error.open(compositor, root, assets));
    let opened = opened.ok_or(E_HANDLE)?;
    opened.map_err(|error| error.code().0)
}

/// The place for the error has a size, or another one.
pub fn resize_error(player: u64, size: (f32, f32), scale: f32) -> Result<(), i32> {
    with(player, |visit| visit.draw_error(size, scale)).ok_or(E_HANDLE)
}
