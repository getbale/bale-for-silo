//! The player's face (ABI 82): bale-app's player_face over the drawn player layer, for the player's page in C#. The page
//! opens one for each visit, tells it what happens to the film, gives it the keys, and closes it when it goes. Everything
//! here comes from the UI thread.
//!
//! - `facts(context, &facts)`: before every call into the face the page writes how things stand with the film.
//! - `ask(context, kind, number, value, text, length)`: what the page is to do ([`steps::Kind`]), one after another, before
//!   the call that led to it returns. The page may call the face again meanwhile.
//! - `layer(context, opens)`: the page makes its element for the drawing and calls `bale_player_open_layer` from there, or
//!   takes the drawing down. It must not call the face for anything else then, nor move the focus.

mod drawing;
mod steps;

#[cfg(feature = "debug-probes")]
mod debug;

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;
use std::sync::{Arc, Mutex, PoisonError};

use bale_app::player_face::facts::Facts;
use bale_app::player_face::guarded::GuardedFace;
use bale_app::player_face::request::Step;
use bale_app::player_face::{Console, Now, Opened, PlayerFace, Playing, Press};
use bale_core::abi_api::ApiSession;
use bale_core::api::Stop;
use bale_core::buffering::{Controller, Notice};
use bale_core::calendar_calls::clock::Region;
use bale_core::catalog::Page;
use bale_core::catalog::title::Title;
use bale_core::formatting::DisplayMatch;
use bale_core::models::DecodeClaim;
use bale_core::playback_stats::rows::ShelfArgs;
use bale_core::player_session::viewer::Viewer;
use bale_core::title_choice::AudioCapabilities;
use serde::Deserialize;
use ui::log;
use ui::player_content::Event;
use ui::win::UiThread;
use ui::win::player::{self, PlayerView};

use self::drawing::{Drawn, LayerState};
use super::app_abi::timers::Waiting;
use super::app_abi::{give, hold};
use super::{E_HANDLE, E_INVALIDARG, E_POINTER, E_UNEXPECTED, Kind, OK, S_FALSE, open_page, text};

type Ask = extern "C" fn(*mut c_void, i32, i64, f64, *const u8, usize);
type ReadFacts = extern "C" fn(*mut c_void, *mut Facts);
type LayerCall = extern "C" fn(*mut c_void, i32) -> i32;

/// The page's callbacks as it hands them over.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct HostCalls {
    context: *mut c_void,
    ask: Option<Ask>,
    facts: Option<ReadFacts>,
    layer: Option<LayerCall>,
}

// C# declares them again (Native/PlayerFace.cs in Bale.Core).
const _: () = assert!(size_of::<Facts>() == 56 && size_of::<HostCalls>() == 32);

#[derive(Clone, Copy)]
struct Host {
    context: *mut c_void,
    ask: Ask,
    facts: ReadFacts,
    layer: LayerCall,
}

impl Host {
    fn of(calls: HostCalls) -> Option<Self> {
        Some(Self {
            context: calls.context,
            ask: calls.ask?,
            facts: calls.facts?,
            layer: calls.layer?,
        })
    }

    fn facts(&self) -> Facts {
        let mut facts = Facts::unknown();
        (self.facts)(self.context, &raw mut facts);
        facts
    }
}

struct Open {
    /// Away while a call into it runs.
    face: Option<Box<GuardedFace>>,
    host: Host,
    layer: Rc<LayerState>,
    session: Arc<ApiSession>,
    ui: UiThread,
    /// Ends the visit's calls to the server.
    stop: Arc<Stop>,
    timer: Option<Waiting>,
    /// Of the last request to play the next episode, until the page takes it.
    next_title: Option<Arc<Title>>,
}

impl Drop for Open {
    fn drop(&mut self) {
        self.stop.stop();
    }
}

#[derive(Default)]
struct Players {
    last: u64,
    open: HashMap<u64, Open>,
}

thread_local! {
    static PLAYERS: RefCell<Players> = RefCell::default();
}

fn guarded(work: impl FnOnce() -> i32) -> i32 {
    catch_unwind(AssertUnwindSafe(work)).unwrap_or_else(|_| {
        log::write("the player's page panicked");
        E_UNEXPECTED
    })
}

fn with<T>(player: u64, work: impl FnOnce(&mut Open) -> T) -> Option<T> {
    PLAYERS.with_borrow_mut(|players| players.open.get_mut(&player).map(work))
}

/// One call into the face, and what follows from it. None: the player is closed, or the face is at work.
fn enter<T>(player: u64, work: impl FnOnce(&mut GuardedFace, Now) -> (T, Vec<Step>)) -> Option<T> {
    let (face, host, layer) = with(player, |open| {
        (open.face.take(), open.host, open.layer.clone())
    })?;
    let Some(mut face) = face else {
        log::write("the player's page called its face from inside a call");
        return None;
    };
    let facts = host.facts();
    let (answer, steps) = work(&mut face, (facts, &mut Drawn::new(host, layer)));
    with(player, |open| open.face = Some(face));
    steps::carry_out(player, steps);
    Some(answer)
}

/// [`enter`] for what the page needn't hear about.
fn tell(player: u64, work: impl FnOnce(&mut GuardedFace, Now) -> Vec<Step>) -> i32 {
    guarded(|| match enter(player, |face, now| ((), work(face, now))) {
        Some(()) => OK,
        None => E_HANDLE,
    })
}

/// Changes what the face knows, without a call that draws.
fn note(player: u64, work: impl FnOnce(&mut GuardedFace)) -> i32 {
    guarded(|| {
        let done = with(player, |open| open.face.as_deref_mut().map(work)).flatten();
        done.map_or(E_HANDLE, |()| OK)
    })
}

/// What the page says of itself, once.
#[derive(Deserialize)]
struct Opening {
    library: Option<String>,
    file: Option<String>,
    override_position: Option<f64>,
    keeps_place: bool,
    episode_number_end: Option<i64>,
    is_debug_url: bool,
    clock: Region,
    server: String,
    #[serde(flatten)]
    outputs: Outputs,
}

/// What the next episode's file and tracks are chosen for.
#[derive(Deserialize)]
struct Outputs {
    display: Option<DisplayMatch>,
    audio: AudioCapabilities,
}

impl Opening {
    fn face(self, title: Arc<Title>, session: &ApiSession) -> PlayerFace {
        let opened = Opened {
            title,
            library: self.library,
            file: self.file,
            override_position: self.override_position,
            keeps_place: self.keeps_place,
            episode_number_end: self.episode_number_end,
            is_debug_url: self.is_debug_url,
        };
        let console = Console {
            clock: self.clock,
            server: self.server,
            display: self.outputs.display,
            audio: self.outputs.audio,
        };
        PlayerFace::new(opened, console, session.memory.settings.clone())
    }
}

/// Opens the face of a visit to the player. It draws nothing before it is told something. `json` is [`Opening`].
///
/// # Safety
/// `session` is null, for nobody, or an open `bale_core_api_open` session. `title` is an open title of bale-core's, `json`
/// points to `length` bytes, and `player` is writable. `calls` is readable, and what is in it stays callable until the close.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_player_open(
    session: *const ApiSession,
    title: *const Page,
    json: *const u8,
    length: usize,
    calls: *const HostCalls,
    player: *mut u64,
) -> i32 {
    // SAFETY: the caller's promise.
    let (calls, title) = unsafe { (calls.as_ref(), title.as_ref()) };
    let (Some(host), Some(title), false) =
        (calls.copied().and_then(Host::of), title, player.is_null())
    else {
        return E_POINTER;
    };
    guarded(|| {
        // SAFETY: the caller's promise.
        let opening = unsafe { text(json, length) }.map(serde_json::from_str::<Opening>);
        let (Page::Title(title), Some(Ok(opening))) = (title, opening) else {
            return E_INVALIDARG;
        };
        let ui = match UiThread::current() {
            Ok(ui) => ui,
            Err(error) => return error.code().0,
        };
        // SAFETY: null, or open as the caller promises.
        let session = unsafe { hold(session) };
        let face = opening.face(Arc::clone(title), &session);
        let open = Open {
            face: Some(Box::new(GuardedFace::new(face))),
            host,
            layer: Rc::default(),
            session,
            ui,
            stop: Arc::default(),
            timer: None,
            next_title: None,
        };
        PLAYERS.with_borrow_mut(|players| {
            players.last += 1;
            players.open.insert(players.last, open);
            // SAFETY: checked non-null; writable as the caller promises.
            unsafe { player.write(players.last) };
        });
        OK
    })
}

/// The viewer has left: takes down what is drawn, and ends the calls to the server, but for the viewer's settings.
#[unsafe(no_mangle)]
pub extern "C" fn bale_player_close(player: u64) -> i32 {
    let told = tell(player, GuardedFace::shut_down);
    guarded(|| {
        drop(PLAYERS.with_borrow_mut(|players| players.open.remove(&player)));
        told
    })
}

/// Another attempt at the film begins. Its number is the page's own, and never comes again.
#[unsafe(no_mangle)]
pub extern "C" fn bale_player_begin_attempt(player: u64, number: u64) -> i32 {
    tell(player, |face, now| face.begin_attempt(number, now))
}

/// The page goes on with the plan that the play `attempt` has now, the first one or another. S_FALSE: the play is over.
///
/// # Safety
/// `viewer` is open (`bale_core_player_open`).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_player_take_plan(
    player: u64,
    viewer: *const Viewer,
    attempt: u64,
) -> i32 {
    // SAFETY: the caller's promise.
    let Some(viewer) = (unsafe { viewer.as_ref() }) else {
        return E_POINTER;
    };
    guarded(|| {
        let Some((plan, asked)) = viewer.playing(attempt) else {
            return S_FALSE;
        };
        let tracks = (asked.audio_track_index, asked.subtitle_track_index);
        let mut playing = Playing::new(plan, tracks);
        playing.decoders = asked.video_decode.iter().map(DecodeClaim::from).collect();
        note(player, |face| face.take_plan(Some(asked.file_id), playing))
    })
}

/// Ten times a second. S_FALSE: something stands before the buffering pill, which hides then.
#[unsafe(no_mangle)]
pub extern "C" fn bale_player_tick(player: u64) -> i32 {
    guarded(|| {
        let ticked = enter(player, |face, now| face.enter(now, false, PlayerFace::tick));
        match ticked {
            Some(true) => S_FALSE,
            Some(false) => OK,
            None => E_HANDLE,
        }
    })
}

/// What happened, where that says it all.
#[repr(u32)]
enum Told {
    /// The page began or ended to wait for the film.
    WaitChanged = 1,
    /// The first picture is there.
    FilmBegan = 2,
    FilmEnds = 3,
    HideSkipFeedback = 4,
    /// A track that the face asked for was tried, whatever became of it.
    PickEnded = 5,
    /// The viewer leaves the player or the app.
    RecordReturn = 6,
    HostFocusCame = 7,
    HostFocusLeft = 8,
    /// From the system's own controls.
    SystemSkipBack = 9,
    SystemSkipForward = 10,
}

impl Told {
    fn of(number: u32) -> Option<Self> {
        Some(match number {
            1 => Self::WaitChanged,
            2 => Self::FilmBegan,
            3 => Self::FilmEnds,
            4 => Self::HideSkipFeedback,
            5 => Self::PickEnded,
            6 => Self::RecordReturn,
            7 => Self::HostFocusCame,
            8 => Self::HostFocusLeft,
            9 => Self::SystemSkipBack,
            10 => Self::SystemSkipForward,
            _ => return None,
        })
    }
}

/// `what` is a [`Told`].
#[unsafe(no_mangle)]
pub extern "C" fn bale_player_tell(player: u64, what: u32) -> i32 {
    let Some(told) = Told::of(what) else {
        return E_INVALIDARG;
    };
    tell(player, |face, now| match told {
        Told::FilmBegan => face.film_began(now),
        Told::FilmEnds => face.film_ends(now),
        Told::RecordReturn => face.record_return(now),
        told => face.tell(now, |face, now| match told {
            Told::WaitChanged => face.wait_changed(now),
            Told::HideSkipFeedback => face.hide_skip_feedback(now),
            Told::PickEnded => face.pick_ended(now),
            Told::HostFocusCame => face.host_focus(true, now),
            Told::HostFocusLeft => face.host_focus(false, now),
            Told::SystemSkipBack => face.system_skip(false, now),
            Told::SystemSkipForward => face.system_skip(true, now),
            Told::FilmBegan | Told::FilmEnds | Told::RecordReturn => Vec::new(),
        }),
    })
}

const KEY_DOWN: u32 = 1;
const KEY_FIRST: u32 = 2;
const KEY_MODIFIER: u32 = 4;

fn press(key: i32, flags: u32) -> Press {
    Press {
        key,
        is_down: flags & KEY_DOWN != 0,
        is_first: flags & KEY_FIRST != 0,
        has_modifier: flags & KEY_MODIFIER != 0,
    }
}

fn key(player: u64, work: impl FnOnce(&mut GuardedFace, Now) -> (bool, Vec<Step>)) -> i32 {
    guarded(|| match enter(player, work) {
        Some(true) => S_FALSE,
        Some(false) => OK,
        None => E_HANDLE,
    })
}

/// A key, by the number that Windows has for it, before whatever has the focus gets it. S_FALSE: it goes no further.
#[unsafe(no_mangle)]
pub extern "C" fn bale_player_key(player: u64, number: i32, flags: u32) -> i32 {
    key(player, |face, now| face.key(press(number, flags), now))
}

/// The same for a key that came to the page's element with the drawing. `sent`: the one that the device sent, which Windows
/// may have changed into `number`.
#[unsafe(no_mangle)]
pub extern "C" fn bale_player_key_in_layer(player: u64, number: i32, sent: i32, flags: u32) -> i32 {
    let press = press(number, flags);
    key(player, |face, now| {
        face.enter(now, false, |face, now| face.key_in_layer(press, sent, now))
    })
}

/// Back, from wherever it comes. Leaving the player is one of the page's requests.
#[unsafe(no_mangle)]
pub extern "C" fn bale_player_back(player: u64) -> i32 {
    tell(player, GuardedFace::back)
}

/// The system's Play or Pause. S_FALSE: it counts. OK: the key of the same press was here already.
#[unsafe(no_mangle)]
pub extern "C" fn bale_player_accepts_system_toggle(player: u64, now_ms: i64) -> i32 {
    guarded(|| {
        let accepts = with(player, |open| {
            let face = open.face.as_deref_mut();
            face.is_some_and(|face| face.accepts_system_toggle(now_ms))
        });
        if accepts == Some(true) { S_FALSE } else { OK }
    })
}

/// How the pill of the page's buffering controller stands. `has_come`: it has just come up.
///
/// # Safety
/// `controller` is null, for none, or an open one of bale-core's.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_player_quality_pill(
    player: u64,
    controller: *const Mutex<Controller>,
    has_come: i32,
) -> i32 {
    // SAFETY: the caller's promise.
    let pill = unsafe { controller.as_ref() }.and_then(|controller| {
        let controller = controller.lock().unwrap_or_else(PoisonError::into_inner);
        controller.pill()
    });
    tell(player, |face, now| {
        face.tell(now, |face, now| {
            if has_come != 0 {
                face.quality_pill_came(pill, now)
            } else {
                face.quality_pill(pill, now)
            }
        })
    })
}

/// The buffering controller lowered the quality, or it can't.
#[unsafe(no_mangle)]
pub extern "C" fn bale_player_quality_notice(player: u64, is_lowered: i32) -> i32 {
    let notice = if is_lowered != 0 {
        Notice::Lowered
    } else {
        Notice::CantLower
    };
    tell(player, |face, now| {
        face.tell(now, |face, now| face.quality_changed(notice, now))
    })
}

/// Another track plays, or closed captions were found or switched. `subtitles`: the page's (`bale_ui_subtitles_open`).
#[unsafe(no_mangle)]
pub extern "C" fn bale_player_tracks(player: u64, subtitles: u64) -> i32 {
    let captions = super::subtitles_abi::captions(subtitles);
    tell(player, |face, now| face.tracks(captions, now))
}

/// The console's outputs, before the next episode's tracks are chosen for them. `json` is [`Outputs`].
///
/// # Safety
/// `json` points to `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_player_outputs(player: u64, json: *const u8, length: usize) -> i32 {
    // SAFETY: the caller's promise.
    let outputs = unsafe { text(json, length) }.map(serde_json::from_str::<Outputs>);
    let Some(Ok(outputs)) = outputs else {
        return E_INVALIDARG;
    };
    note(player, |face| {
        face.outputs_changed(outputs.audio, outputs.display);
    })
}

/// The playback's figures, once the face has asked for them and every second while it shows them. `json` is bale-core's
/// `ShelfArgs`; null when they can't be read.
///
/// # Safety
/// `json` is null or points to `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_player_figures(player: u64, json: *const u8, length: usize) -> i32 {
    // SAFETY: the caller's promise.
    let figures = unsafe { text(json, length) }.map(serde_json::from_str::<ShelfArgs>);
    let Ok(figures) = figures.transpose() else {
        return E_INVALIDARG;
    };
    tell(player, |face, now| {
        face.tell(now, |face, now| face.figures(figures.as_ref(), now))
    })
}

const SHOWS_FIGURES: i32 = 1;
const SHOWS_WAIT: i32 = 2;

/// What the page asks before it goes on: the bits above.
#[unsafe(no_mangle)]
pub extern "C" fn bale_player_shows(player: u64) -> i32 {
    guarded(|| {
        let shows = with(player, |open| {
            let face = open.face.as_deref().and_then(GuardedFace::awake)?;
            let figures = i32::from(face.shows_figures()) * SHOWS_FIGURES;
            Some(figures | (i32::from(face.shows_wait()) * SHOWS_WAIT))
        });
        shows.flatten().unwrap_or(0)
    })
}

/// What the figures say of the subtitles; give the text back to `bale_ui_free`. S_FALSE: nothing.
///
/// # Safety
/// `name` and `length` are writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_player_subtitles_name(
    player: u64,
    name: *mut *mut u8,
    length: *mut usize,
) -> i32 {
    let read = |open: &mut Open| {
        let face = open.face.as_deref().and_then(GuardedFace::awake)?;
        face.subtitles_in_figures()
    };
    // SAFETY: the caller's promise.
    unsafe { give(name, length, || with(player, read).flatten()) }
}

/// The title that goes with the request to play the next episode, once: a title of bale-core's, which the page frees.
#[unsafe(no_mangle)]
pub extern "C" fn bale_player_next_title(player: u64) -> *const Page {
    let title = with(player, |open| open.next_title.take()).flatten();
    title.map_or(std::ptr::null(), |title| {
        Box::into_raw(Box::new(Page::Title(title))).cast_const()
    })
}

/// Opens the drawn layer in `container`, as `bale_ui_open` a page: only while the page is asked for it. Keys of the layer go
/// to `bale_player_key_in_layer`; suspending, the accent and closing go through `handle`, as for every page.
///
/// # Safety
/// As `bale_ui_open`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_player_open_layer(
    player: u64,
    compositor: *mut c_void,
    container: *mut c_void,
    width: f32,
    height: f32,
    scale: f32,
    assets: *const u8,
    assets_length: usize,
    handle: *mut u64,
) -> i32 {
    let Some(layer) = with(player, |open| open.layer.clone()) else {
        return E_HANDLE;
    };
    let mut number = 0;
    // SAFETY: the caller's promises, passed on.
    let opened = unsafe {
        open_page(
            (compositor, container),
            (width, height, scale),
            (assets, assets_length),
            handle,
            |host| {
                number = host.handle;
                let events = Arc::new(move |event: Event| drawn(player, number, event));
                let view = PlayerView::new(
                    &host.compositor,
                    &host.root,
                    host.size,
                    &host.assets.join("Fonts"),
                    UiThread::current()?,
                    events,
                )?;
                player::install(view);
                Ok(Kind::Player)
            },
        )
    };
    if opened == OK {
        layer.opened(number, (f64::from(width), f64::from(height)));
    }
    opened
}

/// The drawn controls say something. They post it, so that it is never inside another call.
fn drawn(player: u64, handle: u64, event: Event) {
    let is_current = with(player, |open| open.layer.handle() == Some(handle));
    if is_current == Some(true) {
        tell(player, |face, now| {
            face.tell(now, |face, now| face.drawn(event, now))
        });
    }
}

/// The page's element with the drawing has another size, in its own units.
#[unsafe(no_mangle)]
pub extern "C" fn bale_player_resize(player: u64, width: f32, height: f32, scale: f32) -> i32 {
    let Some(layer) = with(player, |open| open.layer.clone()) else {
        return E_HANDLE;
    };
    if let Some(handle) = layer.handle() {
        super::bale_ui_resize(handle, width, height, scale);
        layer.resized((f64::from(width), f64::from(height)));
    }
    tell(player, |face, now| face.tell(now, PlayerFace::resized))
}
