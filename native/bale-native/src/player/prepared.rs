//! What the next player opens with: the window has it made ready before it shows the player.

use std::cell::RefCell;
use std::sync::Arc;

use bale_app::card_play::{self, CardPlay, Playable};
use bale_app::host::{Play, ToastKind};
use bale_app::navigation::Event;
use bale_app::overlays::host::Ask as LayerAsk;
use bale_app::player_face::request::NextPlay;
use bale_app::player_flow::errors::Trouble;
use bale_app::player_flow::order::Number;
use bale_app::player_flow::request::PlayRequest;
use bale_core::catalog::title::Title;

use super::super::app_abi::window::{self, session as login, way};
use super::super::app_abi::{calls, overlays, run};
use super::session;
use crate::console::{self, Console};

pub struct Prepared {
    pub title: Arc<Title>,
    /// The one it is opened from.
    pub library: Option<String>,
    pub request: PlayRequest,
    /// The last episode its file plays, when the page it comes from knows that.
    pub episode_number_end: Option<i64>,
}

#[derive(Default)]
struct Preparing {
    next: Option<Prepared>,
    /// What went out for the player while its page still read the title.
    head_start: Option<Number>,
    /// The page that loads a card's title to play it.
    loading: Vec<u64>,
}

thread_local! {
    static PREPARING: RefCell<Preparing> = RefCell::default();
}

/// The player that comes takes it.
pub fn take() -> Option<Prepared> {
    PREPARING.with_borrow_mut(|preparing| preparing.next.take())
}

/// What it will play, for the debug server: the title, and the version if one was chosen. None: no player was made ready.
#[cfg(feature = "debug-probes")]
pub fn plays<T>(read: impl FnOnce(Option<(&str, Option<&str>)>) -> T) -> T {
    PREPARING.with_borrow(|preparing| {
        let plays = |next: &'_ Prepared| {
            let file = next.request.launch.file_id.clone();
            (next.title.content_id.clone(), file)
        };
        let plays = preparing.next.as_ref().map(plays);
        read(
            plays
                .as_ref()
                .map(|(title, file)| (title.as_str(), file.as_deref())),
        )
    })
}

pub fn put(prepared: Prepared) {
    PREPARING.with_borrow_mut(|preparing| preparing.next = Some(prepared));
}

/// The next episode, which has the same way back.
pub fn put_next(next: NextPlay, library: Option<String>, head_start: Option<Number>) {
    let mut request = PlayRequest::new(next.launch);
    request.head_start = head_start;
    put(Prepared {
        title: next.title,
        library,
        request,
        episode_number_end: next.episode_number_end,
    });
}

/// A page is about to ask for the player.
pub fn begin_head_start() {
    let number = session::begin_head_start();
    PREPARING.with_borrow_mut(|preparing| preparing.head_start = Some(number));
}

/// Makes a player ready with a title that the page has, on the file and the tracks it chose. False: it has no such title.
pub fn prepare(page: u64, play: Play) -> bool {
    let head_start = PREPARING.with_borrow_mut(|preparing| preparing.head_start.take());
    let title = run::with(page, |page| page.handed_title(&play.content_id).cloned());
    let Some(title) = title.flatten() else {
        session::write("Rust page: player handoff: the page has no such title");
        return false;
    };
    let mut request = PlayRequest::new(play.tracks);
    request.place = play.start;
    request.keeps_place = play.is_exact;
    request.head_start = head_start;
    put(Prepared {
        title,
        library: play.library,
        request,
        episode_number_end: play.episode_number_end,
    });
    true
}

// ---- Play in a card's menu

/// Starts a title without its page. One at a time: a second Play while the first one's title loads does nothing.
pub fn load(page: u64, content_id: String, library: Option<String>) {
    let (Some(session), Some(ui)) = (run::session_of(page), window::ui()) else {
        return;
    };
    let is_new = PREPARING.with_borrow_mut(|preparing| {
        let is_new = !preparing.loading.contains(&page);
        if is_new {
            preparing.loading.push(page);
        }
        is_new
    });
    if !is_new {
        return;
    }
    let head_start = session::begin_head_start();
    let play = CardPlay {
        content_id,
        library,
        audio_language: session
            .memory
            .settings
            .known()
            .playback
            .known_audio_language(),
        display_match: console::here().and_then(Console::display_match),
    };
    calls::ask(session, ui, Arc::default(), play, move |play, answer| {
        super::guarded(|| {
            let answer = answer.map_err(Trouble::from);
            loaded(page, play.library, head_start, answer);
        });
    });
}

fn loaded(
    page: u64,
    library: Option<String>,
    head_start: Number,
    answer: Result<Playable, Trouble>,
) {
    PREPARING.with_borrow_mut(|preparing| preparing.loading.retain(|loads| *loads != page));
    if let Err(trouble) = &answer {
        let (name, hresult) = (trouble.name, trouble.hresult);
        session::write(&format!(
            "Rust page: play handoff type={name} hr=0x{hresult:08X}"
        ));
        return fail();
    }
    // A page, Back or another profile while the title loaded owns the next screen: never open over that.
    let viewer = login::viewer();
    let is_current = way(|way| way.visit(page, viewer.as_ref()).is_current) == Some(true);
    let is_left = run::shown(page, |shown| shown.is_left) != Some(false);
    if is_left || !is_current {
        return;
    }
    let Ok(Some((title, launch))) = answer else {
        return fail();
    };
    let mut request = PlayRequest::new(launch);
    request.head_start = Some(head_start);
    put(Prepared {
        title,
        library,
        request,
        episode_number_end: None,
    });
    window::happen(Event::PlayReady { page });
}

fn fail() {
    overlays::ask(LayerAsk::Toast {
        title: card_play::FAILED.to_owned(),
        detail: None,
        kind: ToastKind::Info,
    });
}
