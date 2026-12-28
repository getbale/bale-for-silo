//! The pages whose logic is Rust (native/bale-app; docs/rust-app-plan.md), in the one window of the app (`window.rs`), which
//! makes them, opens them in their places and ends them. The host has a page's number from what the window asks of it:
//!
//! - `bale_app_tell(app, json, length)`: `json` is `Told`.
//! - `bale_app_title(app, id, length)`: the title that the page's last request was about (`Request::OpenPlayer`), as a page
//!   handle of bale-core; null when it has no such title.
//!
//! The window's own calls are `bale_app_window_*` (`window/abi.rs`), those of the layer over the pages `bale_app_overlays_*`
//! (`overlays_abi.rs`).

mod above;
pub mod calls;
mod fields;
mod follow;
mod over_page;
mod overlay_drawing;
mod overlay_notices;
mod overlays;
mod overlays_abi;
mod run;
mod screens;
mod shell_screen;
pub mod timers;
mod window;

#[cfg(feature = "debug-probes")]
use std::cell::Cell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use bale_app::accounts_page::AccountsPage;
use bale_app::calendar_page::CalendarPage;
use bale_app::change_account_page::ChangeAccountPage;
use bale_app::grid_page::GridPage;
use bale_app::home_sections_page::HomeSectionsPage;
use bale_app::host::{Attach, Request, Start, Told};
use bale_app::landing_page::LandingPage;
use bale_app::person_page::PersonPage;
use bale_app::profile_editor_page::ProfileEditorPage;
use bale_app::profile_picture_page::ProfilePicturePage;
use bale_app::profiles_page::ProfilesPage;
use bale_app::request_title_page::RequestTitlePage;
use bale_app::requests_page::RequestsPage;
use bale_app::search_page::SearchPage;
use bale_app::settings_page::SettingsPage;
use bale_app::shell::Shell;
use bale_app::sign_in_page::SignInPage;
use bale_app::title_page::TitlePage;
use bale_core::abi_api::ApiSession;
use bale_core::catalog::Page;
use ui::log;
use ui::win::over_page as drawn_over_page;
use windows_core::HRESULT;

use self::run::{Common, Running};
use self::screens::OverShell;
use super::{
    E_HANDLE, E_INVALIDARG, E_POINTER, E_UNEXPECTED, Ground, Host, Kind, OK, Place, S_FALSE, STATE,
    close, guard, guard_at, open_on, text, uninstall_page,
};

pub use self::above::{go_above, key_of_back};
#[cfg(feature = "debug-probes")]
pub use self::fields::stats as field_stats;
pub use self::over_page::key as key_over_page;
#[cfg(feature = "debug-probes")]
pub use self::over_page::stats as over_page_stats;
pub use self::overlays::key_of_page;
pub use self::run::{
    app_power, direction_pressed, host_focus, key_beside, leave, off_screen, resized,
};
pub use self::window::{highlight, tell_display};

/// A reference of its own to the session, or a session of nobody for null.
///
/// # Safety
/// `session` is null or an open `bale_core_api_open` session.
pub unsafe fn hold(session: *const ApiSession) -> Arc<ApiSession> {
    if session.is_null() {
        return Arc::new(ApiSession::of_nobody());
    }
    // SAFETY: the session is open, so this takes one more reference to it.
    unsafe {
        Arc::increment_strong_count(session);
        Arc::from_raw(session)
    }
}

/// A page that starts with this, and nothing on screen yet.
fn create(session: Arc<ApiSession>, start: Start) -> windows_core::Result<u64> {
    let id = session.id();
    let household = Arc::clone(&session.memory.household);
    #[cfg(feature = "debug-probes")]
    if start.is_sample_household() {
        household.become_sample();
    }
    let settings = session.memory.settings.clone();
    run::add(session, |saved| -> Box<dyn Running> {
        match start {
            Start::Grid(mut start) => {
                start.viewer = format!("{id} {}", start.viewer);
                Box::new(GridPage::new(start, saved))
            }
            Start::Person(start) => Box::new(PersonPage::new(start)),
            Start::Search => Box::new(SearchPage::default()),
            Start::Calendar(start) => Box::new(CalendarPage::new(&start)),
            Start::Landing(feed) => Box::new(LandingPage::new(feed)),
            Start::Requests(start) => Box::new(RequestsPage::new(start)),
            Start::RequestTitle(start) => Box::new(RequestTitlePage::new(start)),
            Start::Title(start) => Box::new(TitlePage::new(start)),
            Start::Profiles(start) => Box::new(ProfilesPage::new(start, household)),
            Start::ProfileEditor(start) => Box::new(ProfileEditorPage::new(start, household)),
            Start::ProfilePicture(start) => Box::new(ProfilePicturePage::new(start, household)),
            Start::Settings => Box::new(SettingsPage::new(settings)),
            Start::HomeSections => Box::new(HomeSectionsPage::default()),
            Start::Accounts => Box::new(AccountsPage::default()),
            Start::ChangeAccount => Box::new(ChangeAccountPage::default()),
            Start::SignIn(start) => Box::new(SignInPage::new(start)),
            Start::Shell(start) => Box::new(Shell::new(start)),
        }
    })
}

/// Opens an app page on this ground, and gives its handle and whether it couldn't be drawn: then what is open says so with a
/// Retry (`Request::OpenAgain`). An error: there is nothing to see.
fn open(app: u64, ground: &Ground, attach: Box<Attach>) -> windows_core::Result<(u64, bool)> {
    let kind = run::with(app, Running::kind).ok_or(HRESULT(E_HANDLE))?;
    let (place, mut is_failed, mut opened) = (kind.place(), false, None);
    let code = guard_at(place, "app open", || {
        let begun =
            open_on(ground, place, |host| draw(app, host, &mut is_failed)).and_then(|handle| {
                begin(app, place, ground.size, attach, is_failed)?;
                Ok(handle)
            });
        match begun {
            Ok(handle) => {
                opened = Some(handle);
                OK
            }
            Err(error) => error.code().0,
        }
    });
    opened
        .map(|handle| (handle, is_failed))
        .ok_or_else(|| HRESULT(code).into())
}

/// [`install`]. A page under the shell's bar or in its place that can't be drawn is one that says so.
fn draw(app: u64, host: &Host, is_failed: &mut bool) -> windows_core::Result<Kind> {
    let place = run::with(app, |page| page.kind().place());
    match install(app, host) {
        Err(error) if place == Some(Place::Page) => {
            log::write(&format!("no page: {error}; saying so"));
            uninstall_page(false);
            host.root.Children()?.RemoveAll()?;
            *is_failed = true;
            Ok(Kind::Failed)
        }
        installed => installed,
    }
}

/// The page is drawn, or it couldn't be: its visit begins. `window`: its size in physical pixels.
fn begin(
    app: u64,
    place: Place,
    window: (f32, f32),
    mut attach: Box<Attach>,
    is_failed: bool,
) -> windows_core::Result<()> {
    let open = STATE.with_borrow_mut(|state| {
        let open = state.at(place).as_ref()?;
        let places = (open.bar.clone(), open.over.clone());
        Some((open.handle, places, open.scale, open.assets.clone()))
    });
    let (handle, (bar, over), scale, assets) = open.ok_or(HRESULT(E_UNEXPECTED))?;
    if place == Place::Page
        && let Err(error) = drawn_over_page::open(&over, window, &assets)
    {
        log::write(&format!("nothing can be over the page: {error}"));
        if is_failed {
            close(place);
            return Err(error);
        }
    }
    run::on_screen(app, place, handle, is_failed);
    run::complete(app, &mut attach);
    if place == Place::Page {
        above::give_bar(app, &attach, &bar, window, &assets.join("Fonts"));
        over_page::draw(app);
    }
    if is_failed {
        over_page::takes_focus(app);
    } else {
        run::tell(app, Common::Open { attach, scale });
    }
    Ok(())
}

/// Draws the page for the first time in this visit. A panic is a failure like any other.
fn install(app: u64, host: &Host) -> windows_core::Result<Kind> {
    #[cfg(feature = "debug-probes")]
    if FAILS_OPENS.get() && run::with(app, |page| page.kind().place()) == Some(Place::Page) {
        return Err(HRESULT(E_UNEXPECTED).into());
    }
    let install = || run::with(app, |page| page.install(app, host));
    let installed = catch_unwind(AssertUnwindSafe(install)).unwrap_or_default();
    installed.unwrap_or_else(|| Err(HRESULT(E_UNEXPECTED).into()))
}

/// The debug server's `rust-pages?fail=on`: no page can be drawn until this is off again.
#[cfg(feature = "debug-probes")]
#[unsafe(no_mangle)]
pub extern "C" fn bale_app_fail_opens(is_on: i32) {
    FAILS_OPENS.set(is_on != 0);
}

#[cfg(feature = "debug-probes")]
thread_local! {
    static FAILS_OPENS: Cell<bool> = const { Cell::new(false) };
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
    tell(app, told);
    OK
}

/// Tells an app page something, whether or not it is on screen.
fn tell(app: u64, mut told: Told) {
    run::guarded(app, || {
        if matches!(told, Told::Left) {
            run::left(app);
        }
        if matches!(told, Told::Entered | Told::RestoreFocus) && over_page::holds_focus(app) {
            run::say(app, Request::FocusPage);
            return;
        }
        if let Told::Look(look) = &mut told {
            run::complete_look(app, look);
        }
        run::tell(app, Common::Told(told));
    });
}

/// None: the page has its place over the shell no more.
fn draw_over_shell(app: u64, place: Option<OverShell>) -> windows_core::Result<()> {
    let drawn = run::with(app, |page| page.set_over_shell(place));
    drawn.unwrap_or_else(|| Err(HRESULT(E_HANDLE).into()))
}

/// The title that a page has asked the host to do something with, as `bale_core_api_page` gives one; the host frees it
/// likewise. Null when the page has no title with this id to hand on.
///
/// # Safety
/// `id` points to `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_app_title(app: u64, id: *const u8, length: usize) -> *const Page {
    // SAFETY: the caller's promise.
    let Some(id) = (unsafe { text(id, length) }) else {
        return std::ptr::null();
    };
    let title = run::with(app, |page| page.handed_title(id).cloned()).flatten();
    title.map_or(std::ptr::null(), |title| {
        Box::into_raw(Box::new(Page::Title(title))).cast_const()
    })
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
    // SAFETY: the caller's promise.
    unsafe {
        give(description, length, || {
            run::with(app, |page| page.description())
        })
    }
}

/// Writes what `make` gives as a text the host frees; S_FALSE when it gives nothing.
///
/// # Safety
/// `text` and `length` are writable, or null.
pub unsafe fn give<T: ToString>(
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

/// The next call of an app page with this name doesn't reach the server (the debug server's `fault app`): it gets no
/// answer or, with `is_empty`, that of a server that has nothing to show, if the call knows one.
///
/// # Safety
/// `name` points to `length` bytes.
#[cfg(feature = "debug-probes")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_app_fail_next_call(name: *const u8, length: usize, is_empty: i32) {
    // SAFETY: the caller's promise.
    if let Some(name) = unsafe { text(name, length) } {
        calls::fault::arm(name.to_owned(), is_empty != 0);
    }
}
