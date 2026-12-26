//! The pages whose logic is Rust (native/bale-app; docs/rust-app-plan.md). The host makes an app page when it goes
//! somewhere, opens it in a container when it comes on screen, and frees it when there is no way back to it. Keys, focus,
//! resizing and closing go through the drawn page's handle, as for every page.
//!
//! - `bale_app_grid_create(session, json, length, &app)`: `json` is `bale_app::grid_page::Start`.
//! - `bale_app_open(app, compositor, container, width, height, scale, assets, assets_length, json, length, requests,
//!   &handle)`: `json` is `Attach`. `requests(text, length)` gets what the host is to do while the page is on screen,
//!   `Request`'s JSON: on the UI thread, never inside a call to the DLL.
//! - `bale_app_tell(app, json, length)`: `json` is `Told`.
//! - `bale_app_menu_card(app, &text, &length)`: the facts of the card with focus (`PageCard`), for its menu; S_FALSE when
//!   it has none.
//! - `bale_app_free(app)`: from any thread.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use bale_app::grid_page::saved::SavedLists;
use bale_app::grid_page::step::{Attach, Draw, Event, Request, Step, Told};
use bale_app::grid_page::{GridPage, Start};
use bale_core::abi_api::ApiSession;
use bale_core::abi_pictures;
use bale_core::api::{Api, ApiError, Stop};
use bale_core::catalog::address::Address;
use bale_core::grid_calls;
#[cfg(feature = "debug-probes")]
use bale_core::http_request::Failure;
use ui::grid_content;
use ui::log;
use ui::win::UiThread;
use ui::win::grid::{self, GridView};
use windows::Foundation::TypedEventHandler;
use windows::System::{DispatcherQueue, DispatcherQueueTimer};

use super::{
    E_HANDLE, E_INVALIDARG, E_POINTER, E_UNEXPECTED, Kind, OK, S_FALSE, STATE, grid_view, guard,
    open_page, text,
};

/// What the host is to do for the page on screen, as JSON.
pub type Requests = extern "C" fn(json: *const u8, length: usize);

/// How long a card keeps focus before its title is read ahead (behavior-spec TM-5).
const REST: Duration = Duration::from_millis(150);

struct App {
    page: GridPage,
    session: Arc<ApiSession>,
}

/// The page on screen.
struct Shown {
    app: u64,
    /// The drawn page's.
    handle: u64,
    requests: Requests,
    /// Ends its reads when it leaves.
    stop: Arc<Stop>,
}

#[derive(Default)]
struct Apps {
    created: u64,
    pages: HashMap<u64, App>,
    saved: SavedLists,
    shown: Option<Shown>,
    timer: Option<DispatcherQueueTimer>,
    /// Whose card rests, and its ticket.
    rest: Option<(u64, u64)>,
}

thread_local! {
    static APPS: RefCell<Apps> = RefCell::default();
}

/// The thread the pages are on.
static UI: OnceLock<UiThread> = OnceLock::new();

/// Gives the page an event, and does what it says.
fn step(app: u64, event: Event) {
    let steps = APPS.with_borrow_mut(|apps| {
        let page = apps.pages.get_mut(&app)?;
        Some(page.page.step(event))
    });
    for step in steps.into_iter().flatten() {
        carry_out(app, step);
    }
}

/// [`step`] for the thread's own calls: a panic ends the page alone.
fn step_later(app: u64, event: Event) {
    guard("app page", || {
        step(app, event);
        OK
    });
}

fn carry_out(app: u64, step: Step) {
    match step {
        Step::Draw(draw) => {
            if handle_of(app).is_some() {
                grid_view("app page", |view| draw_on(view, draw));
            }
        }
        Step::Read { serial, cards, ask } => {
            let generation = ask.generation;
            let read = move |api: Api| {
                #[cfg(feature = "debug-probes")]
                if FAIL_NEXT_READ.swap(false, std::sync::atomic::Ordering::Relaxed) {
                    return Err(ApiError::NoAnswer(Failure::Other));
                }
                grid_calls::read(api, &cards, &ask)
            };
            work(app, "a page of cards", read, move |answer| Event::Read {
                serial,
                generation,
                answer,
            });
        }
        Step::ReadFacets { ticket, arguments } => work(
            app,
            "the filters",
            move |api| grid_calls::facets(api, &arguments),
            move |answer| Event::Facets {
                ticket,
                facets: answer.ok(),
            },
        ),
        Step::Pictures(pictures) => {
            if let Some(handle) = handle_of(app) {
                for (key, address) in pictures {
                    picture(handle, key, address.as_ref());
                }
            }
        }
        Step::Rest { ticket } => rest(app, ticket),
        Step::Ask(request) => ask(app, &request),
    }
}

/// The drawn page's handle while `app` is on screen.
fn handle_of(app: u64) -> Option<u64> {
    APPS.with_borrow(|apps| {
        let shown = apps.shown.as_ref().filter(|shown| shown.app == app)?;
        Some(shown.handle)
    })
}

fn draw_on(view: &mut GridView, draw: Draw) -> windows_core::Result<()> {
    match draw {
        Draw::Header(header) => view.set_header(header),
        Draw::State(state) => view.set_state(state),
        Draw::Action(label) => view.set_action(label.map(str::to_owned)),
        Draw::More(more) => view.set_more(more),
        Draw::Items {
            drawn,
            append,
            focus,
        } => view.set_items(drawn.items, drawn.badges, drawn.sections, append, focus),
        Draw::Card { index, item } => view.set_card(index, item),
        Draw::FocusItem(index) => view.focus_item(index),
        Draw::FocusControl(index) => view.focus_control(index),
    }
}

/// Runs a call to the server on a thread of its own, and gives the page the event its answer makes. A page that has left
/// the screen ignores it.
fn work<T: Send + 'static>(
    app: u64,
    what: &'static str,
    call: impl Fn(Api) -> Result<T, ApiError> + Send + 'static,
    event: impl FnOnce(Result<T, ApiError>) -> Event + Send + 'static,
) {
    let started = APPS.with_borrow(|apps| {
        let shown = apps.shown.as_ref().filter(|shown| shown.app == app)?;
        let session = Arc::clone(&apps.pages.get(&app)?.session);
        Some((session, Arc::clone(&shown.stop)))
    });
    let (Some((session, stop)), Some(ui)) = (started, UI.get().cloned()) else {
        return;
    };
    let run = move || {
        let run = AssertUnwindSafe(|| session.with_login(&stop, call));
        let answer = catch_unwind(run).unwrap_or(Err(ApiError::Unreadable));
        if let Err(error) = &answer {
            log::write(&format!("{what}: {}", kind_of(error)));
        }
        ui.post(move || step_later(app, event(answer)));
    };
    let spawned = std::thread::Builder::new()
        .name("bale-app".into())
        .spawn(run);
    if let Err(error) = spawned {
        // The page keeps its skeleton. Out of threads, the app has other troubles.
        log::write(&format!("{what}: no thread: {error}"));
    }
}

/// Why there is no answer, without what the server or the address says.
fn kind_of(error: &ApiError) -> String {
    match error {
        ApiError::Stopped => "stopped".to_owned(),
        ApiError::NoAnswer(failure) => format!("no answer ({failure:?})"),
        ApiError::Refused(refusal) => format!("refused with {}", refusal.status),
        ApiError::Unreadable | ApiError::Invalid(_) | ApiError::OtherQuery => {
            "an answer that can't be read".to_owned()
        }
    }
}

/// Gets a picture for the drawn page: at once from the disk, else later.
fn picture(handle: u64, key: String, address: Option<&Address>) {
    let Some(address) = address else {
        give_picture(handle, &key, None, false);
        return;
    };
    let Some(ui) = UI.get().cloned() else {
        return;
    };
    abi_pictures::file(
        address,
        Box::new(move |path, cached| {
            if cached {
                give_picture(handle, &key, path, true);
            } else {
                ui.post(move || give_picture(handle, &key, path, false));
            }
        }),
    );
}

fn give_picture(handle: u64, key: &str, path: Option<std::path::PathBuf>, cached: bool) {
    let shown = |apps: &Apps| apps.shown.as_ref().is_some_and(|s| s.handle == handle);
    if APPS.with_borrow(shown) {
        grid_view("picture", |view| view.picture(key, path, cached));
    }
}

fn rest(app: u64, ticket: u64) {
    let started = APPS.with_borrow_mut(|apps| -> windows_core::Result<()> {
        apps.rest = Some((app, ticket));
        if apps.timer.is_none() {
            let timer = DispatcherQueue::GetForCurrentThread()?.CreateTimer()?;
            timer.SetIsRepeating(false)?;
            timer.SetInterval(REST.into())?;
            timer.Tick(&TypedEventHandler::new(|_, _| {
                if let Some((app, ticket)) = APPS.with_borrow_mut(|apps| apps.rest.take()) {
                    step_later(app, Event::Rested { ticket });
                }
                Ok(())
            }))?;
            apps.timer = Some(timer);
        }
        match &apps.timer {
            Some(timer) => {
                timer.Stop()?;
                timer.Start()
            }
            None => Ok(()),
        }
    });
    if let Err(error) = started {
        log::write(&format!("no timer for the read ahead: {error}"));
    }
}

/// Asks the host, in turn with input: never inside one of its own calls.
fn ask(app: u64, request: &Request) {
    let Ok(json) = serde_json::to_vec(request) else {
        return;
    };
    let (Some(handle), Some(ui)) = (handle_of(app), UI.get()) else {
        return;
    };
    ui.post(move || {
        let requests = APPS.with_borrow(|apps| {
            let shown = apps.shown.as_ref().filter(|shown| shown.handle == handle)?;
            Some(shown.requests)
        });
        if let Some(requests) = requests {
            requests(json.as_ptr(), json.len());
        }
    });
}

/// The drawn page says something. It is never inside a call to the DLL.
fn drawn_page_says(app: u64, handle: u64, event: grid_content::Event) {
    if handle_of(app) != Some(handle) {
        return;
    }
    use grid_content::Event::{Activate, Focus};
    let line = match event {
        Activate { .. } | Focus { .. } => grid::with("line", |view| Ok(view.return_slot())),
        _ => None,
    };
    let line = line.unwrap_or_default();
    step_later(app, Event::Drawn { event, line });
}

/// The host's focus came to the drawn page or left it.
pub fn host_focus(handle: u64, has_focus: bool) {
    if let Some(app) = shown_by(handle) {
        step_later(app, Event::HostFocus(has_focus));
    }
}

fn shown_by(handle: u64) -> Option<u64> {
    APPS.with_borrow(|apps| {
        let shown = apps.shown.as_ref().filter(|shown| shown.handle == handle)?;
        Some(shown.app)
    })
}

/// The drawn page is gone.
pub fn off_screen() {
    let shown = APPS.with_borrow_mut(|apps| {
        apps.rest = None;
        apps.shown.take()
    });
    if let Some(Shown { app, stop, .. }) = shown {
        stop.stop();
        step(app, Event::Close);
    }
}

/// Makes a grid page. It shows nothing before `bale_app_open`.
///
/// # Safety
/// `session` is an open `bale_core_api_open` session, `json` points to `length` bytes and `app` is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_app_grid_create(
    session: *const ApiSession,
    json: *const u8,
    length: usize,
    app: *mut u64,
) -> i32 {
    if session.is_null() || app.is_null() {
        return E_POINTER;
    }
    guard("app create", || {
        // SAFETY: the caller's promise.
        let json = unsafe { text(json, length) };
        let Some(Ok(mut start)) = json.map(serde_json::from_str::<Start>) else {
            return E_INVALIDARG;
        };
        // SAFETY: the session is open, so this takes one more reference to it.
        let session = unsafe {
            Arc::increment_strong_count(session);
            Arc::from_raw(session)
        };
        start.viewer = format!("{} {}", session.id(), start.viewer);
        if UI.get().is_none() {
            match UiThread::current() {
                Ok(ui) => _ = UI.set(ui),
                Err(error) => return error.code().0,
            }
        }
        let created = APPS.with_borrow_mut(|apps| {
            apps.created += 1;
            let page = App {
                page: GridPage::new(start, &mut apps.saved),
                session,
            };
            apps.pages.insert(apps.created, page);
            apps.created
        });
        // SAFETY: checked non-null; writable as the caller promises.
        unsafe { app.write(created) };
        OK
    })
}

/// Ends a page for good. A stale number does nothing. From any thread.
#[unsafe(no_mangle)]
pub extern "C" fn bale_app_free(app: u64) {
    if let Some(ui) = UI.get() {
        ui.post(move || {
            let page = APPS.with_borrow_mut(|apps| apps.pages.remove(&app));
            drop(page);
        });
    }
}

/// Opens an app page in `container`, as `bale_ui_grid_open` a grid the host fills. Close it with `bale_ui_close`.
///
/// # Safety
/// As `bale_ui_grid_open`; `json` points to `length` bytes, and `requests` stays callable until the page is closed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_app_open(
    app: u64,
    compositor: *mut c_void,
    container: *mut c_void,
    width: f32,
    height: f32,
    scale: f32,
    assets: *const u8,
    assets_length: usize,
    json: *const u8,
    length: usize,
    requests: Option<Requests>,
    handle: *mut u64,
) -> i32 {
    let Some(requests) = requests else {
        return E_POINTER;
    };
    // SAFETY: the caller's promise.
    let attach = unsafe { text(json, length) }.map(serde_json::from_str::<Attach>);
    let Some(Ok(attach)) = attach else {
        return E_INVALIDARG;
    };
    let title = APPS.with_borrow(|apps| {
        let page = &apps.pages.get(&app)?.page;
        Some(page.source().title().to_owned())
    });
    let Some(title) = title else {
        return E_HANDLE;
    };
    // SAFETY: the caller's promises, passed on.
    let opened = unsafe {
        open_page(
            (compositor, container),
            (width, height, scale),
            (assets, assets_length),
            handle,
            |host| {
                let handle = host.handle;
                let says = Arc::new(move |event| drawn_page_says(app, handle, event));
                let view = GridView::new(
                    &host.compositor,
                    &host.root,
                    host.size,
                    &host.assets.join("Fonts"),
                    UiThread::current()?,
                    title,
                    says,
                )?;
                grid::install(view);
                Ok(Kind::Grid)
            },
        )
    };
    if opened != OK {
        return opened;
    }
    guard("app open", || {
        let Some(handle) = STATE.with_borrow(|state| Some(state.open.as_ref()?.handle)) else {
            return E_UNEXPECTED;
        };
        APPS.with_borrow_mut(|apps| {
            apps.shown = Some(Shown {
                app,
                handle,
                requests,
                stop: Arc::default(),
            });
        });
        step(app, Event::Open { attach, scale });
        OK
    })
}

/// Tells an app page what happened at the host. One that is not on screen ignores it.
///
/// # Safety
/// `json` points to `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_app_tell(app: u64, json: *const u8, length: usize) -> i32 {
    // SAFETY: the caller's promise.
    let told = unsafe { text(json, length) }.map(serde_json::from_str::<Told>);
    let Some(Ok(told)) = told else {
        log::write("the host told a page something it doesn't know");
        return E_INVALIDARG;
    };
    guard("app tell", || {
        step(app, Event::Told(told));
        OK
    })
}

/// The facts of the card with focus, for its menu, as `PageCard`'s JSON; give the text back to `bale_ui_free`. S_FALSE and
/// nothing written when no card has focus, or one without a menu.
///
/// # Safety
/// `card` and `length` are writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_app_menu_card(
    app: u64,
    card: *mut *mut u8,
    length: *mut usize,
) -> i32 {
    let facts = |apps: &Apps| Some(apps.pages.get(&app)?.page.menu_card()?.facts());
    // SAFETY: the caller's promise.
    unsafe { give(card, length, || APPS.with_borrow(facts)) }
}

/// What the page shows and how, for the debug server's `where`; give the text back to `bale_ui_free`.
///
/// # Safety
/// `description` and `length` are writable.
#[cfg(feature = "debug-probes")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_app_describe(
    app: u64,
    description: *mut *mut u8,
    length: *mut usize,
) -> i32 {
    let describe = |apps: &Apps| Some(apps.pages.get(&app)?.page.describe());
    // SAFETY: the caller's promise.
    unsafe { give(description, length, || APPS.with_borrow(describe)) }
}

/// Writes what `make` gives as a text the host frees; S_FALSE when it gives nothing.
///
/// # Safety
/// `text` and `length` are writable, or null.
unsafe fn give<T: ToString>(
    text: *mut *mut u8,
    length: *mut usize,
    make: impl FnOnce() -> Option<T>,
) -> i32 {
    if text.is_null() || length.is_null() {
        return E_POINTER;
    }
    guard("app text", || {
        let Some(made) = make() else {
            return S_FALSE;
        };
        let bytes = made.to_string().into_bytes().into_boxed_slice();
        // SAFETY: checked non-null; writable as the caller promises.
        unsafe {
            length.write(bytes.len());
            text.write(Box::into_raw(bytes).cast());
        }
        OK
    })
}

#[cfg(feature = "debug-probes")]
static FAIL_NEXT_READ: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The next page of cards gets no answer from the server (the debug server's `fault catalog`).
#[cfg(feature = "debug-probes")]
#[unsafe(no_mangle)]
pub extern "C" fn bale_app_fail_next_read() {
    FAIL_NEXT_READ.store(true, std::sync::atomic::Ordering::Relaxed);
}
