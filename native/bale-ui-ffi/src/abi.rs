use std::cell::RefCell;
use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::Once;
use std::time::Instant;

use serde_json::{Value, json};
use std::sync::Arc;
use ui::avatars::{At as PicturesAt, Move as PicturesMove};
use ui::calendar::{At as CalendarAt, Move as CalendarMove};
use ui::calendar::{PickerFocus, PickerLevel, PickerMetrics};
use ui::card::{Badge, BadgePosition, BadgeStyle, Face};
use ui::detail::Move as DetailMove;
use ui::grid::Move;
use ui::home_sections::{At as SectionsAt, Move as SectionsMove};
use ui::icon::{Glyph, Icon};
use ui::input::{Action, HoldGate, Presses};
use ui::landing::Move as LandingMove;
use ui::log;
use ui::player::{At as PlayerAt, Move as PlayerMove};
use ui::profiles::{At as ProfilesAt, Move as ProfilesMove};
use ui::requests::Move as RequestsMove;
use ui::settings::Move as SettingsMove;
use ui::signin::Move as SignInMove;
use ui::win::accent::{AccentData, Paint};
use ui::win::avatars::{
    self, AvatarsView, Content as PicturesContent, Event as PicturesEvent, Picture as PictureSlot,
    Pill as PicturePill, Places as PicturePlaces,
};
use ui::win::calendar::{
    self, CalendarView, Content as CalendarContent, Day as CalendarDay, Event as CalendarEvent,
    Places as CalendarPlaces,
};
use ui::win::calendar_day::{
    Art as ReleaseArt, Body as DayBody, Day as CalendarDayContent, Places as DayPlaces, Release,
};
use ui::win::calendar_picker::{Picker, PickerCell, Shade};
use ui::win::detail::{
    self, ActionItem, ActionKind, DetailView, Event as DetailEvent, Page as DetailPage, SeasonTab,
    Section as DetailSection, SectionCard, SectionShape, State as DetailState, TitleArtKeys,
};
use ui::win::grid::{
    self, Control, Event, GridView, Header, Item, Letters, More, Person, PersonItem,
    State as GridState,
};
use ui::win::home::{self, HomeView};
use ui::win::home_sections::{
    self, Content as SectionsContent, Event as SectionsEvent, HomeSectionsView,
    Mode as SectionsMode, Places as SectionsPlaces, Row as SectionRow,
};
use ui::win::landing::{
    self, Card as LandingCard, Event as LandingEvent, Hero, LandingView, Rating, Row as LandingRow,
    Shape as LandingShape, State as LandingState,
};
use ui::win::overlay::{Fill as OverlayFill, Piece as OverlayPiece};
use ui::win::player::{
    self, Button as PlayerButton, Content as PlayerContent, Event as PlayerEvent,
    Menu as PlayerMenu, MenuRow as PlayerMenuRow, PlayerView, Progress as PlayerProgress, Shelf,
    ShelfContent, ShelfInfo, ShelfPill, ShelfPills, ShelfStats, ShelfTile,
};
use ui::win::profiles::{
    self, Button as ProfileButton, Content as ProfilesContent, Event as ProfilesEvent,
    ProfilesView, Tile as ProfileTile,
};
use ui::win::requests::{
    self, Background as RequestBackground, Badge as RequestBadge, Card as RequestCard,
    Content as RequestsContent, Event as RequestsEvent, Marquee, RequestsView, Row as RequestRow,
    State as RequestsState, Status as RequestStatus, Track as RequestTrack,
};
use ui::win::settings::{
    self, Account as SettingsAccount, Category, ChoiceData, Content, Event as SettingsEvent, Line,
    Row as SettingsRow, SettingsView,
};
use ui::win::signin::{
    self, Button as SignInButton, Card as SignInCard, Content as SignInContent,
    Event as SignInEvent, Gap as SignInGap, Ink as SignInInk, Item as SignInItem,
    Placed as SignInPlaced, Round as SignInRound, Side as SignInSide, SignInView,
    Width as SignInWidth,
};
use ui::win::{UiThread, ms_since_process_start, picture_workers, sample};
use windows::UI::Composition::{Compositor, ContainerVisual};
use windows_core::{IInspectable, Interface, Result};
use windows_numerics::Vector3;

use crate::look::parse_look;
use crate::{Reply, reply};

/// Bumped whenever an export's signature or meaning changes; C# refuses a mismatched DLL.
#[path = "dialog_abi.rs"]
mod dialog_abi;
#[path = "panel_abi.rs"]
mod panel_abi;

#[path = "bar_abi.rs"]
mod bar_abi;
#[path = "menu_abi.rs"]
mod menu_abi;
#[path = "pieces_abi.rs"]
mod pieces_abi;

const ABI_VERSION: u32 = 44;

const OK: i32 = 0;
const S_FALSE: i32 = 1;
const E_UNEXPECTED: i32 = 0x8000_FFFF_u32 as i32;
const E_INVALIDARG: i32 = 0x8007_0057_u32 as i32;
const E_POINTER: i32 = 0x8000_4003_u32 as i32;
const E_NOTIMPL: i32 = 0x8000_4001_u32 as i32;
/// The handle's page is closed.
const E_HANDLE: i32 = 0x8007_0006_u32 as i32;
/// Another page is open: there is one at a time.
const E_ILLEGAL_STATE: i32 = 0x8000_000E_u32 as i32;

/// How many of the newest keys' times are kept.
const KEY_TIMES: usize = 1000;

/// Which page a handle is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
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
    Requests,
    HomeSections,
}

impl Kind {
    fn installed(self) -> bool {
        match self {
            Self::Home => home::installed(),
            Self::Grid => grid::installed(),
            Self::Landing => landing::installed(),
            Self::Detail => detail::installed(),
            Self::Settings => settings::installed(),
            Self::Profiles => profiles::installed(),
            Self::SignIn => signin::installed(),
            Self::Pictures => avatars::installed(),
            Self::Player => player::installed(),
            Self::Calendar => calendar::installed(),
            Self::Requests => requests::installed(),
            Self::HomeSections => home_sections::installed(),
        }
    }
}

/// The grid's events to the host, as `bale_ui_grid_open`'s callback gets them: `(kind, index, extra, text, length)`.
pub type Events = extern "C" fn(i32, i32, i32, *const u8, usize);

struct Open {
    handle: u64,
    kind: Kind,
    /// The page's parent visual, inside the host's container: it turns the page's physical pixels into the host's units.
    root: ContainerVisual,
    container: ContainerVisual,
    /// The XAML slot owns the last frame through its outgoing animation.
    leave_visual: bool,
    gate: HoldGate,
    presses: Presses,
    /// When the page was asked for, in milliseconds since the process started, and how long the call took.
    asked: f64,
    open_ms: f32,
    /// UI-thread milliseconds of each key that did something.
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

/// The calling thread's page, and how many there have been.
#[derive(Default)]
struct State {
    open: Option<Open>,
    opened: u64,
    closed: u64,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}

/// Runs an export. A panic ends the page.
fn guard(what: &str, work: impl FnOnce() -> i32) -> i32 {
    catch_unwind(AssertUnwindSafe(work)).unwrap_or_else(|_| {
        log::write(&format!("{what} panicked"));
        let _ = catch_unwind(close);
        E_UNEXPECTED
    })
}

/// Runs `work` on the state of `handle`'s page, if that is still there.
fn page(handle: u64, what: &str, work: impl FnOnce(&mut Open) -> i32) -> i32 {
    guard(what, || {
        STATE.with_borrow_mut(|state| match &mut state.open {
            Some(open) if open.handle == handle && open.kind.installed() => work(open),
            _ => E_HANDLE,
        })
    })
}

/// Runs `work` on the grid page. It may be gone afterwards: `grid::with` closes one that panics.
fn grid_view(what: &str, work: impl FnOnce(&mut GridView) -> Result<()>) -> i32 {
    if grid::with(what, work).is_some() {
        OK
    } else {
        E_UNEXPECTED
    }
}

fn close() {
    home::uninstall();
    grid::uninstall();
    landing::uninstall();
    detail::uninstall();
    settings::uninstall();
    profiles::uninstall();
    signin::uninstall();
    avatars::uninstall();
    player::uninstall();
    calendar::uninstall();
    requests::uninstall();
    home_sections::uninstall();
    // Dropped outside the borrow.
    let open = STATE.with_borrow_mut(|state| {
        let open = state.open.take();
        state.closed += u64::from(open.is_some());
        open
    });
    if let Some(open) = open {
        log::write(&format!(
            "page closed: {:?} outgoing visual {}",
            open.kind, open.leave_visual
        ));
    }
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
    // SAFETY: the caller's promises, passed on.
    unsafe {
        open_page(
            (compositor, container),
            (width, height, scale),
            (assets, assets_length),
            handle,
            |host| {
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
            },
        )
    }
}

/// Opens a grid page (ui-pages.md B.2 item 2) titled `title` (UTF-8) in `container`, as `bale_ui_open` the Home page.
/// `card_kind`: 0, the rail's poster (the only kind so far). `events` gets the page's events, on this thread and never
/// inside a call to the DLL; see the crate's documentation for their meaning. The page starts loading (its skeleton).
///
/// # Safety
/// As `bale_ui_open`; `title` points to `title_length` bytes; `events` stays callable until the page is closed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_grid_open(
    compositor: *mut c_void,
    container: *mut c_void,
    width: f32,
    height: f32,
    scale: f32,
    assets: *const u8,
    assets_length: usize,
    title: *const u8,
    title_length: usize,
    card_kind: i32,
    events: Option<Events>,
    handle: *mut u64,
) -> i32 {
    let (Some(events), false) = (events, title.is_null()) else {
        return E_POINTER;
    };
    if card_kind != 0 {
        return E_INVALIDARG;
    }
    // SAFETY: the caller's promise.
    let Some(title) = (unsafe { text(title, title_length) }) else {
        return E_INVALIDARG;
    };
    let title = title.to_owned();
    // SAFETY: the caller's promises, passed on.
    unsafe {
        open_page(
            (compositor, container),
            (width, height, scale),
            (assets, assets_length),
            handle,
            |host| {
                let handle = host.handle;
                let sink = Arc::new(move |event: Event| deliver(handle, events, event));
                let view = GridView::new(
                    &host.compositor,
                    &host.root,
                    host.size,
                    &host.assets.join("Fonts"),
                    UiThread::current()?,
                    title,
                    sink,
                )?;
                grid::install(view);
                Ok(Kind::Grid)
            },
        )
    }
}

/// Gives `event` to the host, if `handle`'s page is still the open one.
fn deliver(handle: u64, events: Events, event: Event) {
    let open = STATE.with_borrow(|state| state.open.as_ref().is_some_and(|o| o.handle == handle));
    if !open {
        return;
    }
    let index = |index: Option<usize>| index.map_or(-1, |i| i32::try_from(i).unwrap_or(i32::MAX));
    let (kind, first, second, text) = match event {
        Event::Activate { index: at, id } => (1, index(Some(at)), -1, id),
        Event::WantPictures(keys) => (2, -1, -1, json!(keys).to_string()),
        Event::Focus {
            index: at,
            last_visible,
            name,
        } => (3, index(at), index(last_visible), name),
        Event::NearEnd {
            index: at,
            last_visible,
        } => (4, index(Some(at)), index(last_visible), String::new()),
        Event::Retry => (5, -1, -1, String::new()),
        Event::RetryMore => (6, -1, -1, String::new()),
        Event::Control { index: at } => (7, index(Some(at)), -1, String::new()),
        Event::ControlFocus { index: at, name } => (8, index(Some(at)), -1, name),
        Event::Action => (9, -1, -1, String::new()),
        Event::Letter { entry, from_card } => {
            (10, index(Some(entry)), i32::from(from_card), String::new())
        }
        Event::Above => (11, -1, -1, String::new()),
        Event::AboveFocus { name } => (12, -1, -1, name),
        Event::Person { index: at } => (13, index(Some(at)), -1, String::new()),
        Event::PersonFocus { index: at, name } => (14, index(Some(at)), -1, name),
    };
    events(kind, first, second, text.as_ptr(), text.len());
}

/// What a page's constructor gets.
struct Host<'a> {
    compositor: Compositor,
    root: ContainerVisual,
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

/// The common part of opening a page: checks, the root visual, the state.
///
/// # Safety
/// As `bale_ui_open`.
unsafe fn open_page(
    (compositor, container): (*mut c_void, *mut c_void),
    (width, height, scale): (f32, f32, f32),
    (assets, assets_length): (*const u8, usize),
    handle: *mut u64,
    make: impl FnOnce(&Host) -> Result<Kind>,
) -> i32 {
    static HOOK: Once = Once::new();
    HOOK.call_once(log::install_panic_hook);
    if compositor.is_null() || container.is_null() || assets.is_null() || handle.is_null() {
        return E_POINTER;
    }
    guard("open", || {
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
            return E_INVALIDARG;
        };
        let open = STATE.with_borrow(|state| state.open.as_ref().map(|open| open.kind));
        if let Some(kind) = open {
            if kind.installed() {
                return E_ILLEGAL_STATE;
            }
            // A panic ended that page.
            close();
        }
        match open_in(compositor, container, size, scale, Path::new(assets), make) {
            Ok(opened) => {
                // SAFETY: checked non-null; writable as the caller promises.
                unsafe { handle.write(opened) };
                OK
            }
            Err(error) => {
                // make can install the renderer before attachment fails. No handle will reach the host.
                close();
                log::write(&format!("no page: {error}"));
                error.code().0
            }
        }
    })
}

fn open_in(
    compositor: &IInspectable,
    container: &IInspectable,
    size: (f32, f32),
    scale: f32,
    assets: &Path,
    make: impl FnOnce(&Host) -> Result<Kind>,
) -> Result<u64> {
    let (asked, started) = (ms_since_process_start(), Instant::now());
    let compositor: Compositor = compositor.cast()?;
    let container: ContainerVisual = container.cast()?;
    let root = compositor.CreateContainerVisual()?;
    to_host_units(&root, scale)?;
    let handle = STATE.with_borrow(|state| state.opened + 1);
    let kind = make(&Host {
        compositor,
        root: root.clone(),
        size,
        assets,
        handle,
    })?;
    container.Children()?.InsertAtTop(&root)?;
    log::write(&format!("page opened: {kind:?} {size:?} at {scale}"));
    STATE.with_borrow_mut(|state| {
        state.opened = handle;
        state.open = Some(Open {
            handle,
            kind,
            root,
            container,
            leave_visual: false,
            gate: HoldGate::default(),
            presses: Presses::default(),
            asked,
            open_ms: started.elapsed().as_secs_f32() * 1000.0,
            key_ms: Vec::new(),
        });
        Ok(handle)
    })
}

/// A key as XAML reports it: `KeyRoutedEventArgs.OriginalKey`, down or up, and whether it repeats. Returns a [`Reply`].
#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_key(handle: u64, key: i32, is_down: i32, is_repeat: i32) -> i32 {
    page(handle, "key", |open| {
        let Some(action) = Action::from_key(key) else {
            return Reply::NotHandled as i32;
        };
        let now = ms_since_process_start() as u64;
        if !open.presses.accept(key, is_down != 0, is_repeat != 0)
            || !open.gate.accept(action, is_repeat != 0, now)
        {
            return Reply::Handled as i32;
        }
        let started = Instant::now();
        let (changed, result) = match open.kind {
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
            Kind::Detail => match detail::with("key", |view| view.input(action)) {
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
            Kind::Player => match player::with("key", |view| view.input(action)) {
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
                        SectionsMove::Back => Reply::LeaveBack,
                        SectionsMove::LeaveUp => Reply::LeaveUp,
                        _ => Reply::Handled,
                    },
                ),
                None => return E_UNEXPECTED,
            },
            Kind::Requests => match requests::with("key", |view| view.input(action)) {
                Some(moved) => (
                    moved != RequestsMove::Nothing,
                    match moved {
                        RequestsMove::Back => Reply::LeaveBack,
                        RequestsMove::LeaveUp => Reply::LeaveUp,
                        _ => Reply::Handled,
                    },
                ),
                None => return E_UNEXPECTED,
            },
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
        if changed {
            if open.key_ms.len() == KEY_TIMES {
                open.key_ms.remove(0);
            }
            open.key_ms.push(started.elapsed().as_secs_f32() * 1000.0);
        }
        result as i32
    })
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
common!(RequestsView);
common!(HomeSectionsView);

/// Runs `work` on the open page, whichever it is.
fn either(open: &Open, what: &str, work: impl Fn(&mut dyn Common) -> Result<()>) -> i32 {
    let done = match open.kind {
        Kind::Home => home::with(what, |view| work(view)),
        Kind::Grid => grid::with(what, |view| work(view)),
        Kind::Landing => landing::with(what, |view| work(view)),
        Kind::Detail => detail::with(what, |view| work(view)),
        Kind::Settings => settings::with(what, |view| work(view)),
        Kind::Profiles => profiles::with(what, |view| work(view)),
        Kind::SignIn => signin::with(what, |view| work(view)),
        Kind::Pictures => avatars::with(what, |view| work(view)),
        Kind::Player => player::with(what, |view| work(view)),
        Kind::Calendar => calendar::with(what, |view| work(view)),
        Kind::Requests => requests::with(what, |view| work(view)),
        Kind::HomeSections => home_sections::with(what, |view| work(view)),
    };
    if done.is_some() { OK } else { E_UNEXPECTED }
}

/// The host's focus came to the page (non-zero) or left it.
#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_focus(handle: u64, focused: i32) -> i32 {
    page(handle, "focus", |open| {
        either(open, "focus", |view| view.set_active(focused != 0))
    })
}

/// The viewer's accent (0xAARRGGBB, made opaque): the page draws its accent parts with it from now on and repaints
/// them when it changed. Until the first call a page uses `color::ACCENT_FALLBACK`.
#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_set_accent(handle: u64, argb: u32) -> i32 {
    page(handle, "accent", |open| {
        either(open, "accent", |view| view.set_accent(argb))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_resize(handle: u64, width: f32, height: f32, scale: f32) -> i32 {
    page(handle, "resize", |open| {
        let Some(size) = pixels(width, height, scale) else {
            return E_INVALIDARG;
        };
        if let Err(error) = to_host_units(&open.root, scale) {
            return error.code().0;
        }
        either(open, "resize", |view| view.resize(size))
    })
}

/// The app is being suspended: gives back what the driver caches.
#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_suspend(handle: u64) -> i32 {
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
    page(handle, "resume", |open| {
        either(open, "resume", |view| {
            view.check_device();
            Ok(())
        })
    })
}

/// Runs `work` on `handle`'s grid page.
fn on_grid(handle: u64, what: &str, work: impl FnOnce(&mut GridView) -> Result<()>) -> i32 {
    page(handle, what, |open| {
        if open.kind == Kind::Grid {
            grid_view(what, work)
        } else {
            E_HANDLE
        }
    })
}

/// Which visible slot (landing) or resting line (grid) holds the focused card.
#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_return_slot(handle: u64) -> i32 {
    page(handle, "return slot", |open| {
        let slot = match open.kind {
            Kind::Landing => landing::with("return slot", |v| Ok(v.return_slot())),
            Kind::Grid => grid::with("return slot", |v| Ok(v.return_slot())),
            _ => None,
        };
        slot.unwrap_or_default() as i32
    })
}

/// S_FALSE while disk hits in the returning viewport are still being decoded or uploaded.
#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_artwork_pending(handle: u64) -> i32 {
    page(handle, "return artwork", |open| {
        let pending = match open.kind {
            Kind::Landing => landing::with("return artwork", |v| Ok(v.artwork_pending())),
            Kind::Grid => grid::with("return artwork", |v| Ok(v.artwork_pending())),
            _ => None,
        };
        if pending == Some(true) {
            S_FALSE
        } else {
            log::write(&format!("{:?} restore artwork ready", open.kind));
            OK
        }
    })
}

/// Sets the grid's items from UTF-8 JSON (the crate's documentation has its shape); `append` (non-zero) adds a next
/// page's to them, else they replace them. Restore focus on the given resting line when supplied.
///
/// # Safety
/// `json` points to `json_length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_grid_set_items(
    handle: u64,
    json: *const u8,
    json_length: usize,
    append: i32,
    focus: i32,
    line: i32,
) -> i32 {
    // SAFETY: the caller's promise.
    let Some(json) = (unsafe { text(json, json_length) }) else {
        return E_POINTER;
    };
    let Some((items, style, sections)) = parse_items(json) else {
        return E_INVALIDARG;
    };
    on_grid(handle, "items", |view| {
        view.set_items(
            items,
            style,
            sections,
            append != 0,
            usize::try_from(focus).ok().zip(usize::try_from(line).ok()),
        )
    })
}

/// Sets what the grid shows: 0 its items, 1 its skeleton (loading), 2 the empty state (`heading` and `hint`), 3 the
/// error state (`heading`, with Retry). Texts are UTF-8; null with length 0 when not needed.
///
/// # Safety
/// `heading` and `hint` point to their lengths' bytes, or are null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_grid_set_state(
    handle: u64,
    state: i32,
    heading: *const u8,
    heading_length: usize,
    hint: *const u8,
    hint_length: usize,
) -> i32 {
    // SAFETY: the caller's promise.
    let (heading, hint) = unsafe { (text(heading, heading_length), text(hint, hint_length)) };
    let (heading, hint) = (
        heading.unwrap_or_default().to_owned(),
        hint.unwrap_or_default().to_owned(),
    );
    let state = match state {
        0 => GridState::Content,
        1 => GridState::Loading,
        2 => GridState::Empty { heading, hint },
        3 => GridState::Error { message: heading },
        _ => return E_INVALIDARG,
    };
    on_grid(handle, "state", |view| view.set_state(state))
}

/// The next page's state: 0 none on its way, 1 loading, 2 failed (Retry under the last row).
#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_grid_set_more(handle: u64, more: i32) -> i32 {
    let more = match more {
        0 => More::Idle,
        1 => More::Loading,
        2 => More::Failed,
        _ => return E_INVALIDARG,
    };
    on_grid(handle, "more", |view| view.set_more(more))
}

/// The picture of `key` (as an item named it) is the file at `path`; a null `path` says it could not be had.
///
/// # Safety
/// `key` and `path` point to their lengths' bytes; `path` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_grid_picture(
    handle: u64,
    key: *const u8,
    key_length: usize,
    path: *const u8,
    path_length: usize,
    cached: i32,
) -> i32 {
    // SAFETY: the caller's promise.
    let (key, path) = unsafe { (text(key, key_length), text(path, path_length)) };
    let Some(key) = key else {
        return E_POINTER;
    };
    let path = path.map(std::path::PathBuf::from);
    on_grid(handle, "picture", |view| {
        view.picture(key, path, cached != 0)
    })
}

/// Sets the header around the title (UTF-8 JSON): `{"count": text | null, "caption": text | null, "controls":
/// [{"label", "detail": text | null, "glyph": "sort" | "filter" | "clear" | null, "badge": text | null, "active",
/// "name"}]}`. Focus on a control stays on the same place.
///
/// # Safety
/// `json` points to `json_length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_grid_set_header(
    handle: u64,
    json: *const u8,
    json_length: usize,
) -> i32 {
    // SAFETY: the caller's promise.
    let Some(json) = (unsafe { text(json, json_length) }) else {
        return E_POINTER;
    };
    let Some(header) = parse_header(json) else {
        return E_INVALIDARG;
    };
    on_grid(handle, "header", |view| view.set_header(header))
}

/// The button under an empty page's message, or a second one under an error's Retry (Clear filters): `label` points
/// to `label_length` bytes of UTF-8; an empty label (or null) removes it. Choosing it gives event 9.
///
/// # Safety
/// `label` points to `label_length` readable bytes, or is null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_grid_set_action(
    handle: u64,
    label: *const u8,
    label_length: usize,
) -> i32 {
    let action = if label.is_null() || label_length == 0 {
        None
    } else {
        // SAFETY: the caller's promise.
        let Some(label) = (unsafe { text(label, label_length) }) else {
            return E_INVALIDARG;
        };
        Some(label.to_owned())
    };
    on_grid(handle, "action", |view| view.set_action(action))
}

/// Makes the grid a person's page, or updates its info box (UTF-8 JSON): `{"name", "initials", "photo": key | null,
/// "birth", "bio", "details"}` (ABI 10).
///
/// # Safety
/// `json` points to `json_length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_grid_set_person(
    handle: u64,
    json: *const u8,
    json_length: usize,
) -> i32 {
    // SAFETY: the caller's promise.
    let Some(json) = (unsafe { text(json, json_length) }) else {
        return E_POINTER;
    };
    let Some(person) = parse_person(json) else {
        return E_INVALIDARG;
    };
    on_grid(handle, "person", |view| view.set_person(person))
}

fn parse_person(json: &str) -> Option<Person> {
    let value: Value = serde_json::from_str(json).ok()?;
    let string = |key: &str| {
        value
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    value.as_object()?;
    Some(Person {
        name: string("name"),
        initials: string("initials"),
        photo: value
            .get("photo")
            .and_then(Value::as_str)
            .map(str::to_owned),
        birth: string("birth"),
        bio: string("bio"),
        details: string("details"),
    })
}

/// Search's People rail (UTF-8 JSON): `[{"name", "picture": key | null}]`; an empty array takes it away (ABI 11).
///
/// # Safety
/// `json` points to `json_length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_grid_set_people(
    handle: u64,
    json: *const u8,
    json_length: usize,
) -> i32 {
    // SAFETY: the caller's promise.
    let Some(json) = (unsafe { text(json, json_length) }) else {
        return E_POINTER;
    };
    let Some(people) = parse_people(json) else {
        return E_INVALIDARG;
    };
    on_grid(handle, "people", |view| view.set_people(people))
}

fn parse_people(json: &str) -> Option<Vec<PersonItem>> {
    let value: Value = serde_json::from_str(json).ok()?;
    value
        .as_array()?
        .iter()
        .map(|person| {
            Some(PersonItem {
                name: person.get("name")?.as_str()?.to_owned(),
                picture: person
                    .get("picture")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
            })
        })
        .collect()
}

/// Puts focus on person `index` of Search's People rail without a slide (ABI 11).
#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_grid_focus_person(handle: u64, index: i32) -> i32 {
    let Ok(index) = usize::try_from(index) else {
        return E_INVALIDARG;
    };
    on_grid(handle, "focus person", |view| view.focus_person(index))
}

/// Puts focus on header control `index`, as a closed panel returns it to the pill that opened it.
#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_grid_focus_control(handle: u64, index: i32) -> i32 {
    let Ok(index) = usize::try_from(index) else {
        return E_INVALIDARG;
    };
    on_grid(handle, "focus control", |view| view.focus_control(index))
}

/// Puts focus on card `index` without a slide, as a return to the page does; -1 (ABI 11): under the header, the
/// remembered card or the first button under the message (a failed search's Retry).
#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_grid_focus_item(handle: u64, index: i32) -> i32 {
    if index == -1 {
        return on_grid(handle, "focus body", GridView::focus_body);
    }
    let Ok(index) = usize::try_from(index) else {
        return E_INVALIDARG;
    };
    on_grid(handle, "focus item", |view| view.focus_item(index))
}

/// Opens a landing page (Home, a library's Recommended, For You) in `container`, which the host has put in its page
/// under its top bar. `events(kind, first, second, text, text_length)` is called on the UI thread, never inside a call
/// to the DLL; see the crate's documentation. The page starts with its skeleton.
///
/// # Safety
/// As `bale_ui_open`; `events` stays callable until the page is closed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_landing_open(
    compositor: *mut c_void,
    container: *mut c_void,
    width: f32,
    height: f32,
    scale: f32,
    assets: *const u8,
    assets_length: usize,
    events: Option<Events>,
    handle: *mut u64,
) -> i32 {
    let Some(events) = events else {
        return E_POINTER;
    };
    // SAFETY: the caller's promises, passed on.
    unsafe {
        open_page(
            (compositor, container),
            (width, height, scale),
            (assets, assets_length),
            handle,
            |host| {
                let handle = host.handle;
                let sink =
                    Arc::new(move |event: LandingEvent| deliver_landing(handle, events, event));
                let view = LandingView::new(
                    &host.compositor,
                    &host.root,
                    host.size,
                    &host.assets.join("Fonts"),
                    UiThread::current()?,
                    sink,
                )?;
                landing::install(view);
                Ok(Kind::Landing)
            },
        )
    }
}

/// Gives a landing's `event` to the host, if `handle`'s page is still the open one.
fn deliver_landing(handle: u64, events: Events, event: LandingEvent) {
    let open = STATE.with_borrow(|state| state.open.as_ref().is_some_and(|o| o.handle == handle));
    if !open {
        return;
    }
    let index = |index: usize| i32::try_from(index).unwrap_or(i32::MAX);
    let (kind, first, second, text) = match event {
        LandingEvent::Activate { row, column, id } => (1, index(row), index(column), id),
        LandingEvent::WantPictures(keys) => (2, -1, -1, json!(keys).to_string()),
        LandingEvent::Focus { row, column, name } => {
            (3, row.map_or(-1, index), index(column), name)
        }
        LandingEvent::Hero { row, column, id } => (4, index(row), index(column), id),
        LandingEvent::Button => (5, -1, -1, String::new()),
    };
    events(kind, first, second, text.as_ptr(), text.len());
}

/// Runs `work` on `handle`'s landing page.
fn on_landing(handle: u64, what: &str, work: impl FnOnce(&mut LandingView) -> Result<()>) -> i32 {
    page(handle, what, |open| {
        if open.kind != Kind::Landing {
            return E_HANDLE;
        }
        if landing::with(what, work).is_some() {
            OK
        } else {
            E_UNEXPECTED
        }
    })
}

/// Sets the landing's rows from UTF-8 JSON (the crate's documentation has its shape), focus on card (`row`,
/// `column`) when there is one (a return to the page), else on the first; the hero shows it at once.
///
/// # Safety
/// `json` points to `json_length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_landing_set_rows(
    handle: u64,
    json: *const u8,
    json_length: usize,
    row: i32,
    column: i32,
) -> i32 {
    // SAFETY: the caller's promise.
    let Some(json) = (unsafe { text(json, json_length) }) else {
        return E_POINTER;
    };
    let Some((rows, style)) = parse_landing_rows(json) else {
        return E_INVALIDARG;
    };
    let focus = usize::try_from(row).ok().zip(usize::try_from(column).ok());
    on_landing(handle, "rows", |view| view.set_rows(rows, style, focus))
}

/// What the landing shows: 0 its rows, 1 its skeleton, 2 the empty state (`heading`, `hint` and the button `label`,
/// which may be empty: no button), 3 the error state (`heading`, and `label` on its button). Texts are UTF-8; null with
/// length 0 when not needed.
///
/// # Safety
/// The texts point to their lengths' bytes, or are null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_landing_set_state(
    handle: u64,
    state: i32,
    heading: *const u8,
    heading_length: usize,
    hint: *const u8,
    hint_length: usize,
    label: *const u8,
    label_length: usize,
) -> i32 {
    // SAFETY: the caller's promise.
    let (heading, hint, label) = unsafe {
        (
            text(heading, heading_length).unwrap_or_default().to_owned(),
            text(hint, hint_length).unwrap_or_default().to_owned(),
            text(label, label_length).unwrap_or_default().to_owned(),
        )
    };
    let state = match state {
        0 => LandingState::Content,
        1 => LandingState::Loading,
        2 => LandingState::Empty {
            heading,
            hint,
            button: (!label.is_empty()).then_some(label),
        },
        3 => LandingState::Error {
            message: heading,
            button: label,
        },
        _ => return E_INVALIDARG,
    };
    on_landing(handle, "state", |view| view.set_state(state))
}

/// What the host learned of a card after it set the rows (UTF-8 JSON): `{"id", "metadata": [text, ...] | null,
/// "ratings": [...], "details": text | null, "credit"}`, as a card's hero has them; null keeps what the card had.
///
/// # Safety
/// `json` points to `json_length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_landing_set_hero(
    handle: u64,
    json: *const u8,
    json_length: usize,
) -> i32 {
    // SAFETY: the caller's promise.
    let Some(json) = (unsafe { text(json, json_length) }) else {
        return E_POINTER;
    };
    let Ok(value) = serde_json::from_str::<Value>(json) else {
        return E_INVALIDARG;
    };
    let (Some(id), Some(ratings)) = (
        value.get("id").and_then(Value::as_str),
        parse_ratings(value.get("ratings")),
    ) else {
        return E_INVALIDARG;
    };
    let metadata = parse_texts(value.get("metadata"));
    let details = value.get("details").and_then(Value::as_str).map(|details| {
        let credit = value
            .get("credit")
            .and_then(Value::as_str)
            .unwrap_or_default();
        (details.to_owned(), credit.to_owned())
    });
    on_landing(handle, "hero", |view| {
        view.set_hero(
            id,
            metadata,
            ratings,
            details,
            value
                .get("logo")
                .map(|logo| logo.as_str().map(str::to_owned)),
        )
    })
}

/// The picture of `key` is the file at `path`; a null `path` says it could not be had.
///
/// # Safety
/// `key` and `path` point to their lengths' bytes; `path` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_landing_picture(
    handle: u64,
    key: *const u8,
    key_length: usize,
    path: *const u8,
    path_length: usize,
    cached: i32,
) -> i32 {
    // SAFETY: the caller's promise.
    let (key, path) = unsafe { (text(key, key_length), text(path, path_length)) };
    let Some(key) = key else {
        return E_POINTER;
    };
    let path = path.map(std::path::PathBuf::from);
    on_landing(handle, "picture", |view| {
        view.picture(key, path, cached != 0)
    })
}

/// Puts focus on card (`row`, `column`) without a slide, as a return to the page does.
#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_landing_focus_card(handle: u64, row: i32, column: i32) -> i32 {
    let (Ok(row), Ok(column)) = (usize::try_from(row), usize::try_from(column)) else {
        return E_INVALIDARG;
    };
    on_landing(handle, "focus card", |view| view.focus_card(row, column))
}

/// The focused card's art at rest in epx from the page's top left, written to `rect` as left, top, width, height
/// (the host anchors its card menu there); S_FALSE and nothing written when no card has focus.
///
/// # Safety
/// `rect` points to four writable floats.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_landing_focused_art(handle: u64, rect: *mut f32) -> i32 {
    if rect.is_null() {
        return E_POINTER;
    }
    page(handle, "focused art", |open| {
        let mut found = None;
        let result = match open.kind {
            Kind::Landing => landing::with("focused art", |view| {
                found = view.focused_art();
                Ok(())
            }),
            Kind::Grid => grid::with("focused art", |view| {
                found = view.focused_art();
                Ok(())
            }),
            Kind::Detail => detail::with("focused art", |view| {
                found = view.focused_art();
                Ok(())
            }),
            Kind::Calendar => calendar::with("focused art", |view| {
                found = view.focused_art();
                Ok(())
            }),
            _ => return S_FALSE,
        };
        if result.is_none() {
            return E_UNEXPECTED;
        }
        let Some(art) = found else {
            return S_FALSE;
        };
        // SAFETY: the caller gives four writable floats.
        unsafe { std::ptr::copy_nonoverlapping(art.as_ptr(), rect, 4) };
        OK
    })
}

/// Opens the Detail page in `container`, which fills the host's page (Detail has no top bar). Events as the
/// crate's documentation says. The page starts with its skeleton.
///
/// # Safety
/// As `bale_ui_open`; `events` stays callable until the page is closed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_detail_open(
    compositor: *mut c_void,
    container: *mut c_void,
    width: f32,
    height: f32,
    scale: f32,
    assets: *const u8,
    assets_length: usize,
    events: Option<Events>,
    handle: *mut u64,
) -> i32 {
    let Some(events) = events else {
        return E_POINTER;
    };
    // SAFETY: the caller's promises, passed on.
    unsafe {
        open_page(
            (compositor, container),
            (width, height, scale),
            (assets, assets_length),
            handle,
            |host| {
                let handle = host.handle;
                let sink =
                    Arc::new(move |event: DetailEvent| deliver_detail(handle, events, event));
                let view = DetailView::new(
                    &host.compositor,
                    &host.root,
                    host.size,
                    &host.assets.join("Fonts"),
                    UiThread::current()?,
                    sink,
                )?;
                detail::install(view);
                Ok(Kind::Detail)
            },
        )
    }
}

/// Gives the Detail page's `event` to the host, if `handle`'s page is still the open one.
fn deliver_detail(handle: u64, events: Events, event: DetailEvent) {
    let open = STATE.with_borrow(|state| state.open.as_ref().is_some_and(|o| o.handle == handle));
    if !open {
        return;
    }
    let index = |index: usize| i32::try_from(index).unwrap_or(i32::MAX);
    let (kind, first, second, text) = match event {
        DetailEvent::Card {
            section,
            column,
            id,
        } => (1, index(section), index(column), id),
        DetailEvent::WantPictures(keys) => (2, -1, -1, json!(keys).to_string()),
        DetailEvent::Focus {
            first,
            second,
            name,
        } => (3, first, second, name),
        DetailEvent::Action { index: at, kind } => (4, index(at), -1, kind.to_owned()),
        DetailEvent::Synopsis => (5, -1, -1, String::new()),
        DetailEvent::Button => (6, -1, -1, String::new()),
    };
    events(kind, first, second, text.as_ptr(), text.len());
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

/// Sets the title's page from UTF-8 JSON (the crate's documentation has its shape); focus on card (`section`,
/// `column`) when both are 0 or more (a return), else where it was.
///
/// # Safety
/// `json` points to `json_length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_detail_set(
    handle: u64,
    json: *const u8,
    json_length: usize,
    section: i32,
    column: i32,
) -> i32 {
    // SAFETY: the caller's promise.
    let Some(json) = (unsafe { text(json, json_length) }) else {
        return E_POINTER;
    };
    let Some(page) = parse_detail(json) else {
        return E_INVALIDARG;
    };
    let focus = usize::try_from(section)
        .ok()
        .zip(usize::try_from(column).ok());
    on_detail(handle, "page", |view| view.set_page(page, focus))
}

/// The hero and the action row alone, from the same JSON as [`bale_ui_detail_set`] (its sections ignored): the
/// sections, their visuals and focus stay (ABI 9).
///
/// # Safety
/// `json` points to `json_length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_detail_set_top(
    handle: u64,
    json: *const u8,
    json_length: usize,
) -> i32 {
    // SAFETY: the caller's promise.
    let Some(json) = (unsafe { text(json, json_length) }) else {
        return E_POINTER;
    };
    let Some(page) = parse_detail(json) else {
        return E_INVALIDARG;
    };
    on_detail(handle, "top", |view| view.set_top(page.hero, page.actions))
}

/// What the Detail page shows: 0 its content, 1 its skeleton, 3 the error (`heading`, and `label` on its button).
///
/// # Safety
/// The texts point to their lengths' bytes, or are null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_detail_set_state(
    handle: u64,
    state: i32,
    heading: *const u8,
    heading_length: usize,
    label: *const u8,
    label_length: usize,
) -> i32 {
    // SAFETY: the caller's promise.
    let (heading, label) = unsafe {
        (
            text(heading, heading_length).unwrap_or_default().to_owned(),
            text(label, label_length).unwrap_or_default().to_owned(),
        )
    };
    let state = match state {
        0 => DetailState::Content,
        1 => DetailState::Loading,
        3 => DetailState::Error {
            message: heading,
            button: label,
        },
        _ => return E_INVALIDARG,
    };
    on_detail(handle, "state", |view| view.set_state(state))
}

/// The picture of `key` is the file at `path`; a null `path` says it could not be had.
///
/// # Safety
/// `key` and `path` point to their lengths' bytes; `path` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_detail_picture(
    handle: u64,
    key: *const u8,
    key_length: usize,
    path: *const u8,
    path_length: usize,
    cached: i32,
) -> i32 {
    // SAFETY: the caller's promise.
    let (key, path) = unsafe { (text(key, key_length), text(path, path_length)) };
    let Some(key) = key else {
        return E_POINTER;
    };
    let path = path.map(std::path::PathBuf::from);
    on_detail(handle, "picture", |view| {
        view.picture(key, path, cached != 0)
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

fn parse_detail(json: &str) -> Option<DetailPage> {
    let value: Value = serde_json::from_str(json).ok()?;
    let badges = match value.get("badge_style") {
        None | Some(Value::Null) => None,
        Some(style) => Some(parse_style(style)?),
    };
    let hero = parse_hero(value.get("hero")?)?;
    let list = |key: &str| -> Option<Vec<Value>> {
        match value.get(key) {
            None | Some(Value::Null) => Some(Vec::new()),
            Some(list) => list.as_array().cloned(),
        }
    };
    let actions = list("actions")?
        .iter()
        .map(|action| {
            let on = action.get("on").and_then(Value::as_bool).unwrap_or(false);
            Some(ActionItem {
                kind: match action.get("kind")?.as_str()? {
                    "play" => ActionKind::Play,
                    "restart" => ActionKind::Restart,
                    "trailer" => ActionKind::Trailer,
                    "watchlist" => ActionKind::Watchlist { on },
                    "more" => ActionKind::More,
                    // Request Detail (ABI 44; ui-pages B.2 item 11).
                    "request" => ActionKind::Request,
                    "requesting" => ActionKind::Requesting,
                    "request-again" => ActionKind::RequestAgain,
                    "open" => ActionKind::OpenInLibrary,
                    "status" => ActionKind::Status {
                        icon: match action.get("icon").and_then(Value::as_str) {
                            Some("download") => Icon::Download,
                            Some("info") => Icon::Info,
                            _ => Icon::Clock,
                        },
                    },
                    "cancel" => ActionKind::Cancel,
                    "follow" => ActionKind::Follow { on },
                    _ => return None,
                },
                label: action.get("label")?.as_str()?.to_owned(),
                detail: action
                    .get("detail")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
                progress: action
                    .get("progress")
                    .and_then(Value::as_f64)
                    .map(|p| p as f32),
            })
        })
        .collect::<Option<Vec<_>>>()?;
    let sections = list("sections")?
        .iter()
        .map(|section| {
            let shape = match section.get("shape").and_then(Value::as_str) {
                Some("poster") | None => SectionShape::Poster,
                Some("wide") => SectionShape::Wide,
                Some("cast") => SectionShape::Cast,
                Some("facts") => SectionShape::Facts,
                Some(_) => return None,
            };
            let facts = section
                .get("facts")
                .and_then(Value::as_array)
                .map(|facts| {
                    facts
                        .iter()
                        .map(|fact| {
                            Some((
                                fact.get("label")?.as_str()?.to_owned(),
                                fact.get("value")?.as_str()?.to_owned(),
                            ))
                        })
                        .collect::<Option<Vec<_>>>()
                })
                .unwrap_or(Some(Vec::new()))?;
            let cards = section
                .get("cards")
                .and_then(Value::as_array)
                .map_or(&[][..], Vec::as_slice)
                .iter()
                .map(|card| {
                    let item = parse_item(card)?;
                    Some(SectionCard {
                        id: item.id,
                        name: item.name,
                        face: item.face,
                        picture: item.picture,
                        role: card
                            .get("role")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_owned(),
                        season: card
                            .get("season")
                            .and_then(Value::as_u64)
                            .map(|s| s as usize),
                        title_art: card.get("title_art").and_then(|art| {
                            Some(TitleArtKeys {
                                logo: art.get("logo")?.as_str()?.to_owned(),
                                background: art
                                    .get("background")
                                    .and_then(Value::as_str)
                                    .map(str::to_owned),
                            })
                        }),
                    })
                })
                .collect::<Option<Vec<_>>>()?;
            Some(DetailSection {
                title: section.get("title")?.as_str()?.to_owned(),
                count: section
                    .get("count")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
                shape,
                cards,
                facts,
                tabs: section
                    .get("tabs")
                    .and_then(Value::as_array)
                    .map(|tabs| {
                        tabs.iter()
                            .map(|tab| {
                                Some(SeasonTab {
                                    name: tab.get("name")?.as_str()?.to_owned(),
                                    count: tab
                                        .get("count")
                                        .and_then(Value::as_str)
                                        .unwrap_or_default()
                                        .to_owned(),
                                    watched: tab
                                        .get("watched")
                                        .and_then(Value::as_f64)
                                        .unwrap_or(0.0)
                                        as f32,
                                })
                            })
                            .collect::<Option<Vec<_>>>()
                    })
                    .unwrap_or(Some(Vec::new()))?,
                selected: section.get("selected").and_then(Value::as_u64).unwrap_or(0) as usize,
                remember: section
                    .get("remember")
                    .and_then(Value::as_u64)
                    .map(|c| c as usize),
                skeletons: (
                    section
                        .get("skeletons_before")
                        .and_then(Value::as_u64)
                        .unwrap_or(0) as usize,
                    section
                        .get("skeletons_after")
                        .and_then(Value::as_u64)
                        .unwrap_or(0) as usize,
                ),
                remember_slot: section
                    .get("remember_slot")
                    .and_then(Value::as_u64)
                    .map(|c| c as usize),
            })
        })
        .collect::<Option<Vec<_>>>()?;
    Some(DetailPage {
        hero,
        actions,
        sections,
        badges,
    })
}

fn parse_landing_rows(json: &str) -> Option<(Vec<LandingRow>, Option<BadgeStyle>)> {
    let value: Value = serde_json::from_str(json).ok()?;
    let style = match value.get("badge_style") {
        None | Some(Value::Null) => None,
        Some(style) => Some(parse_style(style)?),
    };
    let rows = value
        .get("rows")?
        .as_array()?
        .iter()
        .map(|row| {
            let cards = row
                .get("cards")?
                .as_array()?
                .iter()
                .map(parse_landing_card)
                .collect::<Option<Vec<_>>>()?;
            Some(LandingRow {
                column: row.get("column").and_then(Value::as_u64).unwrap_or(0) as usize,
                slot: row.get("slot").and_then(Value::as_u64).unwrap_or(0) as usize,
                title: row.get("title")?.as_str()?.to_owned(),
                shape: match row.get("shape").and_then(Value::as_str) {
                    Some("wide") => LandingShape::Wide,
                    Some("poster") | None => LandingShape::Poster,
                    Some(_) => return None,
                },
                cards,
                badges: match row.get("badge_style") {
                    None | Some(Value::Null) => None,
                    Some(style) => Some(parse_style(style)?),
                },
            })
        })
        .collect::<Option<Vec<_>>>()?;
    Some((rows, style))
}

fn parse_landing_card(card: &Value) -> Option<LandingCard> {
    let item = parse_item(card)?;
    let hero = card.get("hero").unwrap_or(&Value::Null);
    Some(LandingCard {
        id: item.id,
        name: item.name,
        face: item.face,
        picture: item.picture,
        explore: card
            .get("explore")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        hero: parse_hero(hero)?,
    })
}

/// A hero: `{"title", "subtitle", "logo", "backdrop", "metadata", "ratings", "synopsis", "details", "credit", "alert"}`
/// (`alert` since ABI 44).
fn parse_hero(hero: &Value) -> Option<Hero> {
    let string = |key: &str| hero.get(key).and_then(Value::as_str).map(str::to_owned);
    Some(Hero {
        title: string("title").unwrap_or_default(),
        subtitle: string("subtitle").unwrap_or_default(),
        logo: string("logo"),
        backdrop: string("backdrop"),
        metadata: parse_texts(hero.get("metadata")).unwrap_or_default(),
        ratings: parse_ratings(hero.get("ratings"))?,
        synopsis: string("synopsis").unwrap_or_default(),
        details: string("details").unwrap_or_default(),
        credit: string("credit").unwrap_or_default(),
        alert: string("alert").unwrap_or_default(),
    })
}

fn parse_texts(value: Option<&Value>) -> Option<Vec<String>> {
    value?
        .as_array()?
        .iter()
        .map(|text| text.as_str().map(str::to_owned))
        .collect()
}

/// A hero's score boxes; none when absent, `None` when malformed.
fn parse_ratings(value: Option<&Value>) -> Option<Vec<Rating>> {
    let Some(value) = value.filter(|v| !v.is_null()) else {
        return Some(Vec::new());
    };
    value
        .as_array()?
        .iter()
        .map(|rating| {
            let colour = |key: &str| {
                rating
                    .get(key)
                    .and_then(Value::as_u64)
                    .and_then(|c| u32::try_from(c).ok())
            };
            Some(Rating {
                text: rating.get("text")?.as_str()?.to_owned(),
                sample: rating
                    .get("sample")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
                fill: colour("fill")?,
                ink: colour("ink")?,
                ink_to: colour("ink_to").or_else(|| colour("ink"))?,
                outline: colour("outline").unwrap_or(0),
            })
        })
        .collect()
}

fn parse_header(json: &str) -> Option<Header> {
    let value: Value = serde_json::from_str(json).ok()?;
    let string =
        |value: &Value, key: &str| value.get(key).and_then(Value::as_str).map(str::to_owned);
    let controls = match value.get("controls") {
        None | Some(Value::Null) => Vec::new(),
        Some(controls) => controls
            .as_array()?
            .iter()
            .map(|control| {
                let label = string(control, "label")?;
                Some(Control {
                    name: string(control, "name").unwrap_or_else(|| label.clone()),
                    label,
                    detail: string(control, "detail"),
                    glyph: match control.get("glyph").and_then(Value::as_str) {
                        Some("sort") => Some(Glyph::Sort),
                        Some("filter") => Some(Glyph::Filter),
                        Some("clear") => Some(Glyph::Clear),
                        None => None,
                        Some(_) => return None,
                    },
                    badge: string(control, "badge"),
                    active: control
                        .get("active")
                        .and_then(Value::as_bool)
                        .unwrap_or(false),
                })
            })
            .collect::<Option<Vec<_>>>()?,
    };
    let letters = match value.get("letters") {
        None | Some(Value::Null) => None,
        Some(letters) => Some(Letters {
            jump: letters
                .get("jump")
                .and_then(Value::as_u64)
                .and_then(|n| usize::try_from(n).ok()),
            chosen: letters
                .get("chosen")
                .and_then(Value::as_u64)
                .and_then(|n| usize::try_from(n).ok())
                .unwrap_or(0),
        }),
    };
    Some(Header {
        count: string(&value, "count"),
        caption: string(&value, "caption"),
        controls,
        letters,
        field: value
            .get("field")
            .and_then(Value::as_f64)
            .map(|field| field as f32),
    })
}

/// What `bale_ui_grid_set_items`'s JSON holds: the items, the badge style and the shelves' names.
type Items = (Vec<Item>, Option<BadgeStyle>, Vec<Option<String>>);

fn parse_items(json: &str) -> Option<Items> {
    let value: Value = serde_json::from_str(json).ok()?;
    let style = match value.get("badge_style") {
        None | Some(Value::Null) => None,
        Some(style) => Some(parse_style(style)?),
    };
    let items = value
        .get("items")?
        .as_array()?
        .iter()
        .map(parse_item)
        .collect::<Option<Vec<_>>>()?;
    let sections = match value.get("sections") {
        None | Some(Value::Null) => Vec::new(),
        Some(sections) => sections
            .as_array()?
            .iter()
            .map(|name| name.as_str().map(str::to_owned))
            .collect(),
    };
    Some((items, style, sections))
}

fn parse_style(style: &Value) -> Option<BadgeStyle> {
    let number = |key: &str| style.get(key).and_then(Value::as_f64).map(|n| n as f32);
    let flag = |key: &str| style.get(key).and_then(Value::as_bool).unwrap_or(false);
    Some(BadgeStyle {
        band: flag("band"),
        flush_edges: flag("flush_edges"),
        font_size: number("font_size")?,
        weight: u16::try_from(style.get("weight")?.as_u64()?).ok()?,
        tracking: number("tracking").unwrap_or(0.0),
        height: number("height")?,
        pad_x: number("pad_x")?,
        pad_y: number("pad_y")?,
        border: number("border").unwrap_or(0.0),
        radius: number("radius")?,
        gap: number("gap")?,
        inset: number("inset")?,
        status_reserve: number("status_reserve").unwrap_or(0.0),
        scale: number("scale")?,
    })
}

fn parse_item(item: &Value) -> Option<Item> {
    let string = |key: &str| item.get(key).and_then(Value::as_str).map(str::to_owned);
    let badges = match item.get("badges") {
        None | Some(Value::Null) => Vec::new(),
        Some(badges) => badges
            .as_array()?
            .iter()
            .map(parse_badge)
            .collect::<Option<Vec<_>>>()?,
    };
    let title = string("title")?;
    Some(Item {
        id: string("id")?,
        name: string("name").unwrap_or_else(|| title.clone()),
        picture: string("picture"),
        section: item
            .get("section")
            .and_then(Value::as_u64)
            .and_then(|n| usize::try_from(n).ok())
            .unwrap_or(0),
        face: Face {
            title,
            progress: item
                .get("progress")
                .and_then(Value::as_f64)
                .map(|p| p as f32),
            watched: item
                .get("watched")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            episodes_left: item
                .get("episodes_left")
                .and_then(Value::as_u64)
                .and_then(|n| u32::try_from(n).ok()),
            badges,
        },
    })
}

fn parse_badge(badge: &Value) -> Option<Badge> {
    let colour = |key: &str| {
        badge
            .get(key)
            .and_then(Value::as_u64)
            .and_then(|c| u32::try_from(c).ok())
    };
    Some(Badge {
        position: match badge.get("position")?.as_str()? {
            "top_left" => BadgePosition::TopLeft,
            "bottom_left" => BadgePosition::BottomLeft,
            "bottom_right" => BadgePosition::BottomRight,
            "left_edge" => BadgePosition::LeftEdge,
            "right_edge" => BadgePosition::RightEdge,
            _ => return None,
        },
        text: badge.get("text")?.as_str()?.to_owned(),
        fill: colour("fill").unwrap_or(0),
        ink: colour("ink").unwrap_or(u32::MAX),
        edge: colour("edge").unwrap_or(0),
    })
}

/// Measurements as UTF-8 JSON, of the page if `handle` is an open one's. Give the text back to `bale_ui_free`.
///
/// # Safety
/// `text` and `length` are writable.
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
            Kind::Home => return E_NOTIMPL,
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
            Kind::Player => player::with("trueline", |view| {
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
            Kind::Requests => requests::with("trueline", |view| {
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

/// Frees `bale_ui_stats`'s and `bale_ui_trueline`'s text. From any thread.
///
/// # Safety
/// `text` and `length` are what one `bale_ui_stats` call wrote, not freed yet, or `text` is null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_free(text: *mut u8, length: usize) {
    if !text.is_null() {
        // SAFETY: the box `bale_ui_stats` gave away, which had `length` bytes.
        drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(text, length)) });
    }
}

/// Closes the page. A second call, or a stale handle, does nothing.
#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_close(handle: u64, transition: i32) -> i32 {
    guard("close", || {
        if STATE.with_borrow_mut(|state| {
            let Some(open) = state.open.as_mut().filter(|o| o.handle == handle) else {
                return false;
            };
            // Closing the only live controller must not erase the outgoing slot while the
            // incoming one is hidden for artwork preparation. XAML drops its container on Unloaded.
            open.leave_visual =
                transition != 0 && matches!(open.kind, Kind::Grid | Kind::Landing | Kind::Detail);
            true
        }) {
            close();
        }
        OK
    })
}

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
            "log": lines[lines.len().saturating_sub(128)..],
        })
    })
}

fn page_stats(open: &Open) -> Option<Value> {
    let since = |ms: Option<f64>| ms.map(|ms| ms - open.asked);
    let mut keys = open.key_ms.clone();
    keys.sort_by(f32::total_cmp);
    let keys = json!({
        "count": keys.len(),
        "p50": keys.get(keys.len() / 2),
        "max": keys.last(),
    });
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
        let (menu, options, at, name, visible, still_loaded, memory, gpu) =
            player::with("stats", |view| {
                Ok((
                view.menu_open(),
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
            "menu_open": menu,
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
    if open.kind == Kind::Requests {
        let (focus, name, stats, background, memory, gpu) = requests::with("stats", |view| {
            Ok((
                view.focused(),
                view.focus_name(),
                view.stats(),
                view.background_loaded(),
                view.memory(),
                view.gpu_memory()?,
            ))
        })?;
        return Some(json!({
            "kind": "requests",
            "background_art_loaded": background.0,
            "background_tint_loaded": background.1,
            "focus_row": focus.map(|f| f.0),
            "focus_card": focus.map(|f| f.1),
            "focus_name": name,
            "state": stats.0,
            "rows": stats.1,
            "cards_made": stats.2,
            "pictures_shown": stats.3,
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

/// Opens Settings (ui-pages.md B.2 item 8) in `container`, under the host's top bar. `events(kind, first, second,
/// text, text_length)` is called on the UI thread, never inside a call to the DLL: 1 a row was chosen (category, row),
/// 2 focus on a category (index, -1, its label), 3 focus on a row (category, row, its name). It shows nothing until
/// `bale_ui_settings_set` (ABI 12).
///
/// # Safety
/// As `bale_ui_open`; `events` stays callable until the page is closed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_settings_open(
    compositor: *mut c_void,
    container: *mut c_void,
    width: f32,
    height: f32,
    scale: f32,
    assets: *const u8,
    assets_length: usize,
    events: Option<Events>,
    handle: *mut u64,
) -> i32 {
    let Some(events) = events else {
        return E_POINTER;
    };
    // SAFETY: the caller's promises, passed on.
    unsafe {
        open_page(
            (compositor, container),
            (width, height, scale),
            (assets, assets_length),
            handle,
            |host| {
                let handle = host.handle;
                let sink =
                    Arc::new(move |event: SettingsEvent| deliver_settings(handle, events, event));
                let view = SettingsView::new(
                    &host.compositor,
                    &host.root,
                    host.size,
                    &host.assets.join("Fonts"),
                    UiThread::current()?,
                    sink,
                )?;
                settings::install(view);
                Ok(Kind::Settings)
            },
        )
    }
}

/// Gives a Settings `event` to the host, if `handle`'s page is still the open one.
fn deliver_settings(handle: u64, events: Events, event: SettingsEvent) {
    let open = STATE.with_borrow(|state| state.open.as_ref().is_some_and(|o| o.handle == handle));
    if !open {
        return;
    }
    let index = |index: usize| i32::try_from(index).unwrap_or(i32::MAX);
    let (kind, first, second, text) = match event {
        SettingsEvent::Select { category, row } => (1, index(category), index(row), String::new()),
        SettingsEvent::SelectCategory { category } => (1, index(category), -1, String::new()),
        SettingsEvent::CategoryFocus { index: at, name } => (2, index(at), -1, name),
        SettingsEvent::RowFocus {
            category,
            row,
            name,
        } => (3, index(category), index(row), name),
        SettingsEvent::Chosen { index: at } => (4, index(at), -1, String::new()),
        SettingsEvent::ChoiceFocus { index: at, name } => (5, index(at), -1, name),
        SettingsEvent::ChoiceClosed => (6, -1, -1, String::new()),
        SettingsEvent::AccentFocus { name } => (7, -1, -1, name),
        SettingsEvent::AccentChosen { index: at } => (8, index(at), -1, String::new()),
        SettingsEvent::AccentCustom { index: at } => (9, index(at), -1, String::new()),
        SettingsEvent::AccentClosed => (10, -1, -1, String::new()),
    };
    events(kind, first, second, text.as_ptr(), text.len());
}

/// Runs `work` on `handle`'s Settings page.
fn on_settings(handle: u64, what: &str, work: impl FnOnce(&mut SettingsView) -> Result<()>) -> i32 {
    page(handle, what, |open| {
        if open.kind != Kind::Settings {
            return E_HANDLE;
        }
        if settings::with(what, work).is_some() {
            OK
        } else {
            E_UNEXPECTED
        }
    })
}

/// Settings' categories and lines as they are now (UTF-8 JSON, the crate's documentation has its shape); focus stays
/// where it was as far as it still exists. The same content again does nothing.
///
/// # Safety
/// `json` points to `json_length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_settings_set(
    handle: u64,
    json: *const u8,
    json_length: usize,
) -> i32 {
    // SAFETY: the caller's promise.
    let Some(json) = (unsafe { text(json, json_length) }) else {
        return E_POINTER;
    };
    let Some(content) = parse_settings(json) else {
        return E_INVALIDARG;
    };
    on_settings(handle, "settings", |view| view.set(content))
}

/// Puts focus on `category`, on its row `row` when that is 0 or more, without a slide.
#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_settings_focus(handle: u64, category: i32, row: i32) -> i32 {
    let Ok(category) = usize::try_from(category) else {
        return E_INVALIDARG;
    };
    let row = usize::try_from(row).ok();
    on_settings(handle, "focus", |view| view.focus(category, row))
}

/// Opens Settings' choice panel (ABI 13) from UTF-8 JSON: `{"title", "hint", "options": [label, ...], "selected": index
/// | null}`. Focus starts on `selected`; events 4 (chosen, closed), 5 (focus) and 6 (Back closed it) follow.
///
/// # Safety
/// `json` points to `json_length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_settings_choice(
    handle: u64,
    json: *const u8,
    json_length: usize,
) -> i32 {
    // SAFETY: the caller's promise.
    let Some(json) = (unsafe { text(json, json_length) }) else {
        return E_POINTER;
    };
    let Some(data) = parse_choice(json) else {
        return E_INVALIDARG;
    };
    on_settings(handle, "choice", |view| view.open_choice(data))
}

/// Closes Settings' choice panel with nothing chosen (the host's Back); S_FALSE when none was open (ABI 13).
#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_settings_choice_close(handle: u64) -> i32 {
    let mut was = false;
    let hr = on_settings(handle, "choice close", |view| {
        was = view.close_choice()?;
        Ok(())
    });
    if hr == OK && !was { S_FALSE } else { hr }
}

/// Opens Settings' accent chooser (ABI 15) from UTF-8 JSON: `{"title", "swatches": [{"paint": "server" | "wheel" |
/// ARGB, "name"}], "selected", "custom": {"title", "hint", "colors": [{"argb", "name"}] (by hue, then shade), "selected":
/// index | null, "focus", "shades"}}`. Events 7 (focus, `text` its name), 8 (a strip swatch chosen), 9 (a custom colour
/// chosen), 10 (Back closed it) follow.
///
/// # Safety
/// `json` points to `json_length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_settings_accent(
    handle: u64,
    json: *const u8,
    json_length: usize,
) -> i32 {
    // SAFETY: the caller's promise.
    let Some(json) = (unsafe { text(json, json_length) }) else {
        return E_POINTER;
    };
    let Some(data) = parse_accent(json) else {
        return E_INVALIDARG;
    };
    on_settings(handle, "accent", |view| view.open_accent(data))
}

/// The host's Back on the accent chooser: closes the custom panel if open, else the chooser (ABI 15); S_FALSE when
/// neither was open.
#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_settings_accent_back(handle: u64) -> i32 {
    let mut was = false;
    let hr = on_settings(handle, "accent back", |view| {
        was = view.accent_back()?;
        Ok(())
    });
    if hr == OK && !was { S_FALSE } else { hr }
}

fn parse_accent(json: &str) -> Option<AccentData> {
    let value: Value = serde_json::from_str(json).ok()?;
    let text = |v: &Value, key: &str| {
        v.get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    let argb = |v: &Value| v.as_u64().and_then(|n| u32::try_from(n).ok());
    let swatches = value
        .get("swatches")?
        .as_array()?
        .iter()
        .map(|s| {
            let paint = match s.get("paint")? {
                Value::String(name) if name == "server" => Paint::Server,
                Value::String(name) if name == "wheel" => Paint::Wheel,
                other => Paint::Color(argb(other)?),
            };
            Some((paint, text(s, "name")))
        })
        .collect::<Option<Vec<_>>>()?;
    let custom = value.get("custom")?;
    let colors = custom
        .get("colors")?
        .as_array()?
        .iter()
        .map(|c| Some((argb(c.get("argb")?)?, text(c, "name"))))
        .collect::<Option<Vec<_>>>()?;
    let samples = |list: Option<&Value>| -> Vec<u32> {
        list.and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .map(|i| i.get("sample").and_then(argb).unwrap_or(0))
                    .collect()
            })
            .unwrap_or_default()
    };
    let index = |v: Option<&Value>| {
        v.and_then(Value::as_u64)
            .and_then(|n| usize::try_from(n).ok())
    };
    let wheel = swatches.iter().any(|(paint, _)| *paint == Paint::Wheel);
    let shades = match custom.get("shades") {
        Some(value) if wheel => index(Some(value))?,
        value => index(value).unwrap_or(1).max(1),
    };
    if !crate::valid_custom_grid(wheel, colors.len(), shades) {
        return None;
    }
    Some(AccentData {
        title: text(&value, "title"),
        selected: index(value.get("selected"))
            .unwrap_or(0)
            .min(swatches.len().saturating_sub(1)),
        swatches,
        custom_title: text(custom, "title"),
        custom_hint: text(custom, "hint"),
        custom_selected: index(custom.get("selected")),
        custom_focus: index(custom.get("focus"))
            .unwrap_or(0)
            .min(colors.len().saturating_sub(1)),
        shades,
        custom: colors,
        samples: samples(value.get("swatches")),
        custom_samples: samples(custom.get("colors")),
    })
}

fn parse_choice(json: &str) -> Option<ChoiceData> {
    let value: Value = serde_json::from_str(json).ok()?;
    let string = |key: &str| {
        value
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    Some(ChoiceData {
        title: string("title"),
        hint: string("hint"),
        options: value
            .get("options")?
            .as_array()?
            .iter()
            .map(|o| o.as_str().unwrap_or_default().to_owned())
            .collect(),
        previews: value
            .get("previews")
            .and_then(Value::as_array)
            .map(|looks| looks.iter().filter_map(parse_look).collect())
            .unwrap_or_default(),
        sample: string("sample"),
        checks: value.get("checks").and_then(Value::as_array).map(|checks| {
            checks
                .iter()
                .filter_map(|index| usize::try_from(index.as_u64()?).ok())
                .collect()
        }),
        selected: value
            .get("selected")
            .and_then(Value::as_u64)
            .and_then(|i| usize::try_from(i).ok()),
    })
}

fn parse_settings(json: &str) -> Option<Content> {
    let value: Value = serde_json::from_str(json).ok()?;
    let string = |v: &Value, key: &str| {
        v.get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    let flag = |v: &Value, key: &str| v.get(key).and_then(Value::as_bool).unwrap_or(false);
    let categories = value
        .get("categories")?
        .as_array()?
        .iter()
        .map(|c| {
            let lines = c
                .get("lines")
                .and_then(Value::as_array)
                .map(|lines| {
                    lines
                        .iter()
                        .filter_map(|l| {
                            Some(match l.get("kind")?.as_str()? {
                                "header" => Line::Header(string(l, "text")),
                                "row" => Line::Row(SettingsRow {
                                    label: string(l, "label"),
                                    value: string(l, "value"),
                                    chevron: flag(l, "chevron"),
                                    destructive: flag(l, "destructive"),
                                    locked: flag(l, "locked"),
                                    description: string(l, "description"),
                                    account: l.get("account").map(|a| SettingsAccount {
                                        initial: a
                                            .get("initial")
                                            .and_then(Value::as_str)
                                            .map(str::to_owned),
                                        current: flag(a, "current"),
                                    }),
                                }),
                                "result" => Line::Result(string(l, "text")),
                                "sample" => Line::Sample(
                                    string(l, "text"),
                                    l.get("look").and_then(parse_look),
                                ),
                                _ => return None,
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            Category {
                label: string(c, "label"),
                plus: flag(c, "plus"),
                lines,
            }
        })
        .collect();
    Some(Content {
        title: string(&value, "title"),
        single: flag(&value, "single"),
        accounts: flag(&value, "accounts"),
        categories,
    })
}

#[cfg(test)]
mod settings_tests {
    use super::*;

    #[test]
    fn settings_json_reads_change_account() {
        let content = parse_settings(
            r#"{"title":"Change account","accounts":true,"categories":[{"label":"Home","lines":[
                {"kind":"row","label":"ana","value":"2 profiles","account":{"initial":"A","current":true}},
                {"kind":"row","label":"Add an account","account":{"initial":null}}]},
                {"label":"Add a server","plus":true,"lines":[]}]}"#,
        )
        .unwrap();
        assert!(content.accounts && content.categories[1].plus);
        let Line::Row(first) = &content.categories[0].lines[0] else {
            panic!()
        };
        assert_eq!(
            first.account,
            Some(SettingsAccount {
                initial: Some("A".into()),
                current: true
            })
        );
        let Line::Row(add) = &content.categories[0].lines[1] else {
            panic!()
        };
        assert_eq!(
            add.account,
            Some(SettingsAccount {
                initial: None,
                current: false
            })
        );
    }

    #[test]
    fn settings_json_reads_one_column() {
        let content = parse_settings(
            r#"{"title":"Accounts","single":true,"categories":[{"label":"Accounts","lines":[]}]}"#,
        )
        .unwrap();
        assert!(content.single);
        assert!(
            !parse_settings(r#"{"title":"S","categories":[]}"#)
                .unwrap()
                .single
        );
    }

    #[test]
    fn accent_parser_rejects_missing_wheel_cells() {
        for colors in [
            "[]",
            r#"[{"argb":1}]"#,
            r#"[{"argb":1},{"argb":2},{"argb":3}]"#,
        ] {
            let json = format!(
                r#"{{"swatches":[{{"paint":"wheel"}}],"custom":{{"shades":2,"colors":{colors}}}}}"#
            );
            assert!(parse_accent(&json).is_none());
        }
        assert!(
            parse_accent(r#"{"swatches":[{"paint":"server"}],"custom":{"colors":[]}}"#).is_some()
        );
    }

    #[test]
    fn settings_json_reads_every_line_and_skips_unknown_ones() {
        let content = parse_settings(
            r#"{"title":"Settings","categories":[{"label":"Playback","lines":[
                {"kind":"header","text":"Quality"},
                {"kind":"row","label":"Max","value":"Auto","chevron":true,"description":"d"},
                {"kind":"result","text":"r"},{"kind":"sample","text":"Sample"},{"kind":"new"}]}]}"#,
        )
        .unwrap();
        assert_eq!(content.title, "Settings");
        let lines = &content.categories[0].lines;
        assert_eq!(lines.len(), 4);
        assert_eq!(
            lines[1],
            Line::Row(SettingsRow {
                label: "Max".into(),
                value: "Auto".into(),
                chevron: true,
                description: "d".into(),
                ..Default::default()
            })
        );
        assert!(parse_settings("{}").is_none());
        let choice =
            parse_choice(r#"{"title":"T","hint":"H","options":["a","b"],"selected":1}"#).unwrap();
        assert_eq!(choice.options, ["a", "b"]);
        assert_eq!(choice.selected, Some(1));
        assert_eq!(
            parse_choice(r#"{"options":[],"selected":null}"#)
                .unwrap()
                .selected,
            None
        );
        let look = r#"{"font":"Arial","size":15.14,"color":4294967295,"outline":4278190080,"fill":null,"position":"lower_third"}"#;
        let choice = parse_choice(&format!(
            r#"{{"options":["a"],"sample":"Sample","previews":[{look}]}}"#
        ))
        .unwrap();
        assert_eq!(choice.sample, "Sample");
        assert_eq!(choice.previews[0].font, "Arial");
        assert_eq!(choice.previews[0].outline, Some(0xFF00_0000));
        assert_eq!(choice.previews[0].fill, None);
        assert_eq!(
            choice.previews[0].position,
            ui::settings::Position::LowerThird
        );
        let page = parse_settings(&format!(r#"{{"categories":[{{"label":"S","lines":[{{"kind":"sample","text":"Sample","look":{look}}}]}}]}}"#)).unwrap();
        assert!(matches!(&page.categories[0].lines[0], Line::Sample(_, Some(l)) if l.size > 15.0));
        let accent = parse_accent(
            r##"{"title":"Accent colour","swatches":[{"paint":"server","name":"Server"},{"paint":4283383525,"name":"#4F46E5"},{"paint":"wheel","name":"Custom"}],"selected":1,
                "custom":{"title":"Custom accent","hint":"h","colors":[{"argb":4294407538,"name":"#F87171"},{"argb":1},{"argb":2}],"selected":null,"focus":0,"shades":3}}"##,
        )
        .unwrap();
        assert_eq!(accent.swatches[0].0, Paint::Server);
        assert_eq!(accent.swatches[1].0, Paint::Color(0xFF4F_46E5));
        assert_eq!(accent.swatches[2].0, Paint::Wheel);
        assert_eq!(accent.selected, 1);
        assert_eq!(accent.custom[0].1, "#F87171");
        assert_eq!(accent.custom_selected, None);
        assert_eq!(accent.shades, 3);
        assert!(
            parse_accent(r#"{"swatches":[{"paint":"pink","name":""}],"custom":{"colors":[]}}"#)
                .is_none()
        );
    }
}

/// Opens Who's watching (ui-pages.md B.2 item 10; ABI 16) in `container`. It shows nothing until
/// `bale_ui_profiles_set`. `events(kind, first, second, text, length)` on the UI thread: 1 chosen (`first` a tile or -1,
/// `second` a button or -1); 2 the pictures wanted (`text` a JSON array of keys; answer each with
/// `bale_ui_profiles_picture`); 3 focus (`first` a tile or -1, `second` a button or -1, `text` its name).
///
/// # Safety
/// As `bale_ui_open`; `events` stays callable until the page is closed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_profiles_open(
    compositor: *mut c_void,
    container: *mut c_void,
    width: f32,
    height: f32,
    scale: f32,
    assets: *const u8,
    assets_length: usize,
    events: Option<Events>,
    handle: *mut u64,
) -> i32 {
    let Some(events) = events else {
        return E_POINTER;
    };
    // SAFETY: the caller's promises, passed on.
    unsafe {
        open_page(
            (compositor, container),
            (width, height, scale),
            (assets, assets_length),
            handle,
            |host| {
                let handle = host.handle;
                let sink =
                    Arc::new(move |event: ProfilesEvent| deliver_profiles(handle, events, event));
                let view = ProfilesView::new(
                    &host.compositor,
                    &host.root,
                    host.size,
                    &host.assets.join("Fonts"),
                    UiThread::current()?,
                    sink,
                )?;
                profiles::install(view);
                Ok(Kind::Profiles)
            },
        )
    }
}

fn deliver_profiles(handle: u64, events: Events, event: ProfilesEvent) {
    let open = STATE.with_borrow(|state| state.open.as_ref().is_some_and(|o| o.handle == handle));
    if !open {
        return;
    }
    let place = |at: ProfilesAt| match at {
        ProfilesAt::Tile(i) => (i32::try_from(i).unwrap_or(i32::MAX), -1),
        ProfilesAt::Button(j) => (-1, i32::try_from(j).unwrap_or(i32::MAX)),
    };
    let (kind, (first, second), text) = match event {
        ProfilesEvent::Chosen(at) => (1, place(at), String::new()),
        ProfilesEvent::Want(keys) => (2, (-1, -1), keys),
        ProfilesEvent::Focus(at, name) => (3, place(at), name),
    };
    events(kind, first, second, text.as_ptr(), text.len());
}

fn on_profiles(handle: u64, what: &str, work: impl FnOnce(&mut ProfilesView) -> Result<()>) -> i32 {
    page(handle, what, |open| {
        if open.kind != Kind::Profiles {
            return E_HANDLE;
        }
        if profiles::with(what, work).is_some() {
            OK
        } else {
            E_UNEXPECTED
        }
    })
}

/// Who's watching as it is now (UTF-8 JSON; the crate's documentation has its shape).
///
/// # Safety
/// `json` points to `json_length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_profiles_set(
    handle: u64,
    json: *const u8,
    json_length: usize,
) -> i32 {
    // SAFETY: the caller's promise.
    let Some(json) = (unsafe { text(json, json_length) }) else {
        return E_POINTER;
    };
    let Some(content) = parse_profiles(json) else {
        return E_INVALIDARG;
    };
    on_profiles(handle, "profiles", |view| view.set(content))
}

/// The picture of `key` is the file at `path`; a null `path` says it could not be had.
///
/// # Safety
/// `key` and `path` point to their lengths' bytes; `path` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_profiles_picture(
    handle: u64,
    key: *const u8,
    key_length: usize,
    path: *const u8,
    path_length: usize,
) -> i32 {
    // SAFETY: the caller's promise.
    let (key, path) = unsafe { (text(key, key_length), text(path, path_length)) };
    let Some(key) = key else {
        return E_POINTER;
    };
    let path = path.map(std::path::PathBuf::from);
    on_profiles(handle, "picture", |view| view.picture(key, path))
}

/// Puts focus on button `button` (0 or more) with tile `tile` as the picture Up returns to, else on tile `tile`.
#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_profiles_focus(handle: u64, tile: i32, button: i32) -> i32 {
    match (usize::try_from(tile), usize::try_from(button)) {
        (tile, Ok(j)) => on_profiles(handle, "focus", |view| {
            view.focus_button(j, tile.unwrap_or(usize::MAX))
        }),
        (Ok(i), _) => on_profiles(handle, "focus", |view| view.focus(ProfilesAt::Tile(i))),
        _ => E_INVALIDARG,
    }
}

fn parse_profiles(json: &str) -> Option<ProfilesContent> {
    let value: Value = serde_json::from_str(json).ok()?;
    let string = |v: &Value, key: &str| {
        v.get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    let key = |v: &Value, key: &str| v.get(key).and_then(Value::as_str).map(str::to_owned);
    let flag = |v: &Value, key: &str| v.get(key).and_then(Value::as_bool).unwrap_or(false);
    let tiles = value
        .get("tiles")?
        .as_array()?
        .iter()
        .map(|t| ProfileTile {
            name: string(t, "name"),
            initial: string(t, "initial"),
            fill: key(t, "fill"),
            picture: key(t, "picture"),
            locked: flag(t, "locked"),
            add: flag(t, "add"),
            badge: flag(t, "badge"),
            spoken: string(t, "spoken"),
        })
        .collect();
    let buttons = value
        .get("buttons")?
        .as_array()?
        .iter()
        .map(|b| ProfileButton {
            label: string(b, "label"),
            icon: match b.get("icon").and_then(Value::as_str) {
                Some("pencil") => Some(Icon::Pencil),
                Some("arrow-left-right") => Some(Icon::ArrowLeftRight),
                Some("log-out") => Some(Icon::LogOut),
                Some("check") => Some(Icon::Check),
                _ => None,
            },
        })
        .collect();
    Some(ProfilesContent {
        title: string(&value, "title"),
        subtitle: string(&value, "subtitle"),
        subtitle_secondary: flag(&value, "subtitle_secondary"),
        error: string(&value, "error"),
        tiles,
        buttons,
    })
}

#[cfg(test)]
mod profiles_tests {
    use super::*;

    #[test]
    fn profiles_json_reads_tiles_and_buttons() {
        let content = parse_profiles(
            r#"{"title":"Who's watching?","subtitle":"Signed in as a","tiles":[
                {"name":"Bale Test","initial":"B","fill":"fill:1","picture":"https://x/a.svg","locked":true},
                {"name":"Add profile","add":true}],
                "buttons":[{"label":"Manage profiles","icon":"pencil"},{"label":"Sign out","icon":"log-out"}]}"#,
        )
        .unwrap();
        assert_eq!(content.tiles.len(), 2);
        assert!(content.tiles[0].locked && content.tiles[1].add);
        assert_eq!(content.tiles[0].fill.as_deref(), Some("fill:1"));
        assert_eq!(content.buttons[1].icon, Some(Icon::LogOut));
        assert!(!content.subtitle_secondary);
        assert!(parse_profiles("{}").is_none());
    }
}

/// Opens the sign-in pages (ui-pages.md B.2 item 9; ABI 17) in `container`. It shows nothing until
/// `bale_ui_signin_set`. `events(kind, first, second, text, length)` on the UI thread: 1 chosen (`first` the item,
/// `second` the control in a button row, else 0); 3 focus (the same, `text` its name); 4 a field's place (`first` the
/// item, `text` a JSON array `[x, y, width, height]` in the host's units). 5 the side card's picture place (`text` as 4); the
/// side control ("Change picture") is item `items.length`.
///
/// # Safety
/// As `bale_ui_open`; `events` stays callable until the page is closed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_signin_open(
    compositor: *mut c_void,
    container: *mut c_void,
    width: f32,
    height: f32,
    scale: f32,
    assets: *const u8,
    assets_length: usize,
    events: Option<Events>,
    handle: *mut u64,
) -> i32 {
    let Some(events) = events else {
        return E_POINTER;
    };
    // SAFETY: the caller's promises, passed on.
    unsafe {
        open_page(
            (compositor, container),
            (width, height, scale),
            (assets, assets_length),
            handle,
            |host| {
                let handle = host.handle;
                let sink =
                    Arc::new(move |event: SignInEvent| deliver_signin(handle, events, event));
                let view = SignInView::new(
                    &host.compositor,
                    &host.root,
                    host.size,
                    &host.assets.join("Fonts"),
                    UiThread::current()?,
                    sink,
                )?;
                signin::install(view);
                Ok(Kind::SignIn)
            },
        )
    }
}

fn deliver_signin(handle: u64, events: Events, event: SignInEvent) {
    let open = STATE.with_borrow(|state| state.open.as_ref().is_some_and(|o| o.handle == handle));
    if !open {
        return;
    }
    let int = |n: usize| i32::try_from(n).unwrap_or(i32::MAX);
    let (kind, first, second, text) = match event {
        SignInEvent::Chosen(item, index) => (1, int(item), int(index), String::new()),
        SignInEvent::Focus(item, index, name) => (3, int(item), int(index), name),
        SignInEvent::Field(item, r) => (
            4,
            int(item),
            0,
            format!("[{},{},{},{}]", r[0], r[1], r[2], r[3]),
        ),
        SignInEvent::ChoiceChosen(index) => (6, int(index), 0, String::new()),
        SignInEvent::ChoiceFocus(index, name) => (7, int(index), 0, name),
        SignInEvent::Picture(r) => (5, -1, 0, format!("[{},{},{},{}]", r[0], r[1], r[2], r[3])),
    };
    events(kind, first, second, text.as_ptr(), text.len());
}

/// Opens or updates the profile editor's choice panel. A null overlay updates the checklist's marks.
/// # Safety
/// The overlay, when non-null, is a live Composition ContainerVisual. JSON points to `json_length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_signin_choice(
    handle: u64,
    overlay: *mut c_void,
    json: *const u8,
    json_length: usize,
) -> i32 {
    // SAFETY: the caller's promise.
    let Some(json) = (unsafe { text(json, json_length) }) else {
        return E_POINTER;
    };
    let Some(data) = parse_choice(json) else {
        return E_INVALIDARG;
    };
    // SAFETY: a non-null overlay is an inspectable borrowed for the call.
    let overlay = unsafe { IInspectable::from_raw_borrowed(&overlay) };
    on_signin(handle, "choice", |view| match overlay {
        Some(overlay) => view.open_choice(data, overlay.cast()?),
        None => view.update_choice(data.checks),
    })
}

/// Closes the profile editor's choice panel.
#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_signin_choice_close(handle: u64) -> i32 {
    on_signin(handle, "choice close", SignInView::close_choice)
}

fn on_signin(handle: u64, what: &str, work: impl FnOnce(&mut SignInView) -> Result<()>) -> i32 {
    page(handle, what, |open| {
        if open.kind != Kind::SignIn {
            return E_HANDLE;
        }
        if signin::with(what, work).is_some() {
            OK
        } else {
            E_UNEXPECTED
        }
    })
}

/// The sign-in page as it is now (UTF-8 JSON; `parse_signin` reads it).
///
/// # Safety
/// `json` points to `json_length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_signin_set(
    handle: u64,
    json: *const u8,
    json_length: usize,
) -> i32 {
    // SAFETY: the caller's promise.
    let Some(json) = (unsafe { text(json, json_length) }) else {
        return E_POINTER;
    };
    let Some(content) = parse_signin(json) else {
        return E_INVALIDARG;
    };
    on_signin(handle, "signin", |view| view.set(content))
}

/// Puts focus on item `item`'s control `index`.
#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_signin_focus(handle: u64, item: i32, index: i32) -> i32 {
    let (Ok(item), Ok(index)) = (usize::try_from(item), usize::try_from(index)) else {
        return E_INVALIDARG;
    };
    on_signin(handle, "focus", |view| view.focus(item, index))
}

/// `{"items":[{"kind":"title|text|field|buttons|header|row", "gap":"s|m|l", ...}], "card":{"title","text"}}`.
fn parse_signin(json: &str) -> Option<SignInContent> {
    let value: Value = serde_json::from_str(json).ok()?;
    let string = |v: &Value, key: &str| {
        v.get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    let mut items = Vec::new();
    for v in value.get("items")?.as_array()? {
        let item = match v.get("kind")?.as_str()? {
            "title" => SignInItem::Title(string(v, "text")),
            "text" => SignInItem::Text {
                text: string(v, "text"),
                ink: match v.get("ink").and_then(Value::as_str) {
                    Some("tertiary") => SignInInk::Tertiary,
                    Some("quaternary") => SignInInk::Quaternary,
                    Some("destructive") => SignInInk::Destructive,
                    _ => SignInInk::Secondary,
                },
            },
            "field" => SignInItem::Field {
                name: string(v, "name"),
                width: match v.get("width").and_then(Value::as_str) {
                    Some("password") => SignInWidth::Password,
                    Some("port") => SignInWidth::Port,
                    _ => SignInWidth::Column,
                },
                button: v
                    .get("button")
                    .filter(|b| b.is_object())
                    .map(|b| SignInRound {
                        icon: match b.get("icon").and_then(Value::as_str) {
                            Some("eye-off") => Icon::EyeOff,
                            _ => Icon::Eye,
                        },
                        name: string(b, "name"),
                    }),
            },
            "notice" => SignInItem::Notice {
                text: string(v, "text"),
                alert: string(v, "alert"),
            },
            "buttons" => SignInItem::Buttons(
                v.get("buttons")?
                    .as_array()?
                    .iter()
                    .map(|b| SignInButton {
                        label: string(b, "label"),
                        ready: b.get("ready").and_then(Value::as_bool).unwrap_or(true),
                        destructive: b
                            .get("destructive")
                            .and_then(Value::as_bool)
                            .unwrap_or(false),
                    })
                    .collect(),
            ),
            "header" => SignInItem::Header(string(v, "text")),
            "row" => SignInItem::Row {
                name: string(v, "name"),
                value: string(v, "value"),
                chevron: v.get("chevron").and_then(Value::as_bool).unwrap_or(true),
            },
            _ => return None,
        };
        let gap = match v.get("gap").and_then(Value::as_str) {
            Some("s") => SignInGap::S,
            Some("m") => SignInGap::M,
            Some("l") => SignInGap::L,
            _ => SignInGap::None,
        };
        let entry = v
            .get("entry")
            .and_then(Value::as_u64)
            .and_then(|e| usize::try_from(e).ok());
        items.push(SignInPlaced { item, gap, entry });
    }
    let card = value
        .get("card")
        .filter(|c| c.is_object())
        .map(|c| SignInCard {
            title: string(c, "title"),
            text: string(c, "text"),
        });
    let top = value.get("top").and_then(Value::as_f64).map(|t| t as f32);
    let side = value
        .get("side")
        .filter(|s| s.is_object())
        .map(|s| SignInSide {
            avatar: crate::dialog_json::parse_avatar(s),
            name: string(s, "name"),
            button: string(s, "button"),
            placeholder: s
                .get("placeholder")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        });
    let description = value.get("description").filter(|d| d.is_object()).map(|d| {
        (
            string(d, "text"),
            d.get("error").and_then(Value::as_bool).unwrap_or(false),
        )
    });
    Some(SignInContent {
        items,
        card,
        side,
        description,
        top,
    })
}

#[cfg(test)]
mod signin_tests {
    use super::*;

    #[test]
    fn signin_json_reads_items_and_card() {
        let content = parse_signin(
            r#"{"items":[{"kind":"title","text":"Connect to your server"},
                {"kind":"text","text":"Type","gap":"s"},
                {"kind":"field","name":"Server address","gap":"l"},
                {"kind":"buttons","gap":"l","buttons":[{"label":"Connect","ready":false},{"label":"Advanced"}]},
                {"kind":"header","text":"FOUND NEARBY","gap":"l"},
                {"kind":"row","name":"Home","value":"a:1","gap":"s"}],
                "card":{"title":"Easier with a phone","text":"Open Silo"}}"#,
        )
        .unwrap();
        assert_eq!(content.items.len(), 6);
        assert_eq!(content.items[2].gap, SignInGap::L);
        assert_eq!(
            content.items[3].item,
            SignInItem::Buttons(vec![
                SignInButton {
                    label: "Connect".into(),
                    ready: false,
                    destructive: false
                },
                SignInButton {
                    label: "Advanced".into(),
                    ready: true,
                    destructive: false
                }
            ])
        );
        assert!(content.card.is_some());
        let password = parse_signin(
            r#"{"items":[{"kind":"notice","text":"a.example","alert":"Not encrypted"},
                {"kind":"field","name":"Password","width":"password","entry":0,
                 "button":{"icon":"eye-off","name":"Hide password"}}]}"#,
        )
        .unwrap();
        assert_eq!(password.items[1].entry, Some(0));
        assert!(matches!(
            &password.items[1].item,
            SignInItem::Field {
                button: Some(SignInRound {
                    icon: Icon::EyeOff,
                    ..
                }),
                ..
            }
        ));
        assert!(password.card.is_none());
        assert!(parse_signin(r#"{"items":[{"kind":"what"}]}"#).is_none());
        assert!(parse_signin("{}").is_none());
    }
}

/// Opens Choose a picture (ui-pages.md B.2 item 10; ABI 18) in `container`. It shows nothing until
/// `bale_ui_pictures_set`. `events(kind, first, second, text, length)` on the UI thread: 1 chosen (`first` a pill, Shuffle
/// last, or -1; `second` a picture or -1); 2 the pictures wanted (`text` a JSON array of keys; answer each with
/// `bale_ui_pictures_picture`); 3 focus (as 1, `text` its name).
///
/// # Safety
/// As `bale_ui_open`; `events` stays callable until the page is closed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_pictures_open(
    compositor: *mut c_void,
    container: *mut c_void,
    width: f32,
    height: f32,
    scale: f32,
    assets: *const u8,
    assets_length: usize,
    events: Option<Events>,
    handle: *mut u64,
) -> i32 {
    let Some(events) = events else {
        return E_POINTER;
    };
    // SAFETY: the caller's promises, passed on.
    unsafe {
        open_page(
            (compositor, container),
            (width, height, scale),
            (assets, assets_length),
            handle,
            |host| {
                let handle = host.handle;
                let sink =
                    Arc::new(move |event: PicturesEvent| deliver_pictures(handle, events, event));
                let view = AvatarsView::new(
                    &host.compositor,
                    &host.root,
                    host.size,
                    &host.assets.join("Fonts"),
                    UiThread::current()?,
                    sink,
                )?;
                avatars::install(view);
                Ok(Kind::Pictures)
            },
        )
    }
}

fn pictures_place(at: PicturesAt) -> (i32, i32) {
    let int = |i: usize| i32::try_from(i).unwrap_or(i32::MAX);
    match at {
        PicturesAt::Pill(i) => (int(i), -1),
        PicturesAt::Picture(i) => (-1, int(i)),
    }
}

fn deliver_pictures(handle: u64, events: Events, event: PicturesEvent) {
    let open = STATE.with_borrow(|state| state.open.as_ref().is_some_and(|o| o.handle == handle));
    if !open {
        return;
    }
    let (kind, (first, second), text) = match event {
        PicturesEvent::Chosen(at) => (1, pictures_place(at), String::new()),
        PicturesEvent::Want(keys) => (2, (-1, -1), keys),
        PicturesEvent::Focus(at, name) => (3, pictures_place(at), name),
    };
    events(kind, first, second, text.as_ptr(), text.len());
}

fn on_pictures(handle: u64, what: &str, work: impl FnOnce(&mut AvatarsView) -> Result<()>) -> i32 {
    page(handle, what, |open| {
        if open.kind != Kind::Pictures {
            return E_HANDLE;
        }
        if avatars::with(what, work).is_some() {
            OK
        } else {
            E_UNEXPECTED
        }
    })
}

/// Choose a picture as it is now (UTF-8 JSON; see `parse_pictures`).
///
/// # Safety
/// `json` points to `json_length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_pictures_set(
    handle: u64,
    json: *const u8,
    json_length: usize,
) -> i32 {
    // SAFETY: the caller's promise.
    let Some(json) = (unsafe { text(json, json_length) }) else {
        return E_POINTER;
    };
    let Some(content) = parse_pictures(json) else {
        return E_INVALIDARG;
    };
    on_pictures(handle, "pictures", |view| view.set(content))
}

/// The picture of `key` is the file at `path`; a null `path` says it could not be had.
///
/// # Safety
/// `key` and `path` point to their lengths' bytes; `path` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_pictures_picture(
    handle: u64,
    key: *const u8,
    key_length: usize,
    path: *const u8,
    path_length: usize,
) -> i32 {
    // SAFETY: the caller's promise.
    let (key, path) = unsafe { (text(key, key_length), text(path, path_length)) };
    let Some(key) = key else {
        return E_POINTER;
    };
    let path = path.map(std::path::PathBuf::from);
    on_pictures(handle, "picture", |view| view.picture(key, path))
}

/// Puts focus on picture `picture` (0 or more), else on pill `pill`; `remember` (0 or more) is the picture Down from
/// the pills lands on.
#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_pictures_focus(
    handle: u64,
    pill: i32,
    picture: i32,
    remember: i32,
) -> i32 {
    let remember = usize::try_from(remember).ok();
    let at = match (usize::try_from(pill), usize::try_from(picture)) {
        (_, Ok(i)) => PicturesAt::Picture(i),
        (Ok(i), _) => PicturesAt::Pill(i),
        _ => return E_INVALIDARG,
    };
    on_pictures(handle, "focus", |view| view.focus(at, remember))
}

/// `{"title", "pills": [{"label", "active"}], "shuffle": label or null, "pictures": [{"key", "current", "name"}],
/// "preview": key or null, "name", "placeholder", "mark": ARGB, "mark_ink": ARGB, "places": {"title": [x, y],
/// "pills": [x, y, width], "lefts": [..], "top", "pitch", "size", "preview": [left, width, size], "bottom", "check"}}`,
/// places in epx.
fn parse_pictures(json: &str) -> Option<PicturesContent> {
    let value: Value = serde_json::from_str(json).ok()?;
    let string = |v: &Value, key: &str| v.get(key).and_then(Value::as_str).unwrap_or("").to_owned();
    let flag = |v: &Value, key: &str| v.get(key).and_then(Value::as_bool).unwrap_or(false);
    let number = |v: &Value, key: &str| v.get(key).and_then(Value::as_f64).map(|n| n as f32);
    let numbers = |v: &Value, key: &str| -> Option<Vec<f32>> {
        v.get(key)?
            .as_array()?
            .iter()
            .map(|n| n.as_f64().map(|n| n as f32))
            .collect()
    };
    let argb = |key: &str| {
        value
            .get(key)
            .and_then(Value::as_u64)
            .and_then(|n| u32::try_from(n).ok())
    };
    let pills = value
        .get("pills")?
        .as_array()?
        .iter()
        .map(|p| PicturePill {
            label: string(p, "label"),
            active: flag(p, "active"),
        })
        .collect();
    let pictures = value
        .get("pictures")?
        .as_array()?
        .iter()
        .map(|p| PictureSlot {
            key: string(p, "key"),
            current: flag(p, "current"),
            name: string(p, "name"),
        })
        .collect();
    let p = value.get("places")?;
    let title = numbers(p, "title")?;
    let row = numbers(p, "pills")?;
    let preview = numbers(p, "preview")?;
    let (&[tx, ty], &[px, py, pw], &[vl, vw, vs]) =
        (title.as_slice(), row.as_slice(), preview.as_slice())
    else {
        return None;
    };
    let places = PicturePlaces {
        title: (tx, ty),
        pills: (px, py, pw),
        lefts: numbers(p, "lefts")?,
        top: number(p, "top")?,
        pitch: number(p, "pitch")?,
        size: number(p, "size")?,
        preview: (vl, vw, vs),
        bottom: number(p, "bottom")?,
        check: number(p, "check")?,
    };
    Some(PicturesContent {
        title: string(&value, "title"),
        pills,
        shuffle: value
            .get("shuffle")
            .and_then(Value::as_str)
            .map(str::to_owned),
        pictures,
        preview: value
            .get("preview")
            .and_then(Value::as_str)
            .map(str::to_owned),
        name: string(&value, "name"),
        placeholder: flag(&value, "placeholder"),
        mark: argb("mark")?,
        mark_ink: argb("mark_ink")?,
        places,
    })
}

#[cfg(test)]
mod pictures_tests {
    use super::*;

    #[test]
    fn pictures_json_reads_the_page_and_its_places() {
        let content = parse_pictures(
            r#"{"title":"Choose a picture","pills":[{"label":"Faces","active":true},{"label":"Initials"}],
                "shuffle":"Shuffle","pictures":[{"key":"a","current":true,"name":"Picture 1, current"}],
                "preview":null,"name":"Name","placeholder":true,"mark":4283383525,"mark_ink":4294967295,
                "places":{"title":[40,30],"pills":[40,60,300],"lefts":[40,90],"top":90,"pitch":60,"size":44,
                "preview":[400,100,80],"bottom":250,"check":12}}"#,
        )
        .unwrap();
        assert_eq!(content.pills.len(), 2);
        assert!(content.pills[0].active && !content.pills[1].active);
        assert_eq!(content.shuffle.as_deref(), Some("Shuffle"));
        assert!(content.pictures[0].current);
        assert_eq!(content.preview, None);
        assert!(content.placeholder);
        assert_eq!(content.places.pills, (40.0, 60.0, 300.0));
        assert_eq!(content.places.preview, (400.0, 100.0, 80.0));
        assert!(parse_pictures(r#"{"pills":[],"pictures":[]}"#).is_none());
    }
}

/// Opens the player controls (ABI 19) in `container`, hidden until `bale_ui_player_show`. `events(kind, first, second,
/// text, length)` on the UI thread: 1 chosen (`first` a button, or -1 the timeline bar); 3 focus (as 1, `text` its name);
/// 4 the scrub preview moves (`first` 1 forward, 0 back); ABI 20: 5 a track menu row chosen (`first` the row); 6 focus
/// on a menu row (`first` the row, `text` its title).
///
/// # Safety
/// As `bale_ui_open`; `events` stays callable until the page is closed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_player_open(
    compositor: *mut c_void,
    container: *mut c_void,
    width: f32,
    height: f32,
    scale: f32,
    assets: *const u8,
    assets_length: usize,
    events: Option<Events>,
    handle: *mut u64,
) -> i32 {
    let Some(events) = events else {
        return E_POINTER;
    };
    // SAFETY: the caller's promises, passed on.
    unsafe {
        open_page(
            (compositor, container),
            (width, height, scale),
            (assets, assets_length),
            handle,
            |host| {
                let handle = host.handle;
                let sink =
                    Arc::new(move |event: PlayerEvent| deliver_player(handle, events, event));
                let view = PlayerView::new(
                    &host.compositor,
                    &host.root,
                    host.size,
                    &host.assets.join("Fonts"),
                    UiThread::current()?,
                    sink,
                )?;
                player::install(view);
                Ok(Kind::Player)
            },
        )
    }
}

fn player_place(at: PlayerAt) -> i32 {
    match at {
        PlayerAt::Bar => -1,
        PlayerAt::Button(i) => i32::try_from(i).unwrap_or(i32::MAX),
    }
}

fn deliver_player(handle: u64, events: Events, event: PlayerEvent) {
    let open = STATE.with_borrow(|state| state.open.as_ref().is_some_and(|o| o.handle == handle));
    if !open {
        return;
    }
    let (kind, first, text) = match event {
        PlayerEvent::Chosen(at) => (1, player_place(at), String::new()),
        PlayerEvent::Focus(at, name) => (3, player_place(at), name),
        PlayerEvent::Nudge(forward) => (4, i32::from(forward), String::new()),
        PlayerEvent::MenuChosen(row) => (5, i32::try_from(row).unwrap_or(i32::MAX), String::new()),
        PlayerEvent::MenuFocus(row, name) => (6, i32::try_from(row).unwrap_or(i32::MAX), name),
    };
    events(kind, first, -1, text.as_ptr(), text.len());
}

fn on_player(handle: u64, what: &str, work: impl FnOnce(&mut PlayerView) -> Result<()>) -> i32 {
    page(handle, what, |open| {
        if open.kind != Kind::Player {
            return E_HANDLE;
        }
        if player::with(what, work).is_some() {
            OK
        } else {
            E_UNEXPECTED
        }
    })
}

/// The controls' content (UTF-8 JSON): `{"eyebrow", "title", "buttons": [{"glyph", "label", "value", "name",
/// "right"}], "chapters": [fractions]}`.
///
/// # Safety
/// `json` points to `json_length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_player_set(
    handle: u64,
    json: *const u8,
    json_length: usize,
) -> i32 {
    // SAFETY: the caller's promise.
    let Some(json) = (unsafe { text(json, json_length) }) else {
        return E_POINTER;
    };
    let Some(content) = parse_player(json) else {
        return E_INVALIDARG;
    };
    on_player(handle, "player", |view| view.set(content))
}

/// Shows (non-zero) or hides the controls.
#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_player_show(handle: u64, visible: i32) -> i32 {
    on_player(handle, "show", |view| view.set_visible(visible != 0))
}

/// The position: `fraction` of the bar played, `flags` 1 playing, 2 scrubbing, and the two times (UTF-8).
///
/// # Safety
/// `elapsed` and `remaining` point to their lengths' bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_player_progress(
    handle: u64,
    fraction: f32,
    flags: i32,
    elapsed: *const u8,
    elapsed_length: usize,
    remaining: *const u8,
    remaining_length: usize,
) -> i32 {
    // SAFETY: the caller's promise.
    let (Some(elapsed), Some(remaining)) = (unsafe {
        (
            text(elapsed, elapsed_length),
            text(remaining, remaining_length),
        )
    }) else {
        return E_POINTER;
    };
    let progress = PlayerProgress {
        fraction: if fraction.is_finite() { fraction } else { 0.0 },
        elapsed: elapsed.to_owned(),
        remaining: remaining.to_owned(),
        playing: flags & 1 != 0,
        scrubbing: flags & 2 != 0,
    };
    on_player(handle, "progress", |view| view.progress(progress))
}

/// Opens a track menu (UTF-8 JSON `{"label", "opener": button, "rows": [{"title", "detail", "selected", "enabled"}]}`), or
/// closes it (`json_length` 0); focus returns to its button.
///
/// # Safety
/// `json` points to `json_length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_player_menu(
    handle: u64,
    json: *const u8,
    json_length: usize,
) -> i32 {
    if json_length == 0 {
        return on_player(handle, "menu", PlayerView::hide_menu);
    }
    // SAFETY: the caller's promise.
    let Some(json) = (unsafe { text(json, json_length) }) else {
        return E_POINTER;
    };
    let Some(menu) = parse_player_menu(json) else {
        return E_INVALIDARG;
    };
    on_player(handle, "menu", |view| view.show_menu(menu))
}

fn parse_player_menu(json: &str) -> Option<PlayerMenu> {
    let value: Value = serde_json::from_str(json).ok()?;
    let string = |v: &Value, key: &str| v.get(key).and_then(Value::as_str).unwrap_or("").to_owned();
    let flag = |v: &Value, key: &str, default: bool| {
        v.get(key).and_then(Value::as_bool).unwrap_or(default)
    };
    let rows = value
        .get("rows")?
        .as_array()?
        .iter()
        .map(|r| PlayerMenuRow {
            title: string(r, "title"),
            detail: string(r, "detail"),
            selected: flag(r, "selected", false),
            enabled: flag(r, "enabled", true),
        })
        .collect();
    Some(PlayerMenu {
        label: string(&value, "label"),
        rows,
        opener: usize::try_from(value.get("opener")?.as_u64()?).ok()?,
    })
}

/// The player's overlay parts (UTF-8 JSON `{"parts": [skip, buffering, up_next]}`, each a list of pieces in epx from
/// the host's top left): `{"kind": "box", "rect": [x, y, w, h], "radius", "fill": argb, "border": argb,
/// "border_width"}`, `{"kind": "text", "rect", "text", "weight", "size", "line", "color", "lines", "centered"}` or
/// `{"kind": "fill", "rect", "radius", "color", "grow", "from", "to", "ms"}` (a countdown animated once, over `ms`).
/// An empty part is not shown. The controls' own visibility does not hide them.
///
/// # Safety
/// `json` points to `json_length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_player_overlay(
    handle: u64,
    json: *const u8,
    json_length: usize,
) -> i32 {
    // SAFETY: the caller's promise.
    let Some(json) = (unsafe { text(json, json_length) }) else {
        return E_POINTER;
    };
    let Some(parts) = parse_overlay(json) else {
        return E_INVALIDARG;
    };
    on_player(handle, "overlay", |view| view.set_overlay(parts))
}

/// ABI 41: the Options shelf (ui-components.md §B.3 item 5) over the player's controls. The host keeps focus, keys and
/// actions and sends the model on every change; null JSON closes the shelf. See [`parse_player_shelf`].
///
/// # Safety
/// Non-null `json` points to `json_length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_player_shelf(
    handle: u64,
    json: *const u8,
    json_length: usize,
) -> i32 {
    if json.is_null() && json_length == 0 {
        return on_player(handle, "shelf close", |view| view.set_shelf(None));
    }
    // SAFETY: the caller's promise.
    let Some(json) = (unsafe { text(json, json_length) }) else {
        return E_POINTER;
    };
    let Some(shelf) = parse_player_shelf(json) else {
        return E_INVALIDARG;
    };
    on_player(handle, "shelf", |view| view.set_shelf(Some(shelf)))
}

/// ABI 41: the file of a chapter thumbnail `key` from the host's artwork cache; no path: none can be had (the tile stays
/// plain).
///
/// # Safety
/// Non-null pointers point to their lengths' bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_player_shelf_picture(
    handle: u64,
    key: *const u8,
    key_length: usize,
    path: *const u8,
    path_length: usize,
) -> i32 {
    // SAFETY: the caller's promise.
    let (key, path) = unsafe { (text(key, key_length), text(path, path_length)) };
    let Some(key) = key else {
        return E_POINTER;
    };
    let path = path.map(std::path::PathBuf::from);
    on_player(handle, "shelf picture", |view| {
        view.shelf_picture(key, path)
    })
}

/// `{"tabs": [names], "tab": open index, "on_tab": bool, "item": focused index or null, and one of
/// "info": {"eyebrow", "title", "facts", "ends"}, "stats": {"rows": [[label, value]], "page", "pages", "label"},
/// "pills": {"items": [{"label", "selected", "enabled"}], "hint"}, "chapters": [{"caption", "key"}]}`.
fn parse_player_shelf(json: &str) -> Option<Shelf> {
    let value: Value = serde_json::from_str(json).ok()?;
    let string = |v: &Value, key: &str| v.get(key).and_then(Value::as_str).unwrap_or("").to_owned();
    let index = |v: &Value, key: &str| {
        v.get(key)
            .and_then(Value::as_u64)
            .and_then(|n| usize::try_from(n).ok())
    };
    let tabs = value
        .get("tabs")?
        .as_array()?
        .iter()
        .map(|tab| tab.as_str().map(str::to_owned))
        .collect::<Option<Vec<_>>>()?;
    let tab = index(&value, "tab")?;
    if tab >= tabs.len() {
        return None;
    }
    let content = if let Some(info) = value.get("info") {
        ShelfContent::Info(ShelfInfo {
            eyebrow: string(info, "eyebrow"),
            title: string(info, "title"),
            facts: string(info, "facts"),
            ends: string(info, "ends"),
        })
    } else if let Some(stats) = value.get("stats") {
        let rows = stats
            .get("rows")?
            .as_array()?
            .iter()
            .map(|row| {
                Some((
                    row.get(0)?.as_str()?.to_owned(),
                    row.get(1)?.as_str()?.to_owned(),
                ))
            })
            .collect::<Option<Vec<_>>>()?;
        let (page, pages) = (index(stats, "page")?, index(stats, "pages")?);
        if page >= pages.max(1) {
            return None;
        }
        ShelfContent::Stats(ShelfStats {
            rows,
            page,
            pages,
            label: string(stats, "label"),
        })
    } else if let Some(pills) = value.get("pills") {
        let items = pills
            .get("items")?
            .as_array()?
            .iter()
            .map(|pill| ShelfPill {
                label: string(pill, "label"),
                selected: pill
                    .get("selected")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                enabled: pill.get("enabled").and_then(Value::as_bool).unwrap_or(true),
            })
            .collect();
        ShelfContent::Pills(ShelfPills {
            items,
            hint: string(pills, "hint"),
        })
    } else if let Some(chapters) = value.get("chapters") {
        ShelfContent::Chapters(
            chapters
                .as_array()?
                .iter()
                .map(|tile| ShelfTile {
                    caption: string(tile, "caption"),
                    key: string(tile, "key"),
                })
                .collect(),
        )
    } else {
        ShelfContent::Empty
    };
    Some(Shelf {
        tabs,
        tab,
        on_tab: value.get("on_tab").and_then(Value::as_bool).unwrap_or(true),
        item: index(&value, "item"),
        content,
    })
}

fn parse_overlay_rect(value: &Value) -> Option<[f32; 4]> {
    let rect = value.as_array()?;
    let at = |i: usize| rect.get(i).and_then(Value::as_f64).map(|n| n as f32);
    Some([at(0)?, at(1)?, at(2)?, at(3)?])
}

fn parse_overlay(json: &str) -> Option<Vec<Vec<OverlayPiece>>> {
    let value: Value = serde_json::from_str(json).ok()?;
    value
        .get("parts")?
        .as_array()?
        .iter()
        .map(|part| part.as_array()?.iter().map(parse_piece).collect())
        .collect()
}

fn parse_piece(v: &Value) -> Option<OverlayPiece> {
    let num = |key: &str| v.get(key).and_then(Value::as_f64).map_or(0.0, |n| n as f32);
    let color = |key: &str| {
        v.get(key)
            .and_then(Value::as_u64)
            .and_then(|n| u32::try_from(n).ok())
            .unwrap_or(0)
    };
    let rect = parse_overlay_rect(v.get("rect")?)?;
    Some(match v.get("kind")?.as_str()? {
        "box" => OverlayPiece::Box {
            rect,
            radius: num("radius"),
            fill: color("fill"),
            border: color("border"),
            border_width: num("border_width"),
        },
        "picture" => OverlayPiece::Picture {
            rect,
            radius: num("radius"),
            path: v.get("path")?.as_str()?.into(),
        },
        "text" => OverlayPiece::Text {
            rect,
            text: v
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned(),
            weight: u16::try_from(v.get("weight").and_then(Value::as_u64).unwrap_or(400)).ok()?,
            size: num("size"),
            line: num("line"),
            color: color("color"),
            lines: u32::try_from(v.get("lines").and_then(Value::as_u64).unwrap_or(1)).ok()?,
            centered: v.get("centered").and_then(Value::as_bool).unwrap_or(false),
            right: v.get("right").and_then(Value::as_bool).unwrap_or(false),
            system_font: v
                .get("system_font")
                .and_then(Value::as_str)
                .map(str::to_owned),
            spacing: num("spacing"),
            fits_in_xaml: v
                .get("fits_in_xaml")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        },
        "fill" => OverlayPiece::Fill(OverlayFill {
            rect,
            radius: num("radius"),
            color: color("color"),
            grow: v.get("grow").and_then(Value::as_bool).unwrap_or(false),
            from: num("from"),
            to: num("to"),
            ms: num("ms"),
        }),
        _ => return None,
    })
}

/// Puts focus on button `button` (0 or more), or on the timeline bar (-1).
#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_player_focus(handle: u64, button: i32) -> i32 {
    let at = usize::try_from(button).map_or(PlayerAt::Bar, PlayerAt::Button);
    on_player(handle, "focus", |view| view.focus(at))
}

fn parse_player(json: &str) -> Option<PlayerContent> {
    let value: Value = serde_json::from_str(json).ok()?;
    let string = |v: &Value, key: &str| v.get(key).and_then(Value::as_str).unwrap_or("").to_owned();
    let buttons = value
        .get("buttons")?
        .as_array()?
        .iter()
        .map(|b| PlayerButton {
            glyph: string(b, "glyph"),
            label: string(b, "label"),
            value: string(b, "value"),
            name: string(b, "name"),
            right: b.get("right").and_then(Value::as_bool).unwrap_or(false),
        })
        .collect();
    let chapters = value
        .get("chapters")
        .and_then(Value::as_array)
        .map(|c| {
            c.iter()
                .filter_map(Value::as_f64)
                .map(|f| f as f32)
                .filter(|f| f.is_finite() && (0.0..=1.0).contains(f))
                .collect()
        })
        .unwrap_or_default();
    Some(PlayerContent {
        eyebrow: string(&value, "eyebrow"),
        title: string(&value, "title"),
        buttons,
        chapters,
    })
}

#[cfg(test)]
mod player_tests {
    use super::*;

    #[test]
    fn player_shelf_reads_each_tab_kind() {
        let shelf = parse_player_shelf(
            r#"{"tabs":["INFO","STATS"],"tab":1,"on_tab":false,"item":0,
                "stats":{"rows":[["Status","Playing"]],"page":1,"pages":3,"label":"x"}}"#,
        )
        .expect("stats");
        assert_eq!((shelf.tab, shelf.on_tab, shelf.item), (1, false, Some(0)));
        assert!(
            matches!(&shelf.content, ShelfContent::Stats(s) if s.page == 1 && s.rows[0].1 == "Playing")
        );
        let pills = parse_player_shelf(
            r#"{"tabs":["AUDIO"],"tab":0,"pills":{"items":[{"label":"English","selected":true},
                {"label":"French","enabled":false}],"hint":""}}"#,
        )
        .expect("pills");
        assert!(
            matches!(&pills.content, ShelfContent::Pills(p) if p.items[0].selected && !p.items[1].enabled)
        );
        assert!(pills.on_tab && pills.item.is_none());
        let chapters = parse_player_shelf(
            r#"{"tabs":["CHAPTERS"],"tab":0,"chapters":[{"caption":"01 · 0:00","key":"0"}]}"#,
        )
        .expect("chapters");
        assert!(matches!(&chapters.content, ShelfContent::Chapters(t) if t[0].key == "0"));
        // The open tab must exist; a page past the last is refused.
        assert!(parse_player_shelf(r#"{"tabs":["INFO"],"tab":1}"#).is_none());
        assert!(
            parse_player_shelf(
                r#"{"tabs":["STATS"],"tab":0,"stats":{"rows":[],"page":3,"pages":3}}"#
            )
            .is_none()
        );
    }

    #[test]
    fn player_json_reads_buttons_and_chapters() {
        let content = parse_player(
            r#"{"eyebrow":"S1 E2","title":"T","buttons":[{"glyph":"play-pause","name":"Pause"},
                {"glyph":"audio","label":"Audio","value":"English","name":"Audio","right":true}],
                "chapters":[0.25,1.5,"x"]}"#,
        )
        .unwrap();
        assert_eq!(content.buttons.len(), 2);
        assert!(content.buttons[1].right);
        assert_eq!(content.buttons[1].value, "English");
        assert_eq!(content.chapters, [0.25]);
        assert!(parse_player("{}").is_none());
        let menu = parse_player_menu(
            r#"{"label":"AUDIO","opener":3,"rows":[{"title":"English","selected":true},{"title":"x","enabled":false}]}"#,
        )
        .unwrap();
        assert_eq!(menu.opener, 3);
        assert!(menu.rows[0].selected && menu.rows[0].enabled);
        assert!(!menu.rows[1].enabled);
        assert!(parse_player_menu(r#"{"rows":[]}"#).is_none());
    }
}

/// Inter as DirectWrite loaded it: the family, its variable axes (0: named instances only, opsz ignored), and two page
/// titles' advance widths in epx (opsz 18, as XAML: 125.3 and 195.8; opsz 14: 126.8 and 198.1).
fn inter_json(probe: &(String, u32, f32, f32)) -> Value {
    json!({
        "family": probe.0,
        "axes": probe.1,
        "edit_profile_epx": probe.2,
        "choose_a_picture_epx": probe.3,
    })
}

fn calendar_at_name(at: CalendarAt) -> &'static str {
    match at {
        CalendarAt::Month => "month",
        CalendarAt::Filter => "filter",
        CalendarAt::Strip => "strip",
        CalendarAt::Grid => "grid",
    }
}

fn calendar_at_index(at: CalendarAt) -> i32 {
    match at {
        CalendarAt::Month => 0,
        CalendarAt::Filter => 1,
        CalendarAt::Strip => 2,
        CalendarAt::Grid => 3,
    }
}

/// Opens the Calendar's header (ui-pages.md B.2 item 6; ABI 21) in `container`: the month button, the filter and the
/// day strip. It shows nothing until `bale_ui_calendar_set`. `events(kind, first, second, text, length)` on the UI
/// thread: 1 chosen (`first` 0 the month button, 1 the filter); 2 a day step (`first` -1 or 1); 3 focus (`first` 0
/// month, 1 filter, 2 strip, 3 the day; `second` the focused card or -1; `text` its name); 4 the grid entered (Down or
/// Select on the strip); 5 a release opened (`first` its index, `text` its id); 6 Retry; 7 the pictures wanted
/// (`text` a JSON array of keys; answer each with `bale_ui_calendar_picture`). ABI 22 adds the day.
///
/// # Safety
/// As `bale_ui_open`; `events` stays callable until the page is closed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_calendar_open(
    compositor: *mut c_void,
    container: *mut c_void,
    width: f32,
    height: f32,
    scale: f32,
    assets: *const u8,
    assets_length: usize,
    events: Option<Events>,
    handle: *mut u64,
) -> i32 {
    let Some(events) = events else {
        return E_POINTER;
    };
    // SAFETY: the caller's promises, passed on.
    unsafe {
        open_page(
            (compositor, container),
            (width, height, scale),
            (assets, assets_length),
            handle,
            |host| {
                let handle = host.handle;
                let sink =
                    Arc::new(move |event: CalendarEvent| deliver_calendar(handle, events, event));
                let view = CalendarView::new(
                    &host.compositor,
                    &host.root,
                    host.size,
                    &host.assets.join("Fonts"),
                    UiThread::current()?,
                    sink,
                )?;
                calendar::install(view);
                Ok(Kind::Calendar)
            },
        )
    }
}

fn deliver_calendar(handle: u64, events: Events, event: CalendarEvent) {
    let open = STATE.with_borrow(|state| state.open.as_ref().is_some_and(|o| o.handle == handle));
    if !open {
        return;
    }
    let int = |i: usize| i32::try_from(i).unwrap_or(i32::MAX);
    let (kind, first, second, text) = match event {
        CalendarEvent::Chosen(at) => (1, calendar_at_index(at), -1, String::new()),
        CalendarEvent::Step(days) => (2, days, -1, String::new()),
        CalendarEvent::Focus(at, card, name) => (3, calendar_at_index(at), card, name),
        CalendarEvent::Enter => (4, -1, -1, String::new()),
        CalendarEvent::Open(index, id) => (5, int(index), -1, id),
        CalendarEvent::Retry => (6, -1, -1, String::new()),
        CalendarEvent::Want(keys) => (7, -1, -1, keys),
    };
    events(kind, first, second, text.as_ptr(), text.len());
}

fn on_calendar(handle: u64, what: &str, work: impl FnOnce(&mut CalendarView) -> Result<()>) -> i32 {
    page(handle, what, |open| {
        if open.kind != Kind::Calendar {
            return E_HANDLE;
        }
        if calendar::with(what, work).is_some() {
            OK
        } else {
            E_UNEXPECTED
        }
    })
}

/// The Calendar's header as it is now (UTF-8 JSON; see `parse_calendar`); the strip slides `slide` days (the
/// selection's move since the last call) over `slide_ms`.
///
/// # Safety
/// `json` points to `json_length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_calendar_set(
    handle: u64,
    json: *const u8,
    json_length: usize,
    slide: i32,
    slide_ms: u32,
) -> i32 {
    // SAFETY: the caller's promise.
    let Some(json) = (unsafe { text(json, json_length) }) else {
        return E_POINTER;
    };
    let Some(content) = parse_calendar(json) else {
        return E_INVALIDARG;
    };
    on_calendar(handle, "calendar", |view| {
        view.set(content, slide, u64::from(slide_ms))
    })
}

/// Puts focus on the month button (0), the filter (1), the strip (2) or the day's card `card` (3; Retry on an error
/// day). Focus stays where it is when the day has nothing to focus.
#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_calendar_focus(handle: u64, at: i32, card: i32) -> i32 {
    let at = match at {
        0 => CalendarAt::Month,
        1 => CalendarAt::Filter,
        2 => CalendarAt::Strip,
        3 => CalendarAt::Grid,
        _ => return E_INVALIDARG,
    };
    let card = usize::try_from(card).unwrap_or(0);
    on_calendar(handle, "focus", |view| view.focus(at, card))
}

/// The selected day under the strip (UTF-8 JSON; see `parse_calendar_day`).
///
/// # Safety
/// `json` points to `json_length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_calendar_day(
    handle: u64,
    json: *const u8,
    json_length: usize,
) -> i32 {
    // SAFETY: the caller's promise.
    let Some(json) = (unsafe { text(json, json_length) }) else {
        return E_POINTER;
    };
    let Some(day) = parse_calendar_day(json) else {
        return E_INVALIDARG;
    };
    on_calendar(handle, "calendar day", |view| view.set_day(day))
}

/// Draws the Calendar picker over the shell. A null container closes it.
///
/// # Safety
/// The non-null container points to a live Composition ContainerVisual, and json has json_length readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_calendar_picker(
    handle: u64,
    container: *mut c_void,
    width: f32,
    height: f32,
    scale: f32,
    json: *const u8,
    json_length: usize,
) -> i32 {
    if container.is_null() {
        return on_calendar(handle, "close calendar picker", |view| {
            view.set_picker(None)
        });
    }
    // SAFETY: the caller supplies valid borrowed arguments for the duration of the call.
    let (container, json) = unsafe {
        (
            IInspectable::from_raw_borrowed(&container),
            text(json, json_length),
        )
    };
    let (Some(container), Some(content), Some(size)) = (
        container,
        json.and_then(parse_calendar_picker),
        pixels(width, height, scale),
    ) else {
        return E_INVALIDARG;
    };
    on_calendar(handle, "calendar picker", |view| {
        let root = container.cast::<ContainerVisual>()?;
        to_host_units(&root, scale)?;
        view.set_picker(Some((root, size, content)))
    })
}

fn parse_calendar_picker(json: &str) -> Option<Picker> {
    let value: Value = serde_json::from_str(json).ok()?;
    let number = |key: &str| {
        let n = value.get(key)?.as_f64()? as f32;
        (n.is_finite() && n >= 0.0).then_some(n)
    };
    let labels = |key: &str| -> Option<Vec<String>> {
        value
            .get(key)?
            .as_array()?
            .iter()
            .map(|s| Some(s.as_str()?.to_owned()))
            .collect()
    };
    let level = match value.get("level")?.as_str()? {
        "days" => PickerLevel::Days,
        "months" => PickerLevel::Months,
        "years" => PickerLevel::Years,
        _ => return None,
    };
    let titles = labels("titles")?;
    let weekdays = labels("weekdays")?;
    let cells = value.get("cells")?.as_array()?;
    let (columns, rows) = level.shape();
    if titles.len() != level.titles()
        || cells.len() != columns * rows
        || weekdays.len()
            != if level == PickerLevel::Days {
                columns
            } else {
                0
            }
    {
        return None;
    }
    let at = value.get("index")?.as_u64()? as usize;
    let focus = match value.get("zone")?.as_str()? {
        "title" if at < titles.len() => PickerFocus::Title(at),
        "cell" if at < cells.len() => PickerFocus::Cell(at),
        "today" => PickerFocus::Today,
        _ => return None,
    };
    let cells = cells
        .iter()
        .map(|cell| {
            Some(PickerCell {
                label: cell.get("label")?.as_str()?.to_owned(),
                opacity: (cell.get("opacity")?.as_f64()? as f32).clamp(0.0, 1.0),
                today: cell.get("today")?.as_bool()?,
                origin: cell.get("origin")?.as_bool()?,
                release: cell.get("release")?.as_bool()?,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    Some(Picker {
        level,
        focus,
        titles,
        weekdays,
        cells,
        decade: value.get("decade")?.as_str()?.to_owned(),
        today: value.get("today")?.as_str()?.to_owned(),
        release_ink: value.get("release_ink")?.as_u64()?.try_into().ok()?,
        metrics: PickerMetrics {
            pad: number("pad")?,
            tab: number("tab")?,
            weekday_line: number("weekday_line")?,
            day_width: number("day_width")?,
            day_gap: number("day_gap")?,
        },
        left: number("left")?,
        top: number("top")?,
        radius: number("radius")?,
        divider: number("divider")?,
        shadow: Shade {
            color: 0xFF00_0000,
            opacity: number("shadow_opacity")?,
            blur: number("shadow_blur")?,
            y: number("shadow_y")?,
        },
        scrim: number("scrim")?,
        origin_opacity: number("origin_opacity")?,
    })
}

/// The picture of `key` is the file at `path`; a null `path` says it could not be had.
///
/// # Safety
/// `key` and `path` point to their lengths' bytes; `path` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_calendar_picture(
    handle: u64,
    key: *const u8,
    key_length: usize,
    path: *const u8,
    path_length: usize,
) -> i32 {
    // SAFETY: the caller's promise.
    let (key, path) = unsafe { (text(key, key_length), text(path, path_length)) };
    let Some(key) = key else {
        return E_POINTER;
    };
    let path = path.map(std::path::PathBuf::from);
    on_calendar(handle, "calendar picture", |view| view.picture(key, path))
}

/// `{"key", "state": "loading"|"empty"|"error"|"cards", "empty": [before, date, after], "error": message, "retry": label,
/// "cards": [{"id", "title", "caption", "name", "art": {"kind": "none"|"cover"|"poster"|"title", "key", "logo",
/// "background"}}], "places": {"top", "lefts": [..], "card": [width, height, radius], "pitch", "area": [top, bottom],
/// "icon"}}`, places in epx.
fn parse_calendar_day(json: &str) -> Option<CalendarDayContent> {
    let value: Value = serde_json::from_str(json).ok()?;
    let string = |v: &Value, key: &str| v.get(key).and_then(Value::as_str).unwrap_or("").to_owned();
    let optional = |v: &Value, key: &str| v.get(key).and_then(Value::as_str).map(str::to_owned);
    let number = |v: &Value, key: &str| v.get(key).and_then(Value::as_f64).map(|n| n as f32);
    let numbers = |v: &Value, key: &str| -> Option<Vec<f32>> {
        v.get(key)?
            .as_array()?
            .iter()
            .map(|n| n.as_f64().map(|n| n as f32))
            .collect()
    };
    let body = match value.get("state")?.as_str()? {
        "loading" => DayBody::Loading,
        "empty" => {
            let parts: Vec<String> = value
                .get("empty")?
                .as_array()?
                .iter()
                .map(|p| p.as_str().unwrap_or("").to_owned())
                .collect();
            let [before, date, after] = <[String; 3]>::try_from(parts).ok()?;
            DayBody::Empty(before, date, after)
        }
        "error" => DayBody::Error(string(&value, "error"), string(&value, "retry")),
        "cards" => DayBody::Cards(
            value
                .get("cards")?
                .as_array()?
                .iter()
                .map(|c| {
                    let art = c.get("art");
                    let art = match art.and_then(|a| a.get("kind")).and_then(Value::as_str) {
                        Some("cover") => ReleaseArt::Cover(optional(art?, "key")?),
                        Some("poster") => ReleaseArt::Poster(optional(art?, "key")?),
                        Some("title") => ReleaseArt::Title {
                            logo: optional(art?, "logo")?,
                            background: optional(art?, "background"),
                        },
                        _ => ReleaseArt::None,
                    };
                    Some(Release {
                        id: string(c, "id"),
                        title: string(c, "title"),
                        caption: string(c, "caption"),
                        name: string(c, "name"),
                        art,
                    })
                })
                .collect::<Option<Vec<_>>>()?,
        ),
        _ => return None,
    };
    let p = value.get("places")?;
    let card = numbers(p, "card").filter(|c| c.len() == 3)?;
    let area = numbers(p, "area").filter(|a| a.len() == 2)?;
    let lefts = numbers(p, "lefts").filter(|l| !l.is_empty())?;
    Some(CalendarDayContent {
        key: string(&value, "key"),
        body,
        places: DayPlaces {
            top: number(p, "top")?,
            lefts,
            card: (card[0], card[1], card[2]),
            pitch: number(p, "pitch")?,
            area: (area[0], area[1]),
            icon: number(p, "icon")?,
        },
    })
}

/// `{"month", "filter", "release_ink": ARGB, "days": [{"weekday", "number", "release", "today", "opacity", "name"}],
/// "places": {"line": [left, top, right], "max_button", "pill", "strip": [left, top], "day": [width, height], "gap",
/// "today": [width, height, bottom], "caret": [width, height, down]}}`, places in epx.
fn parse_calendar(json: &str) -> Option<CalendarContent> {
    let value: Value = serde_json::from_str(json).ok()?;
    let string = |v: &Value, key: &str| v.get(key).and_then(Value::as_str).unwrap_or("").to_owned();
    let flag = |v: &Value, key: &str| v.get(key).and_then(Value::as_bool).unwrap_or(false);
    let number = |v: &Value, key: &str| v.get(key).and_then(Value::as_f64).map(|n| n as f32);
    let numbers = |v: &Value, key: &str, n: usize| -> Option<Vec<f32>> {
        let list: Option<Vec<f32>> = v
            .get(key)?
            .as_array()?
            .iter()
            .map(|n| n.as_f64().map(|n| n as f32))
            .collect();
        list.filter(|l| l.len() == n)
    };
    let days = value
        .get("days")?
        .as_array()?
        .iter()
        .map(|d| CalendarDay {
            weekday: string(d, "weekday"),
            number: string(d, "number"),
            release: flag(d, "release"),
            today: flag(d, "today"),
            opacity: number(d, "opacity").unwrap_or(1.0),
            name: string(d, "name"),
        })
        .collect::<Vec<_>>();
    if days.len() != 7 {
        return None;
    }
    let p = value.get("places")?;
    let line = numbers(p, "line", 3)?;
    let strip = numbers(p, "strip", 2)?;
    let day = numbers(p, "day", 2)?;
    let today = numbers(p, "today", 3)?;
    let caret = numbers(p, "caret", 3)?;
    Some(CalendarContent {
        month: string(&value, "month"),
        filter: string(&value, "filter"),
        days,
        release_ink: value
            .get("release_ink")
            .and_then(Value::as_u64)
            .and_then(|n| u32::try_from(n).ok())?,
        places: CalendarPlaces {
            line: (line[0], line[1], line[2]),
            max_button: number(p, "max_button")?,
            pill: number(p, "pill")?,
            strip: (strip[0], strip[1]),
            day: (day[0], day[1]),
            gap: number(p, "gap")?,
            today: (today[0], today[1], today[2]),
            caret: (caret[0], caret[1], caret[2]),
        },
    })
}

/// Opens the Requests page (RequestsPage; ABI 23) in `container`: the marquee, the rows of request posters and the
/// loading, empty and error states. It shows nothing until `bale_ui_requests_set`. `events(kind, first, second,
/// text, length)` on the UI thread: 1 focus (`first` the row, `second` the card, both -1 off the cards; `text` its
/// name); 2 Retry; 3 the pictures wanted (`text` a JSON array of keys; answer each with `bale_ui_requests_picture`).
/// Select on a card is the host's: it times the press itself.
///
/// # Safety
/// As `bale_ui_open`; `events` stays callable until the page is closed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_requests_open(
    compositor: *mut c_void,
    container: *mut c_void,
    width: f32,
    height: f32,
    scale: f32,
    assets: *const u8,
    assets_length: usize,
    events: Option<Events>,
    handle: *mut u64,
) -> i32 {
    let Some(events) = events else {
        return E_POINTER;
    };
    // SAFETY: the caller's promises, passed on.
    unsafe {
        open_page(
            (compositor, container),
            (width, height, scale),
            (assets, assets_length),
            handle,
            |host| {
                let handle = host.handle;
                let sink =
                    Arc::new(move |event: RequestsEvent| deliver_requests(handle, events, event));
                let view = RequestsView::new(
                    &host.compositor,
                    &host.root,
                    host.size,
                    &host.assets.join("Fonts"),
                    UiThread::current()?,
                    sink,
                )?;
                requests::install(view);
                Ok(Kind::Requests)
            },
        )
    }
}

fn deliver_requests(handle: u64, events: Events, event: RequestsEvent) {
    let open = STATE.with_borrow(|state| state.open.as_ref().is_some_and(|o| o.handle == handle));
    if !open {
        return;
    }
    let (kind, first, second, text) = match event {
        RequestsEvent::Focus(row, card, name) => (1, row, card, name),
        RequestsEvent::Retry => (2, -1, -1, String::new()),
        RequestsEvent::Want(keys) => (3, -1, -1, keys),
    };
    events(kind, first, second, text.as_ptr(), text.len());
}

fn on_requests(handle: u64, what: &str, work: impl FnOnce(&mut RequestsView) -> Result<()>) -> i32 {
    page(handle, what, |open| {
        if open.kind != Kind::Requests {
            return E_HANDLE;
        }
        if requests::with(what, work).is_some() {
            OK
        } else {
            E_UNEXPECTED
        }
    })
}

/// The Requests page as it is now (UTF-8 JSON; see `parse_requests`).
///
/// # Safety
/// `json` points to `json_length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_requests_set(
    handle: u64,
    json: *const u8,
    json_length: usize,
) -> i32 {
    // SAFETY: the caller's promise.
    let Some(json) = (unsafe { text(json, json_length) }) else {
        return E_POINTER;
    };
    let Some(content) = parse_requests(json) else {
        return E_INVALIDARG;
    };
    on_requests(handle, "requests", |view| view.set(content))
}

/// Puts focus on card `card` of row `row`; row -1: the first card of the first row, every row unscrolled (the page
/// entered from the menu).
#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_requests_focus(handle: u64, row: i32, card: i32) -> i32 {
    on_requests(handle, "focus", |view| view.focus(row, card))
}

/// The picture of `key` is the file at `path`; a null `path` says it could not be had.
///
/// # Safety
/// `key` and `path` point to their lengths' bytes; `path` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_requests_picture(
    handle: u64,
    key: *const u8,
    key_length: usize,
    path: *const u8,
    path_length: usize,
) -> i32 {
    // SAFETY: the caller's promise.
    let (key, path) = unsafe { (text(key, key_length), text(path, path_length)) };
    let Some(key) = key else {
        return E_POINTER;
    };
    let path = path.map(std::path::PathBuf::from);
    on_requests(handle, "requests picture", |view| view.picture(key, path))
}

/// `{"state": "loading"|"empty"|"error"|"rows", "loading", "empty": [title, copy], "error": [message, retry],
/// "marquee": null | {"title", "facts", "overview", "status": null | {"label", "tint": ARGB}, "track": null |
/// {"done", "current" (-1 none), "tint"}, "tops": null | [title, facts, overview, status, track]}, "rows": [{"key", "eyebrow", "title", "top", "art", "cards": [{"key",
/// "title", "year", "status", "badge": "none"|"clock"|"download"|"check"|"attention", "disc": ARGB, "poster": key |
/// null, "name"}]}]}`, places in epx.
fn parse_requests(json: &str) -> Option<RequestsContent> {
    let value: Value = serde_json::from_str(json).ok()?;
    let string = |v: &Value, key: &str| v.get(key).and_then(Value::as_str).unwrap_or("").to_owned();
    let argb = |v: &Value, key: &str| {
        v.get(key)
            .and_then(Value::as_u64)
            .and_then(|n| u32::try_from(n).ok())
            .unwrap_or(0)
    };
    let pair = |key: &str| -> (String, String) {
        let list = value.get(key).and_then(Value::as_array);
        let at = |i: usize| {
            list.and_then(|l| l.get(i))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned()
        };
        (at(0), at(1))
    };
    let status = |v: Option<&Value>| {
        v.filter(|s| s.is_object()).map(|s| RequestStatus {
            label: string(s, "label"),
            tint: argb(s, "tint"),
        })
    };
    let state = match value.get("state")?.as_str()? {
        "loading" => RequestsState::Loading,
        "empty" => RequestsState::Empty,
        "error" => RequestsState::Error,
        "rows" => RequestsState::Rows,
        _ => return None,
    };
    let marquee = value
        .get("marquee")
        .filter(|m| m.is_object())
        .map(|m| Marquee {
            title: string(m, "title"),
            facts: string(m, "facts"),
            overview: string(m, "overview"),
            status: status(m.get("status")),
            track: m
                .get("track")
                .filter(|t| t.is_object())
                .map(|t| RequestTrack {
                    done: t.get("done").and_then(Value::as_u64).unwrap_or(0) as usize,
                    current: t
                        .get("current")
                        .and_then(Value::as_i64)
                        .and_then(|c| usize::try_from(c).ok()),
                    tint: argb(t, "tint"),
                }),
            tops: m.get("tops").and_then(Value::as_array).and_then(|tops| {
                let tops: Vec<f32> = tops
                    .iter()
                    .filter_map(Value::as_f64)
                    .map(|v| v as f32)
                    .collect();
                <[f32; 5]>::try_from(tops).ok()
            }),
        });
    let rows = value
        .get("rows")
        .and_then(Value::as_array)
        .map(|rows| {
            rows.iter()
                .map(|r| {
                    Some(RequestRow {
                        key: string(r, "key"),
                        eyebrow: string(r, "eyebrow"),
                        title: string(r, "title"),
                        top: r.get("top")?.as_f64()? as f32,
                        art: r.get("art")?.as_f64()? as f32,
                        cards: r
                            .get("cards")?
                            .as_array()?
                            .iter()
                            .map(|c| RequestCard {
                                key: string(c, "key"),
                                title: string(c, "title"),
                                year: string(c, "year"),
                                status: status(c.get("status")),
                                badge: match c.get("badge").and_then(Value::as_str) {
                                    Some("clock") => RequestBadge::Clock,
                                    Some("download") => RequestBadge::Download,
                                    Some("check") => RequestBadge::Check,
                                    Some("attention") => RequestBadge::Attention,
                                    _ => RequestBadge::None,
                                },
                                disc: argb(c, "disc"),
                                poster: c.get("poster").and_then(Value::as_str).map(str::to_owned),
                                name: string(c, "name"),
                            })
                            .collect(),
                    })
                })
                .collect::<Option<Vec<_>>>()
        })
        .unwrap_or(Some(Vec::new()))?;
    let background = value
        .get("background")
        .map_or_else(RequestBackground::default, |art| {
            let integer = |key| argb(art, key);
            RequestBackground {
                art_box: art
                    .get("rect")
                    .and_then(parse_overlay_rect)
                    .unwrap_or_default(),
                mask_size: (integer("mask_w"), integer("mask_h")),
                wash_size: (integer("wash_w"), integer("wash_h")),
                tint: art
                    .get("tint")
                    .and_then(Value::as_u64)
                    .and_then(|n| n.try_into().ok()),
                expects_art: art
                    .get("expected")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                path: art.get("path").and_then(Value::as_str).map(Into::into),
            }
        });
    Some(RequestsContent {
        background,
        state,
        loading: string(&value, "loading"),
        empty: pair("empty"),
        error: pair("error"),
        marquee,
        rows,
    })
}

#[cfg(test)]
mod requests_tests {
    use super::*;

    #[test]
    fn parses_the_requests_page() {
        let json = r#"{"state":"rows","loading":"Loading Requests","empty":["Nothing here yet","Use Search"],"error":["",""],
            "marquee":{"title":"T","facts":"2024 · Movie","overview":"O","status":{"label":"Pending","tint":4294285835},"track":{"done":1,"current":1,"tint":4294285835}},
            "rows":[{"key":"mine","eyebrow":"YOUR","title":"Requests","top":0,"art":48.4,"cards":[
              {"key":"a","title":"A","year":"","status":{"label":"Pending","tint":4294285835},"badge":"none","disc":0,"poster":"p","name":"A, Pending"},
              {"key":"b","title":"B","year":"2020","status":null,"badge":"check","disc":4281652121,"poster":null,"name":"B"}]}]}"#;
        let content = parse_requests(json).expect("parsed");
        assert_eq!(content.state, RequestsState::Rows);
        assert_eq!(content.rows.len(), 1);
        let cards = &content.rows[0].cards;
        assert_eq!(
            cards[0].status.as_ref().map(|s| s.label.as_str()),
            Some("Pending")
        );
        assert_eq!(cards[1].badge, RequestBadge::Check);
        assert_eq!(cards[1].poster, None);
        let marquee = content.marquee.expect("marquee");
        assert_eq!(marquee.track.and_then(|t| t.current), Some(1));
        assert_eq!(content.empty.1, "Use Search");
    }

    #[test]
    fn states_need_no_rows() {
        let error =
            parse_requests(r#"{"state":"error","error":["Failed","Retry"],"marquee":null}"#)
                .expect("error");
        assert_eq!(error.state, RequestsState::Error);
        assert_eq!(error.error.1, "Retry");
        assert!(error.rows.is_empty());
        assert!(parse_requests(r#"{"state":"what"}"#).is_none());
        assert!(parse_requests(r#"{"state":"rows","rows":[{"key":"a"}]}"#).is_none());
    }
}

/// Opens Customize Home (ui-pages.md B.2 item 8; ABI 24) in `container`. It shows nothing until
/// `bale_ui_home_sections_set`. `events(kind, first, second, text, length)` on the UI thread: 1 focus (`first` 0 a
/// pill, 1 a row; `second` its index; `text` its name); 2 a pill chosen (`first` 0 Add row, 1 Options, 2 Done); 3
/// Select on row `first`; 4 Right on row `first` (its options); 5 a grabbed row's step (`first` -1 or 1); 6 the
/// thumbnails wanted (`text` a JSON array of keys; answer each with `bale_ui_home_sections_picture`).
///
/// # Safety
/// As `bale_ui_open`; `events` stays callable until the page is closed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_home_sections_open(
    compositor: *mut c_void,
    container: *mut c_void,
    width: f32,
    height: f32,
    scale: f32,
    assets: *const u8,
    assets_length: usize,
    events: Option<Events>,
    handle: *mut u64,
) -> i32 {
    let Some(events) = events else {
        return E_POINTER;
    };
    // SAFETY: the caller's promises, passed on.
    unsafe {
        open_page(
            (compositor, container),
            (width, height, scale),
            (assets, assets_length),
            handle,
            |host| {
                let handle = host.handle;
                let sink =
                    Arc::new(move |event: SectionsEvent| deliver_sections(handle, events, event));
                let view = HomeSectionsView::new(
                    &host.compositor,
                    &host.root,
                    host.size,
                    &host.assets.join("Fonts"),
                    UiThread::current()?,
                    sink,
                )?;
                home_sections::install(view);
                Ok(Kind::HomeSections)
            },
        )
    }
}

fn deliver_sections(handle: u64, events: Events, event: SectionsEvent) {
    let open = STATE.with_borrow(|state| state.open.as_ref().is_some_and(|o| o.handle == handle));
    if !open {
        return;
    }
    let int = |i: usize| i32::try_from(i).unwrap_or(i32::MAX);
    let (kind, first, second, text) = match event {
        SectionsEvent::Focus(kind, index, name) => (1, kind, index, name),
        SectionsEvent::Pill(p) => (2, int(p), -1, String::new()),
        SectionsEvent::Select(i) => (3, int(i), -1, String::new()),
        SectionsEvent::Options(i, top) => (4, int(i), -1, top.to_string()),
        SectionsEvent::Step(step) => (5, step, -1, String::new()),
        SectionsEvent::Want(keys) => (6, -1, -1, keys),
    };
    events(kind, first, second, text.as_ptr(), text.len());
}

fn on_sections(
    handle: u64,
    what: &str,
    work: impl FnOnce(&mut HomeSectionsView) -> Result<()>,
) -> i32 {
    page(handle, what, |open| {
        if open.kind != Kind::HomeSections {
            return E_HANDLE;
        }
        if home_sections::with(what, work).is_some() {
            OK
        } else {
            E_UNEXPECTED
        }
    })
}

/// Customize Home as it is now (UTF-8 JSON; see `parse_sections`).
///
/// # Safety
/// `json` points to `json_length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_home_sections_set(
    handle: u64,
    json: *const u8,
    json_length: usize,
) -> i32 {
    // SAFETY: the caller's promise.
    let Some(json) = (unsafe { text(json, json_length) }) else {
        return E_POINTER;
    };
    let Some(content) = parse_sections(json) else {
        return E_INVALIDARG;
    };
    on_sections(handle, "home sections", |view| view.set(content))
}

/// Puts focus on pill `index` (`row` 0) or row `index` (`row` 1) at once.
#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_home_sections_focus(handle: u64, row: i32, index: i32) -> i32 {
    let index = usize::try_from(index).unwrap_or(0);
    on_sections(handle, "focus", |view| view.focus(row != 0, index))
}

/// The picture of `key` is the file at `path`; a null `path` says it could not be had.
///
/// # Safety
/// `key` and `path` point to their lengths' bytes; `path` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_home_sections_picture(
    handle: u64,
    key: *const u8,
    key_length: usize,
    path: *const u8,
    path_length: usize,
) -> i32 {
    // SAFETY: the caller's promise.
    let (key, path) = unsafe { (text(key, key_length), text(path, path_length)) };
    let Some(key) = key else {
        return E_POINTER;
    };
    let path = path.map(std::path::PathBuf::from);
    on_sections(handle, "home sections picture", |view| {
        view.picture(key, path)
    })
}

/// `{"mode": "loading"|"rest"|"grabbed"|"busy"|"panel", "title", "pills": [3 labels], "rows": [{"name", "tag",
/// "count", "hidden", "thumbs": [keys], "label"}], "visible", "heading", "message": text | null, "hint",
/// "hint_error", "places": {"title_top", "pills_top", "pill", "list_top", "hint_top", "card": [padding, height,
/// radius], "card_gap", "icon", "thumb": [width, height, radius], "badge": [padding, radius], "hidden_inset",
/// "hidden_opacity"}}`, places in epx.
fn parse_sections(json: &str) -> Option<SectionsContent> {
    let value: Value = serde_json::from_str(json).ok()?;
    let string = |v: &Value, key: &str| v.get(key).and_then(Value::as_str).unwrap_or("").to_owned();
    let number = |v: &Value, key: &str| v.get(key).and_then(Value::as_f64).map(|n| n as f32);
    let numbers = |v: &Value, key: &str, n: usize| -> Option<Vec<f32>> {
        let list: Vec<f32> = v
            .get(key)?
            .as_array()?
            .iter()
            .map(|n| n.as_f64().map(|n| n as f32))
            .collect::<Option<_>>()?;
        (list.len() == n).then_some(list)
    };
    let mode = match value.get("mode")?.as_str()? {
        "loading" => SectionsMode::Loading,
        "rest" => SectionsMode::Rest,
        "grabbed" => SectionsMode::Grabbed,
        "busy" => SectionsMode::Busy,
        "panel" => SectionsMode::Panel,
        _ => return None,
    };
    let rows = value
        .get("rows")?
        .as_array()?
        .iter()
        .map(|r| SectionRow {
            name: string(r, "name"),
            tag: string(r, "tag"),
            count: string(r, "count"),
            hidden: r.get("hidden").and_then(Value::as_bool).unwrap_or(false),
            thumbs: r
                .get("thumbs")
                .and_then(Value::as_array)
                .map(|t| {
                    t.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default(),
            label: string(r, "label"),
        })
        .collect::<Vec<_>>();
    let pills: Vec<String> = value
        .get("pills")?
        .as_array()?
        .iter()
        .map(|p| p.as_str().unwrap_or("").to_owned())
        .collect();
    if pills.len() != 3 {
        return None;
    }
    let p = value.get("places")?;
    let card = numbers(p, "card", 3)?;
    let thumb = numbers(p, "thumb", 3)?;
    let badge = numbers(p, "badge", 2)?;
    let visible = value
        .get("visible")
        .and_then(Value::as_u64)
        .map_or(rows.len(), |v| (v as usize).min(rows.len()));
    Some(SectionsContent {
        mode,
        title: string(&value, "title"),
        pills,
        visible,
        rows,
        heading: string(&value, "heading"),
        message: value
            .get("message")
            .and_then(Value::as_str)
            .map(str::to_owned),
        hint: string(&value, "hint"),
        hint_error: value
            .get("hint_error")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        places: SectionsPlaces {
            title_top: number(p, "title_top")?,
            pills_top: number(p, "pills_top")?,
            pill: number(p, "pill")?,
            list_top: number(p, "list_top")?,
            hint_top: number(p, "hint_top")?,
            card: (card[0], card[1], card[2]),
            card_gap: number(p, "card_gap")?,
            icon: number(p, "icon")?,
            thumb: (thumb[0], thumb[1], thumb[2]),
            badge: (badge[0], badge[1]),
            hidden_inset: number(p, "hidden_inset")?,
            hidden_opacity: number(p, "hidden_opacity")?,
        },
    })
}

#[cfg(test)]
mod home_sections_tests {
    use super::*;

    const PLACES: &str = r#""places":{"title_top":40,"pills_top":42,"pill":24,"list_top":90,"hint_top":500,"card":[16,42,14],"card_gap":8,"icon":16,"thumb":[46,26,4],"badge":[6,6],"hidden_inset":16,"hidden_opacity":0.42}"#;

    #[test]
    fn parses_customize_home() {
        let json = format!(
            r#"{{"mode":"grabbed","title":"Customize Home","pills":["Add row","Options","Done"],"rows":[{{"name":"Continue","tag":"Server","count":"12 titles","hidden":false,"thumbs":["a","b"],"label":"Continue"}},{{"name":"Mine","tag":"Yours","count":"","hidden":true,"thumbs":[],"label":"Mine"}}],"visible":1,"heading":"HIDDEN (1)","message":null,"hint":"Up or Down","hint_error":false,{PLACES}}}"#
        );
        let content = parse_sections(&json).expect("parsed");
        assert_eq!(content.mode, SectionsMode::Grabbed);
        assert_eq!(content.rows.len(), 2);
        assert!(content.rows[1].hidden);
        assert_eq!(content.rows[0].thumbs.len(), 2);
        assert_eq!(content.visible, 1);
        assert_eq!(content.places.card, (16.0, 42.0, 14.0));
    }

    #[test]
    fn needs_three_pills_and_places() {
        let two = format!(r#"{{"mode":"rest","pills":["Add row","Done"],"rows":[],{PLACES}}}"#);
        assert!(parse_sections(&two).is_none());
        assert!(parse_sections(r#"{"mode":"rest","pills":["a","b","c"],"rows":[]}"#).is_none());
        assert!(parse_sections(r#"{"mode":"what"}"#).is_none());
    }
}

#[cfg(test)]
mod calendar_tests {
    use super::*;

    #[test]
    fn parses_the_calendar_header() {
        let day = r#"{"weekday":"Mo","number":"7","release":true,"today":false,"opacity":0.35,"name":"Monday"}"#;
        let days = [day; 7].join(",");
        let json = format!(
            r#"{{"month":"Dec 2026","filter":"All","release_ink":4294967295,"days":[{days}],"places":{{"line":[120,71,1800],"max_button":418,"pill":28,"strip":[754,107],"day":[52,36],"gap":8,"today":[24,3,6],"caret":[14.4,8,1.33]}}}}"#
        );
        let content = parse_calendar(&json).expect("parsed");
        assert_eq!(content.days.len(), 7);
        assert!(content.days[0].release);
        assert_eq!(content.places.day, (52.0, 36.0));
        assert_eq!(content.places.caret.1, 8.0);
        let six = json.replacen(&format!("{day},"), "", 1);
        assert!(parse_calendar(&six).is_none());
        assert!(parse_calendar("{}").is_none());
    }

    #[test]
    fn parses_the_calendar_day() {
        let places = r#""places":{"top":167,"lefts":[120,329,538,747],"card":[201,113,12],"pitch":161,"area":[167,489],"icon":24}"#;
        let cards = format!(
            r#"{{"key":"2026-12-12","state":"cards","cards":[{{"id":"a","title":"T","caption":"S01E01","name":"T","art":{{"kind":"title","logo":"l","background":"p"}}}},{{"id":"b","title":"U","caption":"","name":"U","art":{{"kind":"none"}}}}],{places}}}"#
        );
        let day = parse_calendar_day(&cards).expect("cards");
        let DayBody::Cards(list) = &day.body else {
            panic!("cards")
        };
        assert_eq!(list.len(), 2);
        assert_eq!(
            list[0].art,
            ReleaseArt::Title {
                logo: "l".into(),
                background: Some("p".into())
            }
        );
        assert_eq!(day.places.lefts.len(), 4);
        let empty = format!(
            r#"{{"key":"d","state":"empty","empty":["Nothing scheduled for ","Saturday, December 12","."],{places}}}"#
        );
        assert!(matches!(
            parse_calendar_day(&empty).expect("empty").body,
            DayBody::Empty(..)
        ));
        let error =
            format!(r#"{{"key":"d","state":"error","error":"Failed","retry":"Retry",{places}}}"#);
        assert!(matches!(
            parse_calendar_day(&error).expect("error").body,
            DayBody::Error(..)
        ));
        assert!(parse_calendar_day(r#"{"state":"what"}"#).is_none());
    }
}

#[cfg(test)]
mod overlay_tests {
    use super::*;

    #[test]
    fn parses_the_overlay_parts() {
        let parts = parse_overlay(
            r#"{"parts": [[{"kind": "box", "rect": [1, 2, 3, 4], "radius": 28, "fill": 2852126720},
                {"kind": "fill", "rect": [1, 2, 3, 4], "radius": 28, "color": 603979775, "from": 0.25, "to": 1, "ms": 3750},
                {"kind": "text", "rect": [5, 6, 7, 8], "text": "Skip Intro", "weight": 500, "size": 15.48, "line": 20}],
                [], []]}"#,
        )
        .expect("parts");
        assert_eq!(parts.len(), 3);
        assert_eq!(parts[0].len(), 3);
        assert!(parts[1].is_empty());
        assert!(
            matches!(&parts[0][1], OverlayPiece::Fill(fill) if fill.ms == 3750.0 && !fill.grow)
        );
        assert!(matches!(
            &parts[0][2],
            OverlayPiece::Text {
                weight: 500,
                lines: 1,
                ..
            }
        ));
        assert!(
            parse_overlay(r#"{"parts": [[{"kind": "circle", "rect": [0, 0, 1, 1]}]]}"#).is_none()
        );
    }
}

/// The shell's drawing memory as one UTF-8 line (for `rust-shell stats`): the thread's shared device and text engine
/// counts, then each shell slot's surfaces and shadows. Writes at most `capacity` bytes to `out` and the full length to
/// `length`.
///
/// # Safety
/// `out` has `capacity` writable bytes (or is null with `capacity` 0); `length` is writable.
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
            "{contexts} drawing contexts on {devices} device(s) ever made, {engines} text engine(s), {live} surfaces {} KiB live in all; {}; {}; {}",
            bytes / 1024,
            line("bar", ui::win::topbar::with("bar memory", |v| Ok(v.memory()))),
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
