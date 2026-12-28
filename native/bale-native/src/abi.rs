use std::cell::RefCell;
use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::Once;
#[cfg(feature = "debug-probes")]
use std::time::Instant;

#[cfg(feature = "debug-probes")]
use serde_json::{Value, json};
#[cfg(feature = "debug-probes")]
use ui::avatars::At as PicturesAt;
use ui::avatars::Move as PicturesMove;
use ui::calendar::Move as CalendarMove;
#[cfg(feature = "debug-probes")]
use ui::calendar::{At as CalendarAt, PickerFocus};
use ui::detail::Move as DetailMove;
use ui::grid::Move;
#[cfg(feature = "debug-probes")]
use ui::home_sections::At as SectionsAt;
use ui::home_sections::Move as SectionsMove;
use ui::input::{Action, HoldGate, Press, Presses};
use ui::landing::Move as LandingMove;
use ui::log;
#[cfg(feature = "debug-probes")]
use ui::player::At as PlayerAt;
use ui::player::Move as PlayerMove;
#[cfg(feature = "debug-probes")]
use ui::profiles::At as ProfilesAt;
use ui::profiles::Move as ProfilesMove;
use ui::settings::Move as SettingsMove;
use ui::signin::Move as SignInMove;
use ui::win::avatars::{self, AvatarsView};
use ui::win::backbar;
use ui::win::calendar::{self, CalendarView};
use ui::win::detail::{self, DetailView};
use ui::win::grid::{self, GridView};
#[cfg(feature = "debug-probes")]
use ui::win::home::{self, HomeView};
use ui::win::home_sections::{self, HomeSectionsView};
use ui::win::landing::{self, LandingView};
use ui::win::ms_since_process_start;
use ui::win::over_page;
use ui::win::player::{self as player_layer, PlayerView};
use ui::win::profiles::{self, ProfilesView};
use ui::win::settings::{self, SettingsView};
use ui::win::shell::{self, ShellView};
use ui::win::signin::{self, SignInView};
#[cfg(feature = "debug-probes")]
use ui::win::{UiThread, picture_workers, sample};
use windows::UI::Composition::{Compositor, ContainerVisual};
use windows_core::{HRESULT, IInspectable, Interface, Result};
use windows_numerics::Vector3;

use crate::Reply;
#[cfg(feature = "debug-probes")]
use crate::reply;

#[path = "app_abi/mod.rs"]
mod app_abi;

#[path = "player/mod.rs"]
mod player;

#[path = "console_abi.rs"]
mod console_abi;
#[path = "film_abi.rs"]
mod film_abi;
#[path = "program.rs"]
pub mod program;

/// Bumped whenever an export's signature or meaning changes; C# refuses a mismatched DLL.
const ABI_VERSION: u32 = 117;

const OK: i32 = 0;
const S_FALSE: i32 = 1;
const E_UNEXPECTED: i32 = 0x8000_FFFF_u32 as i32;
const E_INVALIDARG: i32 = 0x8007_0057_u32 as i32;
const E_POINTER: i32 = 0x8000_4003_u32 as i32;
#[cfg(feature = "debug-probes")]
const E_NOTIMPL: i32 = 0x8000_4001_u32 as i32;
/// The handle's page is closed.
const E_HANDLE: i32 = 0x8007_0006_u32 as i32;
/// Another page is open: there is one at a time.
const E_ILLEGAL_STATE: i32 = 0x8000_000E_u32 as i32;

/// How many of the newest keys' times are kept.
#[cfg(feature = "debug-probes")]
const KEY_TIMES: usize = 1000;

/// Which page a handle is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    #[cfg(feature = "debug-probes")]
    Home,
    Grid,
    Landing,
    Detail,
    Settings,
    Profiles,
    SignIn,
    Pictures,
    Player,
    Calendar,
    HomeSections,
    Shell,
    /// A page that couldn't be drawn: there is only what stands over it.
    Failed,
}

impl Kind {
    fn installed(self) -> bool {
        match self {
            #[cfg(feature = "debug-probes")]
            Self::Home => home::installed(),
            Self::Grid => grid::installed(),
            Self::Landing => landing::installed(),
            Self::Detail => detail::installed(),
            Self::Settings => settings::installed(),
            Self::Profiles => profiles::installed(),
            Self::SignIn => signin::installed(),
            Self::Pictures => avatars::installed(),
            Self::Player => player_layer::installed(),
            Self::Calendar => calendar::installed(),
            Self::HomeSections => home_sections::installed(),
            Self::Shell => shell::installed(),
            Self::Failed => over_page::installed(),
        }
    }

    fn place(self) -> Place {
        match self {
            Self::Shell => Place::Shell,
            _ => Place::Page,
        }
    }
}

/// Where a page is on screen: one at each at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    Page,
    /// Over a page, which has the rest of the window.
    Shell,
}

struct Open {
    handle: u64,
    kind: Kind,
    /// The page's parent visual, inside the host's container: it turns the page's physical pixels into the host's units.
    root: ContainerVisual,
    container: ContainerVisual,
    /// Over what the page draws, for its bar.
    bar: ContainerVisual,
    /// Over both, for what stands in the page's place.
    over: ContainerVisual,
    /// The XAML slot owns the last frame through its outgoing animation.
    leave_visual: bool,
    /// Physical pixels to the host's unit, and the folder with `Fonts`: the host's text fields are drawn with them.
    scale: f32,
    assets: std::path::PathBuf,
    /// Keys whose press a text field took: their release is the field's too.
    field_keys: std::collections::HashSet<i32>,
    gate: HoldGate,
    presses: Presses,
    /// When the page was asked for, in milliseconds since the process started, and how long the call took.
    #[cfg(feature = "debug-probes")]
    asked: f64,
    #[cfg(feature = "debug-probes")]
    open_ms: f32,
    /// UI-thread milliseconds of each key that did something.
    #[cfg(feature = "debug-probes")]
    key_ms: Vec<f32>,
}

impl Drop for Open {
    fn drop(&mut self) {
        if self.leave_visual {
            return;
        }
        if let Err(error) = self
            .container
            .Children()
            .and_then(|children| children.Remove(&self.root))
        {
            log::write(&format!("the host's container: {error}"));
        }
    }
}

/// The calling thread's pages, and how many there have been.
#[derive(Default)]
struct State {
    open: Option<Open>,
    shell: Option<Open>,
    opened: u64,
    #[cfg(feature = "debug-probes")]
    closed: u64,
}

impl State {
    fn at(&mut self, place: Place) -> &mut Option<Open> {
        match place {
            Place::Page => &mut self.open,
            Place::Shell => &mut self.shell,
        }
    }

    /// The page that is open as `handle`.
    fn of(&mut self, handle: u64) -> Option<&mut Open> {
        let mut all = [&mut self.open, &mut self.shell].into_iter().flatten();
        all.find(|open| open.handle == handle)
    }
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}

/// Runs an export. A panic ends the page.
fn guard(what: &str, work: impl FnOnce() -> i32) -> i32 {
    guard_at(Place::Page, what, work)
}

/// Runs something of what is on screen at `place`. A panic ends that.
fn guard_at(place: Place, what: &str, work: impl FnOnce() -> i32) -> i32 {
    catch_unwind(AssertUnwindSafe(work)).unwrap_or_else(|_| {
        log::write(&format!("{what} panicked"));
        let _ = catch_unwind(|| close(place));
        E_UNEXPECTED
    })
}

/// Runs `work` on the state of `handle`'s page, if that is still there.
fn page(handle: u64, what: &str, work: impl FnOnce(&mut Open) -> i32) -> i32 {
    guard_at(place_of(handle), what, || {
        STATE.with_borrow_mut(|state| match state.of(handle) {
            Some(open) if open.kind.installed() => work(open),
            _ => E_HANDLE,
        })
    })
}

fn place_of(handle: u64) -> Place {
    let place = STATE.with_borrow_mut(|state| Some(state.of(handle)?.kind.place()));
    place.unwrap_or(Place::Page)
}

fn close(place: Place) {
    match place {
        Place::Page => {
            let page = STATE.with_borrow(|state| Some(state.open.as_ref()?.leave_visual));
            uninstall_page(page == Some(true));
        }
        Place::Shell => shell::uninstall(),
    }
    // Dropped outside the borrow.
    let open = STATE.with_borrow_mut(|state| {
        let open = state.at(place).take();
        #[cfg(feature = "debug-probes")]
        {
            state.closed += u64::from(open.is_some());
        }
        open
    });
    if let Some(open) = open {
        log::write(&format!(
            "page closed: {:?} outgoing visual {}",
            open.kind, open.leave_visual
        ));
        app_abi::off_screen(open.handle);
    }
}

/// `leaves_visual`: what is drawn stays.
fn uninstall_page(leaves_visual: bool) {
    // The page's text fields go with it, first: their system parts call back.
    ui::win::entry::set_hooks(None);
    if leaves_visual {
        ui::win::fields::leave();
    } else {
        ui::win::fields::uninstall();
    }
    #[cfg(feature = "debug-probes")]
    home::uninstall();
    grid::uninstall();
    landing::uninstall();
    detail::uninstall();
    settings::uninstall();
    profiles::uninstall();
    signin::uninstall();
    avatars::uninstall();
    player_layer::uninstall();
    calendar::uninstall();
    home_sections::uninstall();
    backbar::uninstall();
    over_page::uninstall();
}

/// The size in physical pixels, if the host's numbers make one.
fn pixels(width: f32, height: f32, scale: f32) -> Option<(f32, f32)> {
    let size = ((width * scale).round(), (height * scale).round());
    // Also false for NaN and infinities.
    let sane = |v: f32| (1.0..=16_384.0).contains(&v);
    (sane(size.0) && sane(size.1) && (0.1..=16.0).contains(&scale)).then_some(size)
}

fn to_host_units(root: &ContainerVisual, scale: f32) -> Result<()> {
    root.SetScale(Vector3 {
        X: 1.0 / scale,
        Y: 1.0 / scale,
        Z: 1.0,
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_abi_version() -> u32 {
    ABI_VERSION
}

/// Opens the Home page in `container`, at `width` x `height` of the host's units, each `scale` physical pixels.
/// `assets`: the folder with `Fonts` and `RustHome`, in UTF-8. Call `bale_ui_close` with the handle.
///
/// # Safety
/// `compositor` and `container` are the XAML window's `Compositor` and a `ContainerVisual` of it, as `IInspectable`
/// pointers that live through the call; `assets` points to `assets_length` bytes; `handle` is writable.
#[cfg(feature = "debug-probes")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_open(
    compositor: *mut c_void,
    container: *mut c_void,
    width: f32,
    height: f32,
    scale: f32,
    assets: *const u8,
    assets_length: usize,
    handle: *mut u64,
) -> i32 {
    if handle.is_null() {
        return E_POINTER;
    }
    // SAFETY: the caller's promises, passed on.
    let ground = unsafe {
        ground(
            (compositor, container),
            (width, height, scale),
            (assets, assets_length),
        )
    };
    let opened = ground.and_then(|ground| {
        open_drawn(&ground, Place::Page, |host| {
            let view = HomeView::new(
                &host.compositor,
                &host.root,
                host.size,
                &host.assets.join("Fonts"),
                UiThread::current()?,
                sample::home(&host.assets.join("RustHome"), false),
            )?;
            home::install(view);
            Ok(Kind::Home)
        })
    });
    match opened {
        Ok(opened) => {
            // SAFETY: checked non-null; writable as the caller promises.
            unsafe { handle.write(opened) };
            OK
        }
        Err(code) => code,
    }
}

/// What a page's constructor gets.
struct Host<'a> {
    compositor: Compositor,
    root: ContainerVisual,
    /// The container that `root` lies in, under the fields of the page.
    over: ContainerVisual,
    size: (f32, f32),
    assets: &'a Path,
    /// The handle the page will have.
    handle: u64,
}

/// Borrows `length` bytes at `pointer` as UTF-8.
///
/// # Safety
/// `pointer` points to `length` readable bytes that live while the result is used, or is null.
unsafe fn text<'a>(pointer: *const u8, length: usize) -> Option<&'a str> {
    if pointer.is_null() {
        return None;
    }
    // SAFETY: the caller's promise.
    std::str::from_utf8(unsafe { std::slice::from_raw_parts(pointer, length) }).ok()
}

/// Where a C# host has a page opened.
///
/// # Safety
/// As `bale_ui_open`.
unsafe fn ground<'a>(
    (compositor, container): (*mut c_void, *mut c_void),
    (width, height, scale): (f32, f32, f32),
    (assets, assets_length): (*const u8, usize),
) -> std::result::Result<Ground<'a>, i32> {
    if compositor.is_null() || container.is_null() || assets.is_null() {
        return Err(E_POINTER);
    }
    // SAFETY: non-null and, as the caller promises, live through this call; only borrowed here.
    let (compositor, container) = unsafe {
        (
            IInspectable::from_raw_borrowed(&compositor),
            IInspectable::from_raw_borrowed(&container),
        )
    };
    // SAFETY: the caller's promise.
    let assets = unsafe { text(assets, assets_length) };
    let (Some(compositor), Some(container), Some(assets), Some(size)) =
        (compositor, container, assets, pixels(width, height, scale))
    else {
        return Err(E_INVALIDARG);
    };
    let ground = || {
        Result::Ok(Ground {
            compositor: compositor.cast()?,
            container: container.cast()?,
            size,
            scale,
            assets: Path::new(assets),
        })
    };
    ground().map_err(|error| error.code().0)
}

/// Opens a page that `make` draws in the accent of the viewer who is here, and gives its handle, or an HRESULT.
fn open_drawn(
    ground: &Ground,
    place: Place,
    make: impl FnOnce(&Host) -> Result<Kind>,
) -> std::result::Result<u64, i32> {
    static HOOK: Once = Once::new();
    HOOK.call_once(log::install_panic_hook);
    let mut opened = Err(E_UNEXPECTED);
    guard_at(place, "open", || {
        opened = open_on(ground, place, make)
            .inspect(|handle| {
                if let Some(argb) = app_abi::highlight() {
                    set_accent(*handle, argb);
                }
            })
            .map_err(|error| error.code().0);
        OK
    });
    opened
}

/// Where a page opens.
struct Ground<'a> {
    compositor: Compositor,
    container: ContainerVisual,
    /// In physical pixels, of which the host's unit has `scale`.
    size: (f32, f32),
    scale: f32,
    assets: &'a Path,
}

/// Opens a page that `make` draws, and gives its handle.
fn open_on(ground: &Ground, place: Place, make: impl FnOnce(&Host) -> Result<Kind>) -> Result<u64> {
    let open = STATE.with_borrow_mut(|state| state.at(place).as_ref().map(|open| open.kind));
    if let Some(kind) = open {
        if kind.installed() {
            return Err(HRESULT(E_ILLEGAL_STATE).into());
        }
        // A panic ended that page.
        close(place);
    }
    open_in(ground, make).inspect_err(|error| {
        // make can install the renderer before attachment fails. No handle will reach the host.
        close(place);
        log::write(&format!("no page: {error}"));
    })
}

fn open_in(ground: &Ground, make: impl FnOnce(&Host) -> Result<Kind>) -> Result<u64> {
    let (size, scale) = (ground.size, ground.scale);
    let (compositor, container) = (ground.compositor.clone(), ground.container.clone());
    #[cfg(feature = "debug-probes")]
    let (asked, started) = (ms_since_process_start(), Instant::now());
    let root = compositor.CreateContainerVisual()?;
    to_host_units(&root, scale)?;
    let (drawn, bar, over) = (
        compositor.CreateContainerVisual()?,
        compositor.CreateContainerVisual()?,
        compositor.CreateContainerVisual()?,
    );
    for layer in [&drawn, &bar, &over] {
        root.Children()?.InsertAtTop(layer)?;
    }
    let handle = STATE.with_borrow(|state| state.opened + 1);
    let kind = make(&Host {
        compositor,
        root: drawn,
        over: container.clone(),
        size,
        assets: ground.assets,
        handle,
    })?;
    container.Children()?.InsertAtTop(&root)?;
    log::write(&format!("page opened: {kind:?} {size:?} at {scale}"));
    STATE.with_borrow_mut(|state| {
        state.opened = handle;
        *state.at(kind.place()) = Some(Open {
            handle,
            kind,
            root,
            container,
            bar,
            over,
            leave_visual: false,
            scale,
            assets: ground.assets.to_path_buf(),
            field_keys: std::collections::HashSet::new(),
            gate: HoldGate::default(),
            presses: Presses::default(),
            #[cfg(feature = "debug-probes")]
            asked,
            #[cfg(feature = "debug-probes")]
            open_ms: started.elapsed().as_secs_f32() * 1000.0,
            #[cfg(feature = "debug-probes")]
            key_ms: Vec::new(),
        });
        Ok(handle)
    })
}

/// A key as XAML reports it: `KeyRoutedEventArgs.OriginalKey`, down or up, and whether it repeats. Returns a [`Reply`].
#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_key(handle: u64, key: i32, is_down: i32, is_repeat: i32) -> i32 {
    match key_reply(handle, key, is_down, is_repeat) {
        // What is above an app page isn't the host's.
        LEAVE_UP if app_abi::go_above(handle) => Reply::Handled as i32,
        reply => reply,
    }
}

fn key_reply(handle: u64, key: i32, is_down: i32, is_repeat: i32) -> i32 {
    if let Some(reply) = app_abi::key_of_back(handle, key, is_down != 0, is_repeat != 0) {
        return reply as i32;
    }
    if let Some(reply) = app_abi::key_over_page(handle, key, is_down != 0, is_repeat != 0) {
        return reply as i32;
    }
    // A text field with focus gets each key first, outside the page's borrow: the system calls back.
    let place = place_of(handle);
    let has_field = place == Place::Page && ui::win::entry::active().is_some();
    if is_down != 0 && has_field && page(handle, "key", |_| OK) == OK {
        let taken = guard("field key", || {
            i32::from(ui::win::entry::key(key, is_repeat != 0) != ui::win::entry::Key::NotText)
        });
        if taken == 1 {
            return page(handle, "key", |open| {
                open.field_keys.insert(key);
                Reply::Handled as i32
            });
        }
    }
    let press = Press {
        key,
        is_down: is_down != 0,
        is_repeat: is_repeat != 0,
    };
    if place == Place::Page && app_abi::key_of_page(press) {
        return Reply::Handled as i32;
    }
    if is_down != 0
        && let Some(reply) = app_abi::key_beside(handle, key, is_repeat != 0)
    {
        return reply as i32;
    }
    if is_down != 0 && Action::from_key(key).is_some_and(Action::is_direction) {
        app_abi::direction_pressed(handle);
    }
    let reply = drawn_page_key(handle, key, is_down != 0, is_repeat != 0);
    match (reply, Action::from_key(key)) {
        (LEAVE_UP | LEAVE_BACK, Some(action)) if app_abi::leave(handle, action) => {
            Reply::Handled as i32
        }
        _ => reply,
    }
}

const LEAVE_UP: i32 = Reply::LeaveUp as i32;
const LEAVE_BACK: i32 = Reply::LeaveBack as i32;

fn drawn_page_key(handle: u64, key: i32, is_down: bool, is_repeat: bool) -> i32 {
    page(handle, "key", |open| {
        if !is_down && open.field_keys.remove(&key) {
            return Reply::Handled as i32;
        }
        if matches!(open.kind, Kind::Shell | Kind::Failed) {
            // Its keys act as they go down, and the state had them.
            return Reply::NotHandled as i32;
        }
        if open.kind == Kind::Calendar {
            let press = Press {
                key,
                is_down,
                is_repeat,
            };
            match calendar::with("key", |view| Ok(view.key(press))) {
                Some(true) => {
                    // What began on the page ends with the release, wherever that goes.
                    if !is_down {
                        open.presses.accept(key, false, false);
                    }
                    return Reply::Handled as i32;
                }
                Some(false) => {}
                None => return E_UNEXPECTED,
            }
        }
        if card_key(open.kind, key, is_down, is_repeat) {
            return Reply::Handled as i32;
        }
        let Some(action) = Action::from_key(key) else {
            return Reply::NotHandled as i32;
        };
        let now = ms_since_process_start() as u64;
        if !open.presses.accept(key, is_down, is_repeat)
            || !open.gate.accept(action, is_repeat, now)
        {
            return Reply::Handled as i32;
        }
        #[cfg(feature = "debug-probes")]
        let started = Instant::now();
        let (_changed, result) = match open.kind {
            #[cfg(feature = "debug-probes")]
            Kind::Home => match home::with("key", |view| view.input(action)) {
                Some(changed) => (
                    changed,
                    reply(action == Action::Up, action == Action::Back, changed),
                ),
                None => return E_UNEXPECTED,
            },
            Kind::Grid => match grid::with("key", |view| view.input(action)) {
                Some(moved) => (moved != Move::Nothing, grid_reply(moved)),
                None => return E_UNEXPECTED,
            },
            Kind::Landing => match landing::with("key", |view| view.input(action)) {
                Some(moved) => (moved != LandingMove::Nothing, landing_reply(moved)),
                None => return E_UNEXPECTED,
            },
            Kind::Detail => match detail::with("key", |view| view.input(action, is_repeat)) {
                Some(moved) => (
                    moved != DetailMove::Nothing,
                    match moved {
                        DetailMove::Back => Reply::LeaveBack,
                        DetailMove::LeaveUp => Reply::LeaveUp,
                        _ => Reply::Handled,
                    },
                ),
                None => return E_UNEXPECTED,
            },
            Kind::Settings => match settings::with("key", |view| view.input(action)) {
                Some(moved) => (
                    moved != SettingsMove::Nothing,
                    match moved {
                        SettingsMove::Back => Reply::LeaveBack,
                        SettingsMove::LeaveUp => Reply::LeaveUp,
                        _ => Reply::Handled,
                    },
                ),
                None => return E_UNEXPECTED,
            },
            Kind::Profiles => match profiles::with("key", |view| view.input(action)) {
                Some(moved) => (
                    moved != ProfilesMove::Nothing,
                    match moved {
                        ProfilesMove::Back => Reply::LeaveBack,
                        ProfilesMove::LeaveUp => Reply::LeaveUp,
                        _ => Reply::Handled,
                    },
                ),
                None => return E_UNEXPECTED,
            },
            Kind::SignIn => match signin::with("key", |view| view.input(action)) {
                Some(moved) => (
                    moved != SignInMove::Nothing,
                    match moved {
                        SignInMove::Back => Reply::LeaveBack,
                        SignInMove::LeaveUp => Reply::LeaveUp,
                        _ => Reply::Handled,
                    },
                ),
                None => return E_UNEXPECTED,
            },
            Kind::Player => match player_layer::with("key", |view| view.input(action)) {
                Some(moved) => (
                    moved != PlayerMove::Nothing,
                    match moved {
                        PlayerMove::Back => Reply::LeaveBack,
                        PlayerMove::LeaveUp => Reply::LeaveUp,
                        _ => Reply::Handled,
                    },
                ),
                None => return E_UNEXPECTED,
            },
            Kind::Calendar => match calendar::with("key", |view| view.input(action)) {
                Some(moved) => (
                    moved != CalendarMove::Nothing,
                    match moved {
                        CalendarMove::Back => Reply::LeaveBack,
                        CalendarMove::LeaveUp => Reply::LeaveUp,
                        _ => Reply::Handled,
                    },
                ),
                None => return E_UNEXPECTED,
            },
            Kind::HomeSections => match home_sections::with("key", |view| view.input(action)) {
                Some(moved) => (
                    moved != SectionsMove::Nothing,
                    match moved {
                        SectionsMove::LeaveUp => Reply::LeaveUp,
                        _ => Reply::Handled,
                    },
                ),
                None => return E_UNEXPECTED,
            },
            Kind::Shell | Kind::Failed => return Reply::NotHandled as i32,
            Kind::Pictures => match avatars::with("key", |view| view.input(action)) {
                Some(moved) => (
                    moved != PicturesMove::Nothing,
                    match moved {
                        PicturesMove::Back => Reply::LeaveBack,
                        PicturesMove::LeaveUp => Reply::LeaveUp,
                        _ => Reply::Handled,
                    },
                ),
                None => return E_UNEXPECTED,
            },
        };
        #[cfg(feature = "debug-probes")]
        if _changed {
            if open.key_ms.len() == KEY_TIMES {
                open.key_ms.remove(0);
            }
            open.key_ms.push(started.elapsed().as_secs_f32() * 1000.0);
        }
        result as i32
    })
}

/// Select and Menu on a card of a page that times them. False: the drawn page gets the key as ever.
fn card_key(kind: Kind, key: i32, is_down: bool, is_repeat: bool) -> bool {
    const WHAT: &str = "card key";
    let is_taken = match kind {
        Kind::Landing => landing::with(WHAT, |view| Ok(view.card_key(key, is_down, is_repeat))),
        Kind::Grid => grid::with(WHAT, |view| Ok(view.card_key(key, is_down, is_repeat))),
        Kind::Detail => detail::with(WHAT, |view| Ok(view.card_key(key, is_down, is_repeat))),
        Kind::Calendar => calendar::with(WHAT, |view| Ok(view.card_key(key, is_down, is_repeat))),
        _ => None,
    };
    is_taken == Some(true)
}

/// The reply to a grid's move: it leaves up or back, or keeps the key.
fn grid_reply(moved: Move) -> Reply {
    match moved {
        Move::LeaveUp => Reply::LeaveUp,
        Move::Back => Reply::LeaveBack,
        _ => Reply::Handled,
    }
}

/// The reply to a landing's move: it leaves up or back, or keeps the key.
fn landing_reply(moved: LandingMove) -> Reply {
    match moved {
        LandingMove::LeaveUp => Reply::LeaveUp,
        LandingMove::Back => Reply::LeaveBack,
        _ => Reply::Handled,
    }
}

/// What every page does alike: the host's focus, a resize, a suspension and a return.
trait Common {
    fn set_active(&mut self, active: bool) -> Result<()>;
    fn resize(&mut self, window: (f32, f32)) -> Result<()>;
    fn trim(&self);
    fn check_device(&mut self);
    fn set_accent(&mut self, argb: u32) -> Result<()>;
}

macro_rules! common {
    ($view:ty) => {
        impl Common for $view {
            fn set_active(&mut self, active: bool) -> Result<()> {
                <$view>::set_active(self, active)
            }
            fn resize(&mut self, window: (f32, f32)) -> Result<()> {
                <$view>::resize(self, window)
            }
            fn trim(&self) {
                <$view>::trim(self)
            }
            fn check_device(&mut self) {
                <$view>::check_device(self)
            }
            fn set_accent(&mut self, argb: u32) -> Result<()> {
                <$view>::set_accent(self, argb)
            }
        }
    };
}

#[cfg(feature = "debug-probes")]
common!(HomeView);
common!(GridView);
common!(LandingView);
common!(DetailView);
common!(SettingsView);
common!(ProfilesView);
common!(SignInView);
common!(AvatarsView);
common!(PlayerView);
common!(CalendarView);
common!(HomeSectionsView);
common!(ShellView);

/// Runs `work` on the open page, whichever it is.
fn either(open: &Open, what: &str, work: impl Fn(&mut dyn Common) -> Result<()>) -> i32 {
    let done = match open.kind {
        #[cfg(feature = "debug-probes")]
        Kind::Home => home::with(what, |view| work(view)),
        Kind::Grid => grid::with(what, |view| work(view)),
        Kind::Landing => landing::with(what, |view| work(view)),
        Kind::Detail => detail::with(what, |view| work(view)),
        Kind::Settings => settings::with(what, |view| work(view)),
        Kind::Profiles => profiles::with(what, |view| work(view)),
        Kind::SignIn => signin::with(what, |view| work(view)),
        Kind::Pictures => avatars::with(what, |view| work(view)),
        Kind::Player => player_layer::with(what, |view| work(view)),
        Kind::Calendar => calendar::with(what, |view| work(view)),
        Kind::HomeSections => home_sections::with(what, |view| work(view)),
        Kind::Shell => shell::with(what, |view| work(view)),
        Kind::Failed => Some(()),
    };
    if done.is_some() { OK } else { E_UNEXPECTED }
}

/// The host's focus came to the page (non-zero) or left it.
#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_focus(handle: u64, focused: i32) -> i32 {
    if app_abi::host_focus(handle, focused != 0) {
        return page(handle, "focus", |_| OK);
    }
    page(handle, "focus", |open| {
        either(open, "focus", |view| view.set_active(focused != 0))
    })
}

/// The accent of the viewer who is here (0xAARRGGBB, made opaque), or high contrast's colour: the page draws its focus and marks
/// with it from now on. Until the first call a page uses `color::ACCENT_FALLBACK`.
fn set_accent(handle: u64, argb: u32) {
    page(handle, "accent", |open| {
        either(open, "accent", |view| view.set_accent(argb))
    });
}

/// The same for everything that is open, the player's layer too.
fn set_highlight(argb: u32) {
    let handles = STATE.with_borrow(|state| {
        let open = [&state.open, &state.shell].into_iter().flatten();
        open.map(|open| open.handle).collect::<Vec<_>>()
    });
    for handle in handles {
        set_accent(handle, argb);
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_resize(handle: u64, width: f32, height: f32, scale: f32) -> i32 {
    let done = page(handle, "resize", |open| {
        let Some(size) = pixels(width, height, scale) else {
            return E_INVALIDARG;
        };
        if let Err(error) = to_host_units(&open.root, scale) {
            return error.code().0;
        }
        open.scale = scale;
        ui::win::fields::with("resize", |layer| layer.set_scale(scale));
        if open.kind.place() == Place::Page {
            backbar::resize(&open.bar, size);
            over_page::resize(size);
        }
        either(open, "resize", |view| view.resize(size))
    });
    app_abi::resized(handle);
    done
}

/// The app is being suspended: gives back what the driver caches.
#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_suspend(handle: u64) -> i32 {
    app_abi::app_power(handle, false);
    page(handle, "suspend", |open| {
        either(open, "suspend", |view| {
            view.trim();
            Ok(())
        })
    })
}

/// The app is back: the page draws itself again if its graphics device went meanwhile.
#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_resume(handle: u64) -> i32 {
    app_abi::app_power(handle, true);
    page(handle, "resume", |open| {
        backbar::with("back bar check", |view| {
            view.recover();
            Ok(())
        });
        over_page::with("over the page check", |view| {
            view.recover();
            Ok(())
        });
        either(open, "resume", |view| {
            view.check_device();
            Ok(())
        })
    })
}

/// Pictures from the disk that a returning page shows are still being decoded or uploaded.
fn is_artwork_pending(handle: u64) -> bool {
    let code = page(handle, "return artwork", |open| {
        let pending = match open.kind {
            Kind::Landing => landing::with("return artwork", |v| Ok(v.artwork_pending())),
            Kind::Grid => grid::with("return artwork", |v| Ok(v.artwork_pending())),
            Kind::Detail => detail::with("return artwork", |v| Ok(v.artwork_pending())),
            _ => None,
        };
        if pending == Some(true) {
            S_FALSE
        } else {
            log::write(&format!("{:?} restore artwork ready", open.kind));
            OK
        }
    });
    code == S_FALSE
}

/// Runs `work` on `handle`'s Detail page.
fn on_detail(handle: u64, what: &str, work: impl FnOnce(&mut DetailView) -> Result<()>) -> i32 {
    page(handle, what, |open| {
        if open.kind != Kind::Detail {
            return E_HANDLE;
        }
        if detail::with(what, work).is_some() {
            OK
        } else {
            E_UNEXPECTED
        }
    })
}

/// Puts focus on action `index` without a slide (a return from the player or a menu).
#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_detail_focus_action(handle: u64, index: i32) -> i32 {
    let Ok(index) = usize::try_from(index) else {
        return E_INVALIDARG;
    };
    on_detail(handle, "focus action", |view| view.focus_action(index))
}

/// Measurements as UTF-8 JSON, of the page if `handle` is an open one's. Give the text back to `bale_ui_free`.
///
/// # Safety
/// `text` and `length` are writable.
#[cfg(feature = "debug-probes")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_stats(handle: u64, text: *mut *mut u8, length: *mut usize) -> i32 {
    if text.is_null() || length.is_null() {
        return E_POINTER;
    }
    guard("stats", || {
        let json = stats(handle).to_string().into_bytes().into_boxed_slice();
        // SAFETY: checked non-null; writable as the caller promises.
        unsafe {
            length.write(json.len());
            text.write(Box::into_raw(json).cast());
        }
        OK
    })
}

/// The open landing or grid page at rest as Trueline screen JSON (UTF-8), in epx from the screen's top left; give
/// the text back to `bale_ui_free`. E_NOTIMPL for Home, S_FALSE and nothing written before the page is built.
///
/// # Safety
/// `text` and `length` are writable.
#[cfg(feature = "debug-probes")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_trueline(
    handle: u64,
    text: *mut *mut u8,
    length: *mut usize,
) -> i32 {
    if text.is_null() || length.is_null() {
        return E_POINTER;
    }
    let mut found = None;
    let hr = page(handle, "trueline", |open| {
        let done = match open.kind {
            Kind::Home | Kind::Shell | Kind::Failed => return E_NOTIMPL,
            Kind::Grid => grid::with("trueline", |view| {
                found = view.trueline();
                Ok(())
            }),
            Kind::Landing => landing::with("trueline", |view| {
                found = view.trueline();
                Ok(())
            }),
            Kind::Detail => detail::with("trueline", |view| {
                found = view.trueline();
                Ok(())
            }),
            Kind::Settings => settings::with("trueline", |view| {
                found = view.trueline();
                Ok(())
            }),
            Kind::Profiles => profiles::with("trueline", |view| {
                found = view.trueline();
                Ok(())
            }),
            Kind::SignIn => signin::with("trueline", |view| {
                found = view.trueline();
                Ok(())
            }),
            Kind::Player => player_layer::with("trueline", |view| {
                found = view.trueline();
                Ok(())
            }),
            Kind::Pictures => avatars::with("trueline", |view| {
                found = view.trueline();
                Ok(())
            }),
            Kind::Calendar => calendar::with("trueline", |view| {
                found = view.trueline();
                Ok(())
            }),
            Kind::HomeSections => home_sections::with("trueline", |view| {
                found = view.trueline();
                Ok(())
            }),
        };
        if done.is_some() { OK } else { E_UNEXPECTED }
    });
    if hr < 0 {
        return hr;
    }
    let Some(json) = found else {
        return S_FALSE;
    };
    let json = json.into_bytes().into_boxed_slice();
    // SAFETY: checked non-null; writable as the caller promises.
    unsafe {
        length.write(json.len());
        text.write(Box::into_raw(json).cast());
    }
    OK
}

/// Frees a text the DLL gave (`bale_app_menu_card`, `bale_ui_stats`, `bale_ui_trueline`). From any thread.
///
/// # Safety
/// `text` and `length` are what one such call wrote, not freed yet, or `text` is null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_free(text: *mut u8, length: usize) {
    if !text.is_null() {
        // SAFETY: the box that call gave away, which had `length` bytes.
        drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(text, length)) });
    }
}

/// Closes the page. A second call, or a stale handle, does nothing.
#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_close(handle: u64, transition: i32) -> i32 {
    let place = place_of(handle);
    guard_at(place, "close", || {
        if STATE.with_borrow_mut(|state| {
            let Some(open) = state.of(handle) else {
                return false;
            };
            // Closing the only live controller must not erase the outgoing slot while the
            // incoming one is hidden for artwork preparation. Whoever has the container drops it then.
            open.leave_visual = transition != 0 && open.kind != Kind::Player;
            true
        }) {
            close(place);
        }
        OK
    })
}

#[cfg(feature = "debug-probes")]
fn stats(handle: u64) -> Value {
    STATE.with_borrow(|state| {
        let open = state.open.as_ref().filter(|open| open.handle == handle);
        let lines = log::lines();
        json!({
            "opened": state.opened,
            "closed": state.closed,
            // Two while a page is open.
            "picture_workers": picture_workers(),
            "page": open.and_then(page_stats),
            "over_page": open.map(|_| app_abi::over_page_stats()),
            "field": open.map(|open| app_abi::field_stats(open.scale)),
            "log": lines[lines.len().saturating_sub(128)..],
        })
    })
}

#[cfg(feature = "debug-probes")]
fn page_stats(open: &Open) -> Option<Value> {
    let since = |ms: Option<f64>| ms.map(|ms| ms - open.asked);
    let mut keys = open.key_ms.clone();
    keys.sort_by(f32::total_cmp);
    let keys = json!({
        "count": keys.len(),
        "p50": keys.get(keys.len() / 2),
        "max": keys.last(),
    });
    if open.kind == Kind::Failed {
        return Some(json!({ "kind": "failed" }));
    }
    if open.kind == Kind::Landing {
        let (at, hero_kind, hero_details, memory, gpu) = landing::with("stats", |view| {
            let hero = view.shown_hero();
            Ok((
                view.place(),
                hero.map(|h| if h.logo.is_some() { "logo" } else { "title" }),
                hero.map(|h| h.details.clone()),
                view.memory(),
                view.gpu_memory()?,
            ))
        })?;
        return Some(json!({
            "kind": "landing",
            "state": at.state,
            "row": at.row,
            "column": at.column,
            "rows": at.rows,
            "hero": at.hero,
            "hero_kind": hero_kind,
            "hero_details": hero_details,
            "realised_rows": at.realised_rows,
            "realised_cards": at.realised_cards,
            "pictures_shown": at.pictures_shown,
            "pending_pictures": at.pending,
            "picture_files": at.files,
            "wanted_pictures": at.wanted,
            "backdrops_shown": at.backdrops_shown,
            "backdrop_ahead": at.backdrop_ahead,
            "surfaces": memory.surfaces,
            "surface_bytes": memory.surface_bytes,
            "shadows": memory.shadows,
            "shadow_bytes_estimate": memory.shadow_bytes,
            "process_gpu_bytes": gpu.usage,
            "process_gpu_budget_bytes": gpu.budget,
            "open_call_ms": open.open_ms,
            "key_ui_thread_ms": keys,
        }));
    }
    if open.kind == Kind::Detail {
        let (at, memory, gpu) = detail::with("stats", |view| {
            Ok((view.place(), view.memory(), view.gpu_memory()?))
        })?;
        return Some(json!({
            "kind": "detail",
            "state": at.state,
            "loading_shape": at.loading_shape,
            "loading_section": at.loading_section,
            "empty_section": at.empty_section,
            "zone": at.zone,
            "action": at.action,
            "section": at.section,
            "column": at.column,
            "sections": at.sections,
            "realised_cards": at.realised_cards,
            "pictures_shown": at.pictures_shown,
            "pending_pictures": at.pending,
            "picture_files": at.files,
            "wanted_pictures": at.wanted,
            "surfaces": memory.surfaces,
            "surface_bytes": memory.surface_bytes,
            "process_gpu_bytes": gpu.usage,
            "process_gpu_budget_bytes": gpu.budget,
            "open_call_ms": open.open_ms,
            "key_ui_thread_ms": keys,
        }));
    }
    if open.kind == Kind::Player {
        let (options, at, name, visible, still_loaded, memory, gpu) =
            player_layer::with("stats", |view| {
                Ok((
                view.shelf_stats().map(|shelf| {
                    json!({
                        "tab": shelf.tab,
                        "on_tab": shelf.on_tab,
                        "focused_item": if shelf.on_tab { None } else { shelf.item },
                        "stats_page": shelf.page.map(|(n, count)| format!("{}/{}", n + 1, count)),
                        "scroll_epx": shelf.scroll,
                    })
                }),
                view.at(),
                view.focus_name(),
                view.is_visible(),
                view.up_next_still_loaded(),
                view.memory(),
                view.gpu_memory()?,
            ))
            })?;
        return Some(json!({
            "kind": "player",
            "visible": visible,
            "up_next_still_loaded": still_loaded,
            "options_open": options.is_some(),
            "options": options,
            "focus_button": match at { PlayerAt::Bar => None, PlayerAt::Button(i) => Some(i) },
            "focus_name": name,
            "surfaces": memory.surfaces,
            "surface_bytes": memory.surface_bytes,
            "process_gpu_bytes": gpu.usage,
            "process_gpu_budget_bytes": gpu.budget,
            "open_call_ms": open.open_ms,
            "key_ui_thread_ms": keys,
        }));
    }
    if open.kind == Kind::Calendar {
        let (at, card, name, day, picker, memory, gpu) = calendar::with("stats", |view| {
            Ok((
                view.at(),
                view.focused_card(),
                view.focus_name(),
                view.day_stats(),
                view.picker().map(|picker| {
                    let (zone, index) = match picker.focus {
                        PickerFocus::Title(index) => ("title", Some(index)),
                        PickerFocus::Cell(index) => ("cell", Some(index)),
                        PickerFocus::Today => ("today", None),
                    };
                    json!({"level": picker.level.name(), "zone": zone, "focus": index,
                        "name": picker.focused_name(), "scroll_epx": 0})
                }),
                view.memory(),
                view.gpu_memory()?,
            ))
        })?;
        return Some(json!({
            "kind": "calendar",
            "focus": calendar_at_name(at),
            "focus_card": card,
            "focus_name": name,
            "day_state": day.0,
            "picker": picker,
            "day_cards": day.1,
            "cards_made": day.2,
            "pictures_shown": day.3,
            "surfaces": memory.surfaces,
            "surface_bytes": memory.surface_bytes,
            "process_gpu_bytes": gpu.usage,
            "process_gpu_budget_bytes": gpu.budget,
            "open_call_ms": open.open_ms,
            "key_ui_thread_ms": keys,
        }));
    }
    if open.kind == Kind::HomeSections {
        let (at, grabbed, name, stats, memory, gpu) = home_sections::with("stats", |view| {
            Ok((
                view.at(),
                view.grabbed(),
                view.focus_name(),
                view.stats(),
                view.memory(),
                view.gpu_memory()?,
            ))
        })?;
        let (focus, index) = match at {
            SectionsAt::Pill(p) => ("pill", p),
            SectionsAt::Row(i) => ("row", i),
        };
        return Some(json!({
            "kind": "home_sections",
            "focus": focus,
            "focus_index": index,
            "focus_name": name,
            "grabbed": grabbed,
            "mode": stats.0,
            "rows": stats.1,
            "visible_rows": stats.2,
            "thumbnails_shown": stats.3,
            "scroll_epx": stats.4,
            "surfaces": memory.surfaces,
            "surface_bytes": memory.surface_bytes,
            "process_gpu_bytes": gpu.usage,
            "process_gpu_budget_bytes": gpu.budget,
            "open_call_ms": open.open_ms,
            "key_ui_thread_ms": keys,
        }));
    }
    if open.kind == Kind::Pictures {
        let (probe, at, name, memory, gpu) = avatars::with("stats", |view| {
            Ok((
                view.text_probe()?,
                view.at(),
                view.focus_name(),
                view.memory(),
                view.gpu_memory()?,
            ))
        })?;
        let (pill, picture) = match at {
            PicturesAt::Pill(i) => (Some(i), None),
            PicturesAt::Picture(i) => (None, Some(i)),
        };
        return Some(json!({
            "kind": "pictures",
            "inter": inter_json(&probe),
            "focus_pill": pill,
            "focus_picture": picture,
            "focus_name": name,
            "surfaces": memory.surfaces,
            "surface_bytes": memory.surface_bytes,
            "process_gpu_bytes": gpu.usage,
            "process_gpu_budget_bytes": gpu.budget,
            "open_call_ms": open.open_ms,
            "key_ui_thread_ms": keys,
        }));
    }
    if open.kind == Kind::SignIn {
        let (probe, focused, name, items, tops, avatar, memory, gpu) =
            signin::with("stats", |view| {
                Ok((
                    view.text_probe()?,
                    view.focused(),
                    view.focused_name(),
                    view.items(),
                    view.tops(),
                    view.avatar_status(),
                    view.memory(),
                    view.gpu_memory()?,
                ))
            })?;
        return Some(json!({
            "kind": "signin",
            "avatar": avatar.map(|loaded| json!({"renderer": "rust", "loaded": loaded})),
            "inter": inter_json(&probe),
            "items": items,
            "focus_item": focused.map(|f| f.0),
            "focus_index": focused.map(|f| f.1),
            "focus_name": name,
            "column_top_centred_epx": tops.0,
            "column_top_epx": tops.1,
            "surfaces": memory.surfaces,
            "surface_bytes": memory.surface_bytes,
            "process_gpu_bytes": gpu.usage,
            "process_gpu_budget_bytes": gpu.budget,
            "open_call_ms": open.open_ms,
            "key_ui_thread_ms": keys,
        }));
    }
    if open.kind == Kind::Profiles {
        let (at, tiles, names, memory, gpu) = profiles::with("stats", |view| {
            Ok((
                view.at(),
                view.tiles(),
                view.names(),
                view.memory(),
                view.gpu_memory()?,
            ))
        })?;
        let (tile, button) = match at {
            ProfilesAt::Tile(i) => (Some(i), None),
            ProfilesAt::Button(j) => (None, Some(j)),
        };
        return Some(json!({
            "kind": "profiles",
            "tiles": tiles,
            "focus_tile": tile,
            "focus_button": button,
            "focus_name": names.1,
            "tile_names": names.0,
            "surfaces": memory.surfaces,
            "surface_bytes": memory.surface_bytes,
            "process_gpu_bytes": gpu.usage,
            "process_gpu_budget_bytes": gpu.budget,
            "open_call_ms": open.open_ms,
            "key_ui_thread_ms": keys,
        }));
    }
    if open.kind == Kind::Settings {
        let (at, memory, gpu) = settings::with("stats", |view| {
            Ok((view.place(), view.memory(), view.gpu_memory()?))
        })?;
        return Some(json!({
            "kind": "settings",
            "category": at.category,
            "row": at.row,
            "offset_epx": at.offset,
            "lines": at.lines,
            "surfaces": memory.surfaces,
            "surface_bytes": memory.surface_bytes,
            "process_gpu_bytes": gpu.usage,
            "process_gpu_budget_bytes": gpu.budget,
            "open_call_ms": open.open_ms,
            "key_ui_thread_ms": keys,
        }));
    }
    if open.kind == Kind::Grid {
        let (at, memory, gpu) = grid::with("stats", |view| {
            Ok((view.place(), view.memory(), view.gpu_memory()?))
        })?;
        return Some(json!({
            "kind": "grid",
            "state": at.state,
            "focus": at.focus,
            "on_footer": at.on_footer,
            "control": at.control,
            "person": at.person,
            "alphabet": at.alphabet.map(|(index, name)| json!({"focus": index, "name": name})),
            "top_row": at.top_row,
            "count": at.count,
            "offset_epx": at.offset,
            "realised_cards": at.realised_cards,
            "pictures_shown": at.pictures_shown,
            "pending_pictures": at.pending,
            "picture_files": at.files,
            "wanted_pictures": at.wanted,
            "surfaces": memory.surfaces,
            "surface_bytes": memory.surface_bytes,
            "process_gpu_bytes": gpu.usage,
            "process_gpu_budget_bytes": gpu.budget,
            "open_call_ms": open.open_ms,
            "key_ui_thread_ms": keys,
        }));
    }
    let (at, memory, gpu, startup) = home::with("stats", |view| {
        Ok((
            view.place(),
            view.memory(),
            view.gpu_memory()?,
            view.startup(),
        ))
    })?;
    Some(json!({
        "kind": "home",
        "row": at.row,
        "column": at.column,
        "zone": format!("{:?}", at.zone),
        "pending_pictures": at.pending,
        "realised_cards": at.realised_cards,
        "surfaces": memory.surfaces,
        "surface_bytes": memory.surface_bytes,
        "process_gpu_bytes": gpu.usage,
        "process_gpu_budget_bytes": gpu.budget,
        // Since the page was asked for.
        "open_call_ms": open.open_ms,
        "first_commit_ms": since(startup.first_commit),
        "all_visible_pictures_ms": since(startup.all_pictures),
        "key_ui_thread_ms": keys,
    }))
}

/// Inter as DirectWrite loaded it: the family, its variable axes (0: named instances only, opsz ignored), and two page
/// titles' advance widths in epx (opsz 18, as XAML: 125.3 and 195.8; opsz 14: 126.8 and 198.1).
#[cfg(feature = "debug-probes")]
fn inter_json(probe: &(String, u32, f32, f32)) -> Value {
    json!({
        "family": probe.0,
        "axes": probe.1,
        "edit_profile_epx": probe.2,
        "choose_a_picture_epx": probe.3,
    })
}

#[cfg(feature = "debug-probes")]
fn calendar_at_name(at: CalendarAt) -> &'static str {
    match at {
        CalendarAt::Month => "month",
        CalendarAt::Filter => "filter",
        CalendarAt::Strip => "strip",
        CalendarAt::Grid => "grid",
    }
}

/// The shell's drawing memory as one UTF-8 line (for `rust-shell stats`): the thread's shared device and text engine
/// counts, then each shell slot's surfaces and shadows. Writes at most `capacity` bytes to `out` and the full length to
/// `length`.
///
/// # Safety
/// `out` has `capacity` writable bytes (or is null with `capacity` 0); `length` is writable.
#[cfg(feature = "debug-probes")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_shell_memory(
    out: *mut u8,
    capacity: usize,
    length: *mut usize,
) -> i32 {
    if length.is_null() || (out.is_null() && capacity > 0) {
        return E_POINTER;
    }
    let text = catch_unwind(|| {
        let (contexts, devices, engines) = ui::win::shared_counts();
        let line = |name: &str, memory: Option<ui::win::Memory>| match memory {
            Some(m) => format!(
                "{name} {} surfaces {} KiB, {} shadows ~{} KiB",
                m.surfaces,
                m.surface_bytes / 1024,
                m.shadows,
                m.shadow_bytes / 1024
            ),
            None => format!("{name} closed"),
        };
        let (live, bytes) = ui::win::live_surfaces();
        format!(
            "{contexts} drawing contexts on {devices} device(s) ever made, {engines} text engine(s), {live} surfaces {} KiB live in all; {}; {}; {}; {}",
            bytes / 1024,
            line("bar", ui::win::topbar::with("bar memory", |v| Ok(v.memory()))),
            line("back bar", ui::win::backbar::with("back bar memory", |v| Ok(v.memory()))),
            line("profile menu", ui::win::profilemenu::with("menu memory", |v| Ok(v.memory()))),
            line("menus", ui::win::pieces::with("pieces memory", |v| Ok(v.memory()))),
        )
    })
    .unwrap_or_default();
    let bytes = text.as_bytes();
    // SAFETY: checked above; the caller's promise on `out` and `length`.
    unsafe {
        length.write(bytes.len());
        if capacity > 0 {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), out, bytes.len().min(capacity));
        }
    }
    OK
}
