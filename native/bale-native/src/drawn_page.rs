use std::cell::RefCell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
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
use ui::win::home_sections::{self, HomeSectionsView};
use ui::win::landing::{self, LandingView};
use ui::win::ms_since_process_start;
use ui::win::over_page;
#[cfg(feature = "debug-probes")]
use ui::win::picture_workers;
use ui::win::player::{self as player_layer, PlayerView};
use ui::win::profiles::{self, ProfilesView};
use ui::win::settings::{self, SettingsView};
use ui::win::shell::{self, ShellView};
use ui::win::signin::{self, SignInView};
use windows::UI::Composition::{Compositor, ContainerVisual};
use windows_core::{HRESULT, Result};
use windows_numerics::Vector3;

use crate::app_log;
use crate::{Reply, pages};

pub const E_UNEXPECTED: i32 = 0x8000_FFFF_u32 as i32;
pub const E_INVALIDARG: i32 = 0x8007_0057_u32 as i32;
#[cfg(feature = "debug-probes")]
const E_NOTIMPL: i32 = 0x8000_4001_u32 as i32;
/// The handle's page is closed.
pub const E_HANDLE: i32 = 0x8007_0006_u32 as i32;
/// Another page is open: there is one at a time.
const E_ILLEGAL_STATE: i32 = 0x8000_000E_u32 as i32;

/// How many of the newest keys' times are kept.
#[cfg(feature = "debug-probes")]
const KEY_TIMES: usize = 1000;

/// Which page a handle is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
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

    pub fn place(self) -> Place {
        match self {
            Self::Shell => Place::Shell,
            _ => Place::Page,
        }
    }
}

/// Where a page is on screen: one at each at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Page,
    /// Over a page, which has the rest of the window.
    Shell,
}

pub struct Open {
    pub handle: u64,
    pub kind: Kind,
    /// The page's parent visual, inside the host's container: it turns the page's physical pixels into the host's units.
    root: ContainerVisual,
    pub container: ContainerVisual,
    /// Over what the page draws, for its bar.
    pub bar: ContainerVisual,
    /// Over both, for what stands in the page's place.
    pub over: ContainerVisual,
    /// What is drawn stays when the page closes, for the fade that takes it off the screen.
    leave_visual: bool,
    /// Physical pixels to the host's unit, and the folder with `Fonts`: the host's text fields are drawn with them.
    pub scale: f32,
    pub assets: std::path::PathBuf,
    /// Keys whose press a text field took: their release is the field's too.
    field_keys: std::collections::HashSet<i32>,
    gate: HoldGate,
    presses: Presses,
    /// How long the opening took.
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
            app_log::failed("the host's container", &error);
        }
    }
}

/// The calling thread's pages, and how many there have been.
#[derive(Default)]
pub struct State {
    pub open: Option<Open>,
    shell: Option<Open>,
    opened: u64,
    #[cfg(feature = "debug-probes")]
    closed: u64,
}

impl State {
    pub fn at(&mut self, place: Place) -> &mut Option<Open> {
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

/// Err: an HRESULT.
pub type Done<T = ()> = std::result::Result<T, i32>;

pub fn hresult(error: windows_core::Error) -> i32 {
    error.code().0
}

thread_local! {
    pub static STATE: RefCell<State> = RefCell::default();
}

/// Runs something of what is on screen at `place`. A panic ends here, and closes that.
pub fn guard_at<T>(place: Place, what: &str, work: impl FnOnce() -> Done<T>) -> Done<T> {
    catch_unwind(AssertUnwindSafe(work)).unwrap_or_else(|_| {
        app_log::failure(&format!("{what} panicked"));
        let _ = catch_unwind(|| close_at(place));
        Err(E_UNEXPECTED)
    })
}

/// Runs `work` on the state of `handle`'s page, if that is still there. A panic closes the page.
pub fn page<T>(handle: u64, what: &str, work: impl FnOnce(&mut Open) -> Done<T>) -> Done<T> {
    guard_at(place_of(handle), what, || {
        STATE.with_borrow_mut(|state| match state.of(handle) {
            Some(open) if open.kind.installed() => work(open),
            _ => Err(E_HANDLE),
        })
    })
}

fn place_of(handle: u64) -> Place {
    let place = STATE.with_borrow_mut(|state| Some(state.of(handle)?.kind.place()));
    place.unwrap_or(Place::Page)
}

pub fn close_at(place: Place) {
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
        pages::off_screen(open.handle);
    }
}

/// `leaves_visual`: what is drawn stays.
pub fn uninstall_page(leaves_visual: bool) {
    // The page's text fields go with it, first: their system parts call back.
    ui::win::entry::set_hooks(None);
    if leaves_visual {
        ui::win::fields::leave();
    } else {
        ui::win::fields::uninstall();
    }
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
pub fn pixels(width: f32, height: f32, scale: f32) -> Option<(f32, f32)> {
    let size = ((width * scale).round(), (height * scale).round());
    // Also false for NaN and infinities.
    let sane = |v: f32| (1.0..=16_384.0).contains(&v);
    (sane(size.0) && sane(size.1) && (0.1..=16.0).contains(&scale)).then_some(size)
}

pub fn to_host_units(root: &ContainerVisual, scale: f32) -> Result<()> {
    root.SetScale(Vector3 {
        X: 1.0 / scale,
        Y: 1.0 / scale,
        Z: 1.0,
    })
}

/// What a page's constructor gets.
pub struct Host<'a> {
    pub compositor: Compositor,
    pub root: ContainerVisual,
    /// The container that `root` lies in, under the fields of the page.
    pub over: ContainerVisual,
    pub size: (f32, f32),
    pub assets: &'a Path,
    /// The handle the page will have.
    pub handle: u64,
}

/// Opens a page that `make` draws in the accent of the viewer who is here, and gives its handle.
pub fn open_drawn(
    ground: &Ground,
    place: Place,
    make: impl FnOnce(&Host) -> Result<Kind>,
) -> Done<u64> {
    guard_at(place, "open", || {
        let handle = open_on(ground, place, make).map_err(hresult)?;
        if let Some(argb) = pages::highlight() {
            set_accent(handle, argb);
        }
        Ok(handle)
    })
}

/// Where a page opens.
pub struct Ground<'a> {
    pub compositor: Compositor,
    pub container: ContainerVisual,
    /// In physical pixels, of which the host's unit has `scale`.
    pub size: (f32, f32),
    pub scale: f32,
    pub assets: &'a Path,
}

/// Opens a page that `make` draws, and gives its handle.
pub fn open_on(
    ground: &Ground,
    place: Place,
    make: impl FnOnce(&Host) -> Result<Kind>,
) -> Result<u64> {
    let open = STATE.with_borrow_mut(|state| state.at(place).as_ref().map(|open| open.kind));
    if let Some(kind) = open {
        if kind.installed() {
            return Err(HRESULT(E_ILLEGAL_STATE).into());
        }
        // A panic ended that page.
        close_at(place);
    }
    open_in(ground, make).inspect_err(|error| {
        // make can install the renderer before attachment fails. Nobody gets a handle.
        close_at(place);
        app_log::failed("no page", error);
    })
}

fn open_in(ground: &Ground, make: impl FnOnce(&Host) -> Result<Kind>) -> Result<u64> {
    let (size, scale) = (ground.size, ground.scale);
    let (compositor, container) = (ground.compositor.clone(), ground.container.clone());
    #[cfg(feature = "debug-probes")]
    let started = Instant::now();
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
            open_ms: started.elapsed().as_secs_f32() * 1000.0,
            #[cfg(feature = "debug-probes")]
            key_ms: Vec::new(),
        });
        Ok(handle)
    })
}

/// The viewer pressed a key, holds it or let it go.
pub fn key(handle: u64, press: Press) -> Done<Reply> {
    match key_reply(handle, press) {
        // What is above a page isn't the program's.
        Ok(Reply::LeaveUp) if pages::go_above(handle) => Ok(Reply::Handled),
        reply => reply,
    }
}

fn key_reply(handle: u64, press: Press) -> Done<Reply> {
    let Press {
        key,
        is_down,
        is_repeat,
    } = press;
    if let Some(reply) = pages::key_of_back(handle, key, is_down, is_repeat) {
        return Ok(reply);
    }
    if let Some(reply) = pages::key_over_page(handle, key, is_down, is_repeat) {
        return Ok(reply);
    }
    // A text field with focus gets each key first, outside the page's borrow: the system calls back.
    let place = place_of(handle);
    let has_field = place == Place::Page && ui::win::entry::active().is_some();
    if is_down && has_field && page(handle, "key", |_| Ok(())).is_ok() {
        let taken = guard_at(Place::Page, "field key", || {
            Ok(ui::win::entry::key(key, is_repeat) != ui::win::entry::Key::NotText)
        });
        if taken == Ok(true) {
            return page(handle, "key", |open| {
                open.field_keys.insert(key);
                Ok(Reply::Handled)
            });
        }
    }
    if place == Place::Page && pages::key_of_page(press) {
        return Ok(Reply::Handled);
    }
    if is_down && let Some(reply) = pages::key_beside(handle, key, is_repeat) {
        return Ok(reply);
    }
    if is_down && Action::from_key(key).is_some_and(Action::is_direction) {
        pages::direction_pressed(handle);
    }
    let reply = drawn_page_key(handle, press);
    match (reply, Action::from_key(key)) {
        (Ok(Reply::LeaveUp | Reply::LeaveBack), Some(action)) if pages::leave(handle, action) => {
            Ok(Reply::Handled)
        }
        _ => reply,
    }
}

fn drawn_page_key(handle: u64, press: Press) -> Done<Reply> {
    let Press {
        key,
        is_down,
        is_repeat,
    } = press;
    page(handle, "key", |open| {
        if !is_down && open.field_keys.remove(&key) {
            return Ok(Reply::Handled);
        }
        if matches!(open.kind, Kind::Shell | Kind::Failed) {
            // Its keys act as they go down, and the state had them.
            return Ok(Reply::NotHandled);
        }
        if open.kind == Kind::Calendar {
            match calendar::with("key", |view| Ok(view.key(press))) {
                Some(true) => {
                    // What began on the page ends with the release, wherever that goes.
                    if !is_down {
                        open.presses.accept(key, false, false);
                    }
                    return Ok(Reply::Handled);
                }
                Some(false) => {}
                None => return Err(E_UNEXPECTED),
            }
        }
        if card_key(open.kind, key, is_down, is_repeat) {
            return Ok(Reply::Handled);
        }
        let Some(action) = Action::from_key(key) else {
            return Ok(Reply::NotHandled);
        };
        let now = ms_since_process_start() as u64;
        if !open.presses.accept(key, is_down, is_repeat)
            || !open.gate.accept(action, is_repeat, now)
        {
            return Ok(Reply::Handled);
        }
        #[cfg(feature = "debug-probes")]
        let started = Instant::now();
        let (_changed, result) = match open.kind {
            Kind::Grid => match grid::with("key", |view| view.input(action)) {
                Some(moved) => (moved != Move::Nothing, grid_reply(moved)),
                None => return Err(E_UNEXPECTED),
            },
            Kind::Landing => match landing::with("key", |view| view.input(action)) {
                Some(moved) => (moved != LandingMove::Nothing, landing_reply(moved)),
                None => return Err(E_UNEXPECTED),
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
                None => return Err(E_UNEXPECTED),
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
                None => return Err(E_UNEXPECTED),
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
                None => return Err(E_UNEXPECTED),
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
                None => return Err(E_UNEXPECTED),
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
                None => return Err(E_UNEXPECTED),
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
                None => return Err(E_UNEXPECTED),
            },
            Kind::HomeSections => match home_sections::with("key", |view| view.input(action)) {
                Some(moved) => (
                    moved != SectionsMove::Nothing,
                    match moved {
                        SectionsMove::LeaveUp => Reply::LeaveUp,
                        _ => Reply::Handled,
                    },
                ),
                None => return Err(E_UNEXPECTED),
            },
            Kind::Shell | Kind::Failed => return Ok(Reply::NotHandled),
            Kind::Pictures => match avatars::with("key", |view| view.input(action)) {
                Some(moved) => (
                    moved != PicturesMove::Nothing,
                    match moved {
                        PicturesMove::Back => Reply::LeaveBack,
                        PicturesMove::LeaveUp => Reply::LeaveUp,
                        _ => Reply::Handled,
                    },
                ),
                None => return Err(E_UNEXPECTED),
            },
        };
        #[cfg(feature = "debug-probes")]
        if _changed {
            if open.key_ms.len() == KEY_TIMES {
                open.key_ms.remove(0);
            }
            open.key_ms.push(started.elapsed().as_secs_f32() * 1000.0);
        }
        Ok(result)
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
pub trait Common {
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
pub fn either(open: &Open, what: &str, work: impl Fn(&mut dyn Common) -> Result<()>) -> Done {
    let done = match open.kind {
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
    done.ok_or(E_UNEXPECTED)
}

/// The window's focus came to the page or left it.
pub fn focus(handle: u64, is_focused: bool) -> Done {
    if pages::host_focus(handle, is_focused) {
        return page(handle, "focus", |_| Ok(()));
    }
    page(handle, "focus", |open| {
        either(open, "focus", |view| view.set_active(is_focused))
    })
}

/// The accent of the viewer who is here (0xAARRGGBB, made opaque), or high contrast's colour: the page draws its focus and marks
/// with it from now on. Until the first call a page uses `color::ACCENT_FALLBACK`.
pub fn set_accent(handle: u64, argb: u32) {
    _ = page(handle, "accent", |open| {
        either(open, "accent", |view| view.set_accent(argb))
    });
}

/// The same for everything that is open, the player's layer too.
pub fn set_highlight(argb: u32) {
    let handles = STATE.with_borrow(|state| {
        let open = [&state.open, &state.shell].into_iter().flatten();
        open.map(|open| open.handle).collect::<Vec<_>>()
    });
    for handle in handles {
        set_accent(handle, argb);
    }
}

/// The place of the page has this size in units, of which each is `scale` pixels.
pub fn resize(handle: u64, (width, height): (f32, f32), scale: f32) -> Done {
    let done = page(handle, "resize", |open| {
        let size = pixels(width, height, scale).ok_or(E_INVALIDARG)?;
        to_host_units(&open.root, scale).map_err(hresult)?;
        open.scale = scale;
        ui::win::fields::with("resize", |layer| layer.set_scale(scale));
        if open.kind.place() == Place::Page {
            backbar::resize(&open.bar, size);
            over_page::resize(size);
        }
        either(open, "resize", |view| view.resize(size))
    });
    pages::resized(handle);
    done
}

/// The app is being suspended: gives back what the driver caches.
pub fn suspend(handle: u64) {
    pages::app_power(handle, false);
    _ = page(handle, "suspend", |open| {
        either(open, "suspend", |view| {
            view.trim();
            Ok(())
        })
    });
}

/// The app is back: the page draws itself again if its graphics device went meanwhile.
pub fn resume(handle: u64) {
    pages::app_power(handle, true);
    _ = page(handle, "resume", |open| {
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
    });
}

/// Pictures from the disk that a returning page shows are still being decoded or uploaded.
pub fn is_artwork_pending(handle: u64) -> bool {
    let is_pending = page(handle, "return artwork", |open| {
        let pending = match open.kind {
            Kind::Landing => landing::with("return artwork", |v| Ok(v.artwork_pending())),
            Kind::Grid => grid::with("return artwork", |v| Ok(v.artwork_pending())),
            Kind::Detail => detail::with("return artwork", |v| Ok(v.artwork_pending())),
            _ => None,
        };
        let is_pending = pending == Some(true);
        if !is_pending {
            log::write(&format!("{:?} restore artwork ready", open.kind));
        }
        Ok(is_pending)
    });
    is_pending == Ok(true)
}

/// Puts the focus on the first button of a title's page, without a slide, for the debug server.
#[cfg(feature = "debug-probes")]
pub fn focus_first_action(handle: u64) {
    const WHAT: &str = "focus action";
    let focused = page(handle, WHAT, |open| {
        if open.kind != Kind::Detail {
            return Err(E_HANDLE);
        }
        detail::with(WHAT, |view| view.focus_action(0)).ok_or(E_UNEXPECTED)
    });
    if let Err(hresult) = focused {
        log::write(&format!("{WHAT} failed 0x{hresult:08X}"));
    }
}

/// The measurements, of what is open in the pages' place too.
#[cfg(feature = "debug-probes")]
pub fn stats_of_open() -> Value {
    stats(open_page_handle().unwrap_or_default())
}

#[cfg(feature = "debug-probes")]
fn open_page_handle() -> Option<u64> {
    STATE.with_borrow(|state| state.open.as_ref().map(|open| open.handle))
}

/// What is open in the pages' place, at rest, as Trueline screen JSON in epx from the screen's top left; or why it can't be had.
#[cfg(feature = "debug-probes")]
pub fn trueline_of_open() -> std::result::Result<String, String> {
    let handle = open_page_handle().ok_or("no Rust page is open")?;
    let found = page(handle, "trueline", |open| {
        let found = match open.kind {
            Kind::Shell | Kind::Failed => return Err(E_NOTIMPL),
            Kind::Grid => grid::with("trueline", |view| Ok(view.trueline())),
            Kind::Landing => landing::with("trueline", |view| Ok(view.trueline())),
            Kind::Detail => detail::with("trueline", |view| Ok(view.trueline())),
            Kind::Settings => settings::with("trueline", |view| Ok(view.trueline())),
            Kind::Profiles => profiles::with("trueline", |view| Ok(view.trueline())),
            Kind::SignIn => signin::with("trueline", |view| Ok(view.trueline())),
            Kind::Player => player_layer::with("trueline", |view| Ok(view.trueline())),
            Kind::Pictures => avatars::with("trueline", |view| Ok(view.trueline())),
            Kind::Calendar => calendar::with("trueline", |view| Ok(view.trueline())),
            Kind::HomeSections => home_sections::with("trueline", |view| Ok(view.trueline())),
        };
        found.ok_or(E_UNEXPECTED)
    });
    match found {
        Err(E_NOTIMPL) => Err("this Rust page has no Trueline export (Home)".to_owned()),
        Err(hr) => Err(format!("trueline failed (0x{hr:08X})")),
        Ok(Some(json)) => Ok(json),
        Ok(None) => Err("the page is not built yet".to_owned()),
    }
}

/// Closes the page. A second call, or a stale handle, does nothing. `leaves_visual`: what is drawn stays, for a fade; whoever
/// has the container drops it then. The player's never does.
pub fn close(handle: u64, leaves_visual: bool) {
    let place = place_of(handle);
    _ = guard_at(place, "close", || {
        let is_there = STATE.with_borrow_mut(|state| {
            let Some(open) = state.of(handle) else {
                return false;
            };
            open.leave_visual = leaves_visual && open.kind != Kind::Player;
            true
        });
        if is_there {
            close_at(place);
        }
        Ok(())
    });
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
            "over_page": open.map(|_| pages::over_page_stats()),
            "field": open.map(|open| pages::field_stats(open.scale)),
            "log": lines[lines.len().saturating_sub(128)..],
        })
    })
}

#[cfg(feature = "debug-probes")]
fn page_stats(open: &Open) -> Option<Value> {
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
            "request": at.request,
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
    None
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
