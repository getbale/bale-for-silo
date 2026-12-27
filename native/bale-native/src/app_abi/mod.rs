//! The pages whose logic is Rust (native/bale-app; docs/rust-app-plan.md). The host makes an app page when it goes
//! somewhere, opens it in a container when it comes on screen, and frees it when there is no way back to it. Keys, focus,
//! resizing and closing go through the drawn page's handle, as for every page.
//!
//! - `bale_app_create(session, json, length, &app)`: `json` is `Start`; a null session for a page before anyone is signed in.
//! - `bale_app_open(app, compositor, container, width, height, scale, assets, assets_length, json, length, requests,
//!   &handle)`: `json` is `Attach`. `requests(text, length)` gets what the host is to do while the page is on screen,
//!   `Request`'s JSON: on the UI thread, never inside a call to the DLL.
//! - `bale_app_tell(app, json, length)`: `json` is `Told`.
//! - `bale_app_over_shell(app, container, width, height, scale)`: where the page draws what lies over the shell, after it
//!   asked for it (`Request::OverShell`); a null container takes the place back.
//! - `bale_app_title(app, id, length)`: the title that the page's last request was about (`Request::OpenPlayer`), as a page
//!   handle of bale-core; null when it has no such title.
//! - `bale_app_back(app, is_first, has_focus)`: Back, for the shell over the page on screen (`shell_screen.rs`).
//! - `bale_app_free(app)`: from any thread.
//!
//! One page is on screen at a time, and the shell over it: that is a page too, in a container of its own.

mod above;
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
mod timers;

#[cfg(feature = "debug-probes")]
use std::cell::Cell;
use std::ffi::c_void;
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
use windows::UI::Composition::ContainerVisual;
use windows_core::{IInspectable, Interface};

use self::run::{Common, Requests, Running};
use super::{
    E_HANDLE, E_INVALIDARG, E_POINTER, E_UNEXPECTED, Host, Kind, OK, Place, S_FALSE, STATE, close,
    guard, guard_at, open_page, pixels, text, to_host_units, uninstall_page,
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

/// Makes a page. It shows nothing before `bale_app_open`.
///
/// # Safety
/// `session` is null or an open `bale_core_api_open` session, `json` points to `length` bytes and `app` is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_app_create(
    session: *const ApiSession,
    json: *const u8,
    length: usize,
    app: *mut u64,
) -> i32 {
    if app.is_null() {
        return E_POINTER;
    }
    guard("app create", || {
        // SAFETY: the caller's promise.
        let json = unsafe { text(json, length) };
        let Some(Ok(start)) = json.map(serde_json::from_str::<Start>) else {
            return E_INVALIDARG;
        };
        let session = if session.is_null() {
            Arc::new(ApiSession::of_nobody())
        } else {
            // SAFETY: the session is open, so this takes one more reference to it.
            unsafe {
                Arc::increment_strong_count(session);
                Arc::from_raw(session)
            }
        };
        let id = session.id();
        let household = Arc::clone(&session.memory.household);
        #[cfg(feature = "debug-probes")]
        if start.is_sample_household() {
            household.become_sample();
        }
        let settings = session.memory.settings.clone();
        let created = run::add(session, |saved| -> Box<dyn Running> {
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
        });
        match created {
            // SAFETY: checked non-null; writable as the caller promises.
            Ok(created) => unsafe { app.write(created) },
            Err(error) => return error.code().0,
        }
        OK
    })
}

/// Ends a page for good. A stale number does nothing. From any thread.
#[unsafe(no_mangle)]
pub extern "C" fn bale_app_free(app: u64) {
    run::free(app);
}

/// Opens an app page in `container`, as `bale_ui_open` the Home page. Close it with `bale_ui_close`. S_FALSE: the page couldn't
/// be drawn, and what is open says so with a Retry (`Request::OpenAgain`).
///
/// # Safety
/// As `bale_ui_open`; `json` points to `length` bytes, and `requests` stays callable until the page is closed.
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
    let Some(kind) = run::with(app, Running::kind) else {
        return E_HANDLE;
    };
    let place = kind.place();
    let mut is_failed = false;
    // SAFETY: the caller's promises, passed on.
    let opened = unsafe {
        open_page(
            (compositor, container),
            (width, height, scale),
            (assets, assets_length),
            handle,
            place,
            |host| match (install(app, host), place) {
                (Err(error), Place::Page) => {
                    log::write(&format!("no page: {error}; saying so"));
                    uninstall_page();
                    host.root.Children()?.RemoveAll()?;
                    is_failed = true;
                    Ok(Kind::Failed)
                }
                (installed, _) => installed,
            },
        )
    };
    if opened != OK {
        return opened;
    }
    guard_at(place, "app open", || {
        let opened = STATE.with_borrow_mut(|state| {
            let open = state.at(place).as_ref()?;
            let places = (open.bar.clone(), open.over.clone());
            Some((open.handle, places, open.assets.clone()))
        });
        let (Some((handle, (bar, over), assets)), Some(window)) =
            (opened, pixels(width, height, scale))
        else {
            return E_UNEXPECTED;
        };
        if place == Place::Page
            && let Err(error) = drawn_over_page::open(&over, window, &assets)
        {
            log::write(&format!("nothing can be over the page: {error}"));
            if is_failed {
                close(place);
                return error.code().0;
            }
        }
        run::on_screen(app, place, handle, requests, is_failed);
        let mut attach = Box::new(attach);
        run::complete(app, &mut attach);
        if place == Place::Page {
            above::give_bar(app, &attach, &bar, window, &assets.join("Fonts"));
            over_page::draw(app);
        }
        if is_failed {
            over_page::takes_focus(app);
            return S_FALSE;
        }
        run::tell(app, Common::Open { attach, scale });
        OK
    })
}

/// Draws the page for the first time in this visit. A panic is a failure like any other.
fn install(app: u64, host: &Host) -> windows_core::Result<Kind> {
    #[cfg(feature = "debug-probes")]
    if FAILS_OPENS.get() {
        return Err(windows_core::HRESULT(E_UNEXPECTED).into());
    }
    let install = || run::with(app, |page| page.install(app, host));
    let installed = catch_unwind(AssertUnwindSafe(install)).unwrap_or_default();
    installed.unwrap_or_else(|| Err(windows_core::HRESULT(E_UNEXPECTED).into()))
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
    let Some(Ok(mut told)) = told else {
        log::write("the host told a page something it doesn't know");
        return E_INVALIDARG;
    };
    run::guarded(app, || {
        if matches!(told, Told::Left) {
            run::left(app);
        }
        if matches!(told, Told::Entered | Told::RestoreFocus) && over_page::holds_focus(app) {
            run::say(app, &Request::FocusPage);
            return;
        }
        if let Told::Look(look) = &mut told {
            run::complete_look(app, look);
        }
        run::tell(app, Common::Told(told));
    })
}

/// Gives an app page on screen a container over the shell, `width` by `height` of the host's units, or another size of it;
/// null takes it back. An error when the page draws nothing there.
///
/// # Safety
/// `container` is null or points to a live Composition `ContainerVisual`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_app_over_shell(
    app: u64,
    container: *mut c_void,
    width: f32,
    height: f32,
    scale: f32,
) -> i32 {
    guard("app over the shell", || {
        // SAFETY: the caller's promise; borrowed for the call.
        let place = match unsafe { IInspectable::from_raw_borrowed(&container) } {
            None => None,
            Some(container) => {
                let Some(size) = pixels(width, height, scale) else {
                    return E_INVALIDARG;
                };
                let root = container.cast::<ContainerVisual>();
                match root.and_then(|root| to_host_units(&root, scale).map(|()| root)) {
                    Ok(root) => Some((root, size)),
                    Err(error) => return error.code().0,
                }
            }
        };
        match run::with(app, |page| page.set_over_shell(place)) {
            Some(Ok(())) => OK,
            Some(Err(error)) => error.code().0,
            None => E_HANDLE,
        }
    })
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
#[cfg(feature = "debug-probes")]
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
        run::fault::arm(name.to_owned(), is_empty != 0);
    }
}
