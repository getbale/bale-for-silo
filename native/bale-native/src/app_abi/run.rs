//! Runs the pages: gives each its events, and carries out what it says.

use std::any::Any;
use std::cell::RefCell;
use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use bale_app::back_bar::BackBar;
use bale_app::grid_page::saved::SavedLists;
use bale_app::host::{Attach, Look, Request, Told};
use bale_app::in_session;
use bale_app::over_page::OverPage;
use bale_app::overlays::Asked;
use bale_app::page::{Call, Event, Page, Step};
use bale_app::text_fields::Change;
use bale_core::abi_api::ApiSession;
use bale_core::abi_pictures;
use bale_core::api::{Api, ApiError, Stop};
use bale_core::catalog::address::Address;
use bale_core::catalog::title::Title;
use bale_core::lan_search::{LanSearch, Told as Nearby};
use bale_core::session_memory::Memory;
use bale_core::title_calls::TitleArguments;
use ui::input::Action;
use ui::log;
use ui::win::UiThread;
use windows::Win32::Foundation::E_FAIL;

use super::super::{Host, Kind, OK, Place, Reply, either, guard_at, page as drawn_page};
use super::above;
use super::fields::{self, Fields};
use super::follow::Followed;
use super::over_page::{self, Wanted};
use super::overlays;
use super::screens::{OverShell, Screen, View};
use super::timers::Waiting;
use super::window;

/// What the host is to do for the page on screen, as JSON.
pub type Requests = extern "C" fn(json: *const u8, length: usize);

/// Who hears what a page asks for.
#[derive(Clone, Copy)]
pub enum Hears {
    Host(Requests),
    /// The window that the page is in (`window.rs`).
    Window,
}

/// The thread the pages are on.
static UI: OnceLock<UiThread> = OnceLock::new();

thread_local! {
    static APPS: RefCell<Apps> = RefCell::default();
}

#[derive(Default)]
struct Apps {
    created: u64,
    pages: HashMap<u64, App>,
    saved: SavedLists,
    /// One at each [`Place`] at most.
    shown: Vec<Shown>,
}

impl Apps {
    fn shown(&mut self, app: u64) -> Option<&mut Shown> {
        self.shown.iter_mut().find(|shown| shown.app == app)
    }

    fn drawn(&mut self, handle: u64) -> Option<&mut Shown> {
        self.shown.iter_mut().find(|shown| shown.handle == handle)
    }
}

struct App {
    page: Box<dyn Running>,
    session: Arc<ApiSession>,
    /// Ends the reads that would outlive the page ([`Call::ends_with_the_page`]).
    stop: Arc<Stop>,
}

impl Drop for App {
    fn drop(&mut self) {
        self.stop.stop();
    }
}

/// A page on screen, for one visit.
pub(super) struct Shown {
    app: u64,
    pub(super) place: Place,
    /// The drawn page's, which no other visit has.
    handle: u64,
    /// Its own, unless the shell's is over it.
    pub(super) bar: Option<BackBar>,
    /// What stands over the page.
    pub(super) over: OverPage,
    /// It couldn't be drawn: `over` says so, and the page hears nothing of this visit.
    is_failed: bool,
    /// What the page last said of its focus.
    said: Option<Arc<Request>>,
    /// The host's part of the look, and which of the session's the page has with it.
    pub(super) colours: Look,
    look: u64,
    hears: Hears,
    /// Ends the visit's calls when it leaves.
    stop: Arc<Stop>,
    /// The same for the calls of each group ([`Call::group`]), which can end earlier.
    groups: HashMap<u8, Arc<Stop>>,
    timers: HashMap<u8, Waiting>,
    /// What the page follows on the server.
    followed: Option<Followed>,
    /// Looks for servers on the network.
    nearby: Option<LanSearch>,
    /// Counts the searches: what an earlier one still had to say counts for nothing.
    searches: u64,
    fields: Fields,
    pub(super) has_host_focus: bool,
    /// The viewer has left it, though it may still be fading out.
    pub(super) is_left: bool,
    /// The page's focus is beside what is drawn ([`Page::is_beside`]).
    is_beside: bool,
}

impl Shown {
    /// The page's focus is on its Back, or on a Retry over it.
    fn is_focus_elsewhere(&self) -> bool {
        self.over.has_focus() || self.bar.is_some_and(|bar| bar.has_focus())
    }
}

impl Drop for Shown {
    fn drop(&mut self) {
        self.stop.stop();
        for stop in self.groups.values() {
            stop.stop();
        }
    }
}

// ---- The pages, whatever they are

/// What every page is told alike.
pub enum Common {
    Open { attach: Box<Attach>, scale: f32 },
    Close,
    HostFocus(bool),
    TimeUp { timer: u8, ticket: u64 },
    Told(Told),
    Outdated,
}

impl<Drawn, C: Call> From<Common> for Event<Drawn, C> {
    fn from(event: Common) -> Self {
        match event {
            Common::Open { attach, scale } => Self::Open { attach, scale },
            Common::Close => Self::Close,
            Common::HostFocus(has_focus) => Self::HostFocus(has_focus),
            Common::TimeUp { timer, ticket } => Self::TimeUp { timer, ticket },
            Common::Told(told) => Self::Told(told),
            Common::Outdated => Self::Outdated,
        }
    }
}

/// A page of a kind that isn't known.
pub trait Running: Any {
    /// Draws it for the first time in this visit.
    fn install(&self, app: u64, host: &Host) -> windows_core::Result<Kind>;
    /// [`step`] for its kind.
    fn stepper(&self) -> fn(u64, Common);
    /// [`Page::direction_pressed`], and what follows.
    fn presser(&self) -> fn(u64);
    fn is_beside(&self) -> bool;
    fn takes_back(&self) -> bool;
    /// [`Page::key_beside`], and what follows. False: the page has no use for the key.
    fn beside(&self) -> fn(u64, Action) -> bool;
    /// [`Page::leave`], and what follows. False: the page is left.
    fn leaver(&self) -> fn(u64, Action) -> bool;
    /// [`Page::repeats_select`].
    fn repeats_select(&self) -> bool;
    /// [`Page::menu_beside`], and what follows. False: the page has no use for the key.
    fn menu_presser(&self) -> fn(u64) -> bool;
    /// [`Page::back_from_below`], and what follows. False: Back is not the page's.
    fn below(&self) -> fn(u64, bool) -> bool;
    /// Which drawn page it is.
    fn kind(&self) -> Kind;
    /// Puts the page's text fields where they are drawn.
    fn placer(&self) -> fn(u64);
    /// Where the card with focus is drawn.
    fn focused_art(&self) -> Option<[f32; 4]>;
    /// [`Page::speaks_once_left`].
    fn speaks_once_left(&self) -> bool;
    /// [`Page::own_bar`].
    fn own_bar(&self) -> Option<bool>;
    /// [`Page::starts_covered`].
    fn starts_covered(&self) -> bool;
    fn handed_title(&self, id: &str) -> Option<&Arc<Title>>;
    /// Where the drawn page draws what lies over the shell.
    fn set_over_shell(&self, place: Option<OverShell>) -> windows_core::Result<()>;
    #[cfg(feature = "debug-probes")]
    fn description(&self) -> String;
}

impl<P: Screen> Running for P {
    fn install(&self, app: u64, host: &Host) -> windows_core::Result<Kind> {
        let handle = host.handle;
        let says = Arc::new(move |event| drawn_page_says::<P>(app, handle, event));
        P::View::install(host, self.title(), says)?;
        Ok(P::View::KIND)
    }

    fn stepper(&self) -> fn(u64, Common) {
        |app, event| step::<P>(app, event.into())
    }

    fn presser(&self) -> fn(u64) {
        |app| update::<P>(app, Page::direction_pressed)
    }

    fn is_beside(&self) -> bool {
        Page::is_beside(self)
    }

    fn takes_back(&self) -> bool {
        Page::takes_back(self)
    }

    fn beside(&self) -> fn(u64, Action) -> bool {
        |app, key| take::<P>(app, |page| page.key_beside(key))
    }

    fn leaver(&self) -> fn(u64, Action) -> bool {
        |app, key| take::<P>(app, |page| page.leave(key))
    }

    fn repeats_select(&self) -> bool {
        Page::repeats_select(self)
    }

    fn menu_presser(&self) -> fn(u64) -> bool {
        |app| take::<P>(app, Page::menu_beside)
    }

    fn below(&self) -> fn(u64, bool) -> bool {
        |app, has_focus| take::<P>(app, |page| page.back_from_below(has_focus))
    }

    fn kind(&self) -> Kind {
        P::View::KIND
    }

    fn placer(&self) -> fn(u64) {
        place_fields::<P::View>
    }

    fn focused_art(&self) -> Option<[f32; 4]> {
        P::View::with("focused art", |view| Ok(view.focused_art())).flatten()
    }

    fn handed_title(&self, id: &str) -> Option<&Arc<Title>> {
        Page::handed_title(self, id)
    }

    fn speaks_once_left(&self) -> bool {
        Page::speaks_once_left(self)
    }

    fn own_bar(&self) -> Option<bool> {
        Page::own_bar(self)
    }

    fn starts_covered(&self) -> bool {
        Page::starts_covered(self)
    }

    fn set_over_shell(&self, place: Option<OverShell>) -> windows_core::Result<()> {
        // The drawn page logs why.
        P::View::with("over the shell", |view| view.set_over_shell(place))
            .ok_or_else(|| E_FAIL.into())
    }

    #[cfg(feature = "debug-probes")]
    fn description(&self) -> String {
        self.describe()
    }
}

/// Keeps a new page, and gives it its number. `make` gets what the saved lists share.
pub fn add(
    session: Arc<ApiSession>,
    make: impl FnOnce(&mut SavedLists) -> Box<dyn Running>,
) -> windows_core::Result<u64> {
    if UI.get().is_none() {
        _ = UI.set(UiThread::current()?);
    }
    Ok(APPS.with_borrow_mut(|apps| {
        apps.created += 1;
        let page = make(&mut apps.saved);
        let app = App {
            page,
            session,
            stop: Arc::default(),
        };
        apps.pages.insert(apps.created, app);
        apps.created
    }))
}

/// Ends a page for good, from any thread.
pub fn free(app: u64) {
    if let Some(ui) = UI.get() {
        ui.post(move || {
            let page = APPS.with_borrow_mut(|apps| apps.pages.remove(&app));
            drop(page);
        });
    }
}

/// `read` of a page; None when it isn't there.
pub fn with<T>(app: u64, read: impl FnOnce(&dyn Running) -> T) -> Option<T> {
    APPS.with_borrow(|apps| Some(read(&*apps.pages.get(&app)?.page)))
}

/// The page is drawn, as `handle`; or only that it couldn't be (`is_failed`).
pub fn on_screen(app: u64, place: Place, handle: u64, hears: Hears, is_failed: bool) {
    let over = if is_failed {
        OverPage::of_failure()
    } else if with(app, Running::starts_covered) == Some(true) {
        OverPage::of_start()
    } else {
        OverPage::default()
    };
    APPS.with_borrow_mut(|apps| {
        apps.shown.push(Shown {
            app,
            place,
            handle,
            bar: None,
            over,
            is_failed,
            said: None,
            colours: Look::default(),
            look: 0,
            hears,
            stop: Arc::default(),
            groups: HashMap::new(),
            timers: HashMap::new(),
            followed: None,
            nearby: None,
            searches: 0,
            fields: Fields::default(),
            has_host_focus: false,
            is_left: false,
            is_beside: false,
        });
    });
}

/// The viewer has left the page, which is on screen until the next one has faded in.
pub fn left(app: u64) {
    APPS.with_borrow_mut(|apps| {
        if let Some(shown) = apps.shown(app) {
            shown.is_left = true;
        }
    });
    overlays::page_left(app);
}

/// The drawn page is gone.
pub fn off_screen(handle: u64) {
    let shown = APPS.with_borrow_mut(|apps| {
        let place = apps.shown.iter().position(|shown| shown.handle == handle)?;
        Some(apps.shown.swap_remove(place))
    });
    if let Some(shown) = shown {
        overlays::page_left(shown.app);
        if !shown.is_failed {
            tell(shown.app, Common::Close);
        }
    }
}

/// The host's focus came to the drawn page or left it. False: it isn't one of these pages.
pub fn host_focus(handle: u64, has_focus: bool) -> bool {
    let Some(app) = app_of(handle) else {
        return false;
    };
    let had_focus = shown(app, |shown| {
        std::mem::replace(&mut shown.has_host_focus, has_focus)
    });
    guarded(app, || {
        if had_focus != Some(has_focus) && above::takes_focus_of_host(app, has_focus) {
            return;
        }
        let was_above = has_focus && above::leave_back(app);
        if has_focus && over_page::holds_focus(app) {
            over_page::draw(app);
            return;
        }
        let was_over = has_focus && over_page::gives_focus_back(app);
        focus_moved(app, has_focus);
        if was_above || was_over {
            repeat_focus(app);
        }
    });
    true
}

/// The page itself has the focus now, or hasn't any more: the host's is elsewhere, on the page's Back or on a Retry over it.
pub fn focus_moved(app: u64, has_focus: bool) {
    over_page::draw(app);
    if let Some(handle) = handle_of(app) {
        show_focus(handle);
        tell(app, Common::HostFocus(has_focus));
    }
}

/// The viewer presses a direction on the drawn page, which gets the key after this.
pub fn direction_pressed(handle: u64) {
    if let Some((app, press)) = of_drawn(handle, Running::presser) {
        guarded(app, || press(app));
    }
}

/// The keys that open a menu, which no [`Action`] stands for: `Application` and `GamepadMenu`.
const MENU_KEYS: [i32; 2] = [93, 207];

/// A press while the page's focus is beside what is drawn, or Back that the page takes first. None: the drawn page gets the
/// key.
pub fn key_beside(handle: u64, key: i32, is_repeat: bool) -> Option<Reply> {
    let action = Action::from_key(key);
    let is_back = action == Some(Action::Back);
    let read = |page: &dyn Running| {
        let is_beside = page.is_beside();
        let takes = is_beside || (is_back && page.takes_back());
        takes.then(|| {
            (
                is_beside,
                page.repeats_select(),
                page.beside(),
                page.menu_presser(),
            )
        })
    };
    let (app, takes) = of_drawn(handle, read)?;
    let (is_beside, repeats_select, press, press_menu) = takes?;
    let Some(action) = action else {
        let is_taken = MENU_KEYS.contains(&key) && is_taken(app, || press_menu(app));
        return Some(if is_taken {
            Reply::Handled
        } else {
            Reply::NotHandled
        });
    };
    // A Back that is held is over once the page has gone back.
    let is_over = match action {
        Action::Select => !repeats_select,
        Action::Back => !is_beside,
        _ => false,
    };
    if is_repeat && is_over {
        return Some(Reply::Handled);
    }
    Some(match action {
        _ if is_taken(app, || press(app, action)) => Reply::Handled,
        Action::Up => Reply::LeaveUp,
        Action::Back => Reply::LeaveBack,
        _ => Reply::NotHandled,
    })
}

/// Back without a key, or one that the page under this one had no use for. False: nothing was done. `has_focus`: the
/// host's focus is on it.
pub fn back(app: u64, is_first: bool, has_focus: bool) -> bool {
    let read = |page: &dyn Running| (page.takes_back(), page.beside(), page.below());
    let Some((takes, press, below)) = with(app, read) else {
        return false;
    };
    if is_first {
        return takes && is_taken(app, || press(app, Action::Back));
    }
    is_taken(app, || below(app, has_focus))
}

/// The drawn page has no more use for Up or Back. True: the page had.
pub fn leave(handle: u64, action: Action) -> bool {
    of_drawn(handle, Running::leaver)
        .is_some_and(|(app, leave)| is_taken(app, || leave(app, action)))
}

fn is_taken(app: u64, press: impl FnOnce() -> bool) -> bool {
    let mut is_taken = false;
    guarded(app, || is_taken = press());
    is_taken
}

/// Runs something of a page's. A panic closes that page alone, if it is on screen.
pub fn guarded(app: u64, work: impl FnOnce()) -> i32 {
    let place = with(app, Running::kind).map_or(Place::Page, Kind::place);
    guard_at(place, "app page", || {
        work();
        OK
    })
}

/// The drawn page has another size, and its text fields other places.
pub fn resized(handle: u64) {
    if let Some((app, place)) = of_drawn(handle, Running::placer) {
        place(app);
    }
}

/// The page that is drawn as `handle`.
pub fn app_of(handle: u64) -> Option<u64> {
    APPS.with_borrow_mut(|apps| Some(apps.drawn(handle)?.app))
}

/// The same, with what `read` gives of it.
fn of_drawn<T>(handle: u64, read: impl FnOnce(&dyn Running) -> T) -> Option<(u64, T)> {
    let app = app_of(handle)?;
    Some((app, with(app, read)?))
}

/// The drawn page shows its focus while the host's is on the page, and the page's isn't beside it.
fn show_focus(handle: u64) {
    let is_active = APPS.with_borrow_mut(|apps| {
        let shown = apps.drawn(handle)?;
        let is_elsewhere = shown.is_focus_elsewhere();
        Some(shown.has_host_focus && !shown.is_beside && !is_elsewhere)
    });
    if let Some(is_active) = is_active {
        drawn_page(handle, "focus", |open| {
            either(open, "focus", |view| view.set_active(is_active))
        });
    }
}

/// `read` of a page's visit; None when it isn't on screen.
pub fn shown<T>(app: u64, read: impl FnOnce(&mut Shown) -> T) -> Option<T> {
    APPS.with_borrow_mut(|apps| apps.shown(app).map(read))
}

/// The page on screen that is meant.
pub fn first_shown(is_meant: impl Fn(&Shown) -> bool) -> Option<u64> {
    APPS.with_borrow(|apps| {
        let shown = apps.shown.iter().find(|shown| is_meant(shown))?;
        Some(shown.app)
    })
}

/// The host's focus is on the page or its bar.
pub fn has_host_focus(app: u64) -> bool {
    shown(app, |shown| shown.has_host_focus) == Some(true)
}

/// The page is on screen, but couldn't be drawn.
pub fn is_failed(app: u64) -> bool {
    shown(app, |shown| shown.is_failed) == Some(true)
}

/// The drawn page's handle while `app` is on screen.
fn handle_of(app: u64) -> Option<u64> {
    shown(app, |shown| (!shown.is_failed).then_some(shown.handle)).flatten()
}

// ---- Events in, steps out

/// Gives a page an event that all pages know.
pub fn tell(app: u64, event: Common) {
    if let Some(step) = with(app, Running::stepper) {
        step(app, event);
    }
}

fn step<P: Screen>(app: u64, event: Event<P::Drawn, P::Call>) {
    update::<P>(app, |page| page.step(event));
}

/// Changes a page, and carries out what follows. The answers that the session has already come right after that, before
/// anything of it is on screen.
fn update<P: Screen>(app: u64, change: impl FnOnce(&mut P) -> Vec<Step<P::Draw, P::Call>>) {
    take::<P>(app, |page| Some(change(page)));
}

/// [`update`], unless `change` does nothing: then it is false.
fn take<P: Screen>(
    app: u64,
    change: impl FnOnce(&mut P) -> Option<Vec<Step<P::Draw, P::Call>>>,
) -> bool {
    let steps = APPS.with_borrow_mut(|apps| {
        let App { page, session, .. } = apps.pages.get_mut(&app)?;
        let page: &mut dyn Any = &mut **page;
        let page = page.downcast_mut::<P>()?;
        page.clock(unix_now());
        page.title_changes(session.memory.titles.changes());
        change(page)
    });
    let Some(steps) = steps else {
        return false;
    };
    let mut known = Vec::new();
    for step in steps {
        match step {
            Step::Call(call) => match at_hand(app, &call) {
                Some(answer) => known.push((call, Ok(answer))),
                None => work::<P>(app, handle_of(app), call),
            },
            step => carry_out::<P>(app, step),
        }
    }
    settle::<P>(app);
    for (call, answer) in known {
        step::<P>(app, Event::Answered { call, answer });
    }
    true
}

/// What follows from what the page is now, whatever changed it: where its fields are, and who shows the focus.
fn settle<P: Screen>(app: u64) {
    let Some(handle) = handle_of(app) else {
        return;
    };
    place_fields::<P::View>(app);
    let is_beside = with(app, Running::is_beside).unwrap_or_default();
    let was_beside = shown(app, |shown| {
        std::mem::replace(&mut shown.is_beside, is_beside)
    });
    if was_beside.is_some_and(|was_beside| was_beside != is_beside) {
        show_focus(handle);
    }
}

fn place_fields<V: View>(app: u64) {
    if shown(app, |shown| shown.fields.is_empty()) != Some(false) {
        return;
    }
    fields::place::<V>(|place| _ = shown(app, |shown| place(&mut shown.fields)));
}

fn at_hand<C: Call>(app: u64, call: &C) -> Option<C::Answer> {
    let session = call.may_be_at_hand().then(|| session_of(app))??;
    session.at_hand(|api| call.at_hand(api, &session.memory))
}

fn unix_now() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |since| since.as_secs().cast_signed())
}

/// [`step`] for the thread's own calls: a panic ends the page alone.
fn step_later<P: Screen>(app: u64, event: Event<P::Drawn, P::Call>) {
    guarded(app, || step::<P>(app, event));
}

fn carry_out<P: Screen>(app: u64, step: Step<P::Draw, P::Call>) {
    match (step, handle_of(app)) {
        // `update` makes them.
        (Step::Call(_), _) => {}
        (Step::End(group), Some(_)) => end(app, group),
        // Also while the page is covered: another one is on screen then.
        (Step::Ask(Request::LookRead), _) => look_was_read(app),
        (Step::Fields(change), Some(handle)) => change_fields::<P>(app, handle, change),
        (Step::Draw(draw), Some(_)) => _ = P::View::with("app page", |view| P::draw(view, draw)),
        (Step::Pictures(pictures), Some(handle)) => {
            for (key, address) in pictures {
                picture::<P::View>(handle, key, address.as_ref());
            }
        }
        (
            Step::Wait {
                timer,
                ticket,
                after,
            },
            Some(_),
        ) => wait(app, timer, ticket, after),
        (Step::ReadAhead(title), Some(_)) => read_ahead(app, title),
        (Step::Follow(profile), Some(handle)) => follow(app, handle, profile),
        (Step::Ask(Request::FindServers { on }), Some(handle)) => find_servers(app, handle, on),
        (Step::Ask(Request::BackButton { shown }), Some(_)) => above::show_back(app, shown),
        (Step::Ask(Request::FocusAbove), Some(handle)) => go_above(app, handle),
        (Step::Ask(request), Some(handle)) => {
            match Wanted::of(request).map_err(|request| Asked::of(*request)) {
                Ok(wanted) => show_over(app, handle, wanted),
                Err(Ok(asked)) => ask_layer(app, handle, asked),
                Err(Err(request)) => ask(app, handle, *request),
            }
        }
        (_, None) => {}
    }
}

fn change_fields<P: Screen>(app: u64, handle: u64, change: Change) {
    if let Change::Define(list) = &change {
        shown(app, |shown| shown.fields.set(list.clone()));
    }
    // The editor posts what it tells: it is never inside a call to the DLL.
    fields::change(handle, change, move |notice| {
        if handle_of(app) == Some(handle) {
            step_later::<P>(app, Event::Field(notice));
        }
    });
}

/// The drawn page says something. It is never inside a call to the DLL.
fn drawn_page_says<P: Screen>(app: u64, handle: u64, event: P::Drawn) {
    if handle_of(app) == Some(handle) {
        let place = P::View::place(&event);
        step_later::<P>(app, Event::Drawn { event, place });
    }
}

// ---- The server

/// Makes a call on a thread of its own, and gives the page the answer: in the visit that asked, or whenever it comes when
/// the call outlives the visit.
fn work<P: Screen>(app: u64, visit: Option<u64>, call: P::Call) {
    let outlives = call.outlives_the_visit();
    if visit.is_none() && !outlives {
        return;
    }
    let stop = if !outlives {
        stop_of(app, call.group())
    } else if call.ends_with_the_page() {
        page_stop(app)
    } else {
        Arc::default()
    };
    let (Some(session), Some(ui)) = (session_of(app), UI.get().cloned()) else {
        return;
    };
    let name = call.name();
    let write = call.begin_write(&session.memory.titles);
    let run = move || {
        let run = || {
            if let Some(write) = &write {
                write.wait_for_turn();
            }
            call.prepare(&session.memory);
            session.with_login(&stop, |api| make(&call, api, &session.memory))
        };
        let answer = catch_unwind(AssertUnwindSafe(run)).unwrap_or(Err(ApiError::Unreadable));
        // It is over before the page hears of it.
        drop(write);
        if stop.is_stopped() {
            return;
        }
        let report = match &answer {
            Ok(answer) => call.report(answer),
            Err(error) => Some(kind_of(error)),
        };
        if let Some(report) = report {
            log::write(&format!("{name}: {report}"));
        }
        ui.post(move || {
            // It may have been ended while this was on its way to the thread.
            if !stop.is_stopped() && (outlives || handle_of(app) == visit) {
                step_later::<P>(app, Event::Answered { call, answer });
            }
        });
    };
    if let Err(error) = on_a_thread(run) {
        // The page keeps its skeleton. Out of threads, the app has other troubles.
        log::write(&format!("{name}: no thread: {error}"));
    }
}

/// What ends a call that is about to be made: its group's end, or the visit's.
fn stop_of(app: u64, group: Option<u8>) -> Arc<Stop> {
    let stop = shown(app, |shown| match group {
        Some(group) => Arc::clone(shown.groups.entry(group).or_default()),
        None => Arc::clone(&shown.stop),
    });
    stop.unwrap_or_default()
}

/// What ends a call with its page.
fn page_stop(app: u64) -> Arc<Stop> {
    APPS.with_borrow(|apps| {
        let page = apps.pages.get(&app);
        page.map(|page| Arc::clone(&page.stop)).unwrap_or_default()
    })
}

/// Ends the calls of a group that are on their way.
fn end(app: u64, group: u8) {
    if let Some(stop) = shown(app, |shown| shown.groups.remove(&group)).flatten() {
        stop.stop();
    }
}

/// Reads what a title's page starts with, whether or not this page stays. The title's own page tells what goes wrong.
fn read_ahead(app: u64, title: TitleArguments) {
    let Some(session) = session_of(app) else {
        return;
    };
    let run = move || {
        let titles = &session.memory.titles;
        _ = session.with_login(&Stop::default(), |api| titles.read_page_ahead(api, &title));
    };
    _ = on_a_thread(run);
}

pub fn session_of(app: u64) -> Option<Arc<ApiSession>> {
    APPS.with_borrow(|apps| Some(Arc::clone(&apps.pages.get(&app)?.session)))
}

/// One for each call: it waits for the server most of the time.
fn on_a_thread(run: impl FnOnce() + Send + 'static) -> std::io::Result<()> {
    let thread = std::thread::Builder::new().name("bale-app".into());
    thread.spawn(run).map(drop)
}

fn make<C: Call>(call: &C, api: Api, memory: &Memory) -> Result<C::Answer, ApiError> {
    #[cfg(feature = "debug-probes")]
    if let Some(is_empty) = fault::takes(call.name()) {
        let empty = call.empty_answer().filter(|_| is_empty);
        return empty.ok_or(ApiError::NoAnswer(bale_core::http_request::Failure::Other));
    }
    call.make(api, memory)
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

/// Calls that are not to reach the server, for the debug server.
#[cfg(feature = "debug-probes")]
pub mod fault {
    use std::sync::{Mutex, PoisonError};

    /// The name of a call, and whether its answer is an empty one.
    static NEXT: Mutex<Option<(String, bool)>> = Mutex::new(None);

    /// The next call with this [name](bale_app::page::Call::name) gets no answer, or an empty one.
    pub fn arm(name: String, is_empty: bool) {
        *NEXT.lock().unwrap_or_else(PoisonError::into_inner) = Some((name, is_empty));
    }

    pub fn takes(name: &str) -> Option<bool> {
        let mut next = NEXT.lock().unwrap_or_else(PoisonError::into_inner);
        next.take_if(|(armed, _)| armed == name)
            .map(|(_, is_empty)| is_empty)
    }
}

/// Follows what changes for a profile until the visit ends.
fn follow(app: u64, handle: u64, profile: String) {
    let (Some(session), Some(ui)) = (session_of(app), UI.get().cloned()) else {
        return;
    };
    let outdated = Arc::new(move || {
        ui.post(move || {
            if handle_of(app) == Some(handle) {
                guarded(app, || tell(app, Common::Outdated));
            }
        });
    });
    let followed = Followed::start(session, profile, outdated);
    shown(app, |shown| shown.followed = Some(followed));
}

/// The app is being suspended, or it is back: nothing is followed in between.
pub fn app_power(handle: u64, is_on: bool) {
    APPS.with_borrow_mut(|apps| {
        if let Some(followed) = apps.drawn(handle).and_then(|shown| shown.followed.as_mut()) {
            followed.set_power(is_on);
        }
    });
}

/// Looks for servers on the network until the visit ends, or the page wants no more of them.
fn find_servers(app: u64, handle: u64, on: bool) {
    let search = shown(app, |shown| {
        shown.nearby = None;
        shown.searches += 1;
        on.then_some(shown.searches)
    });
    let (Some(search), Some(ui)) = (search.flatten(), UI.get().cloned()) else {
        return;
    };
    let is_on = move |shown: &Shown| shown.handle == handle && shown.searches == search;
    let started = LanSearch::start(move |told| match told {
        Nearby::Note(note) => log::write(&note),
        Nearby::Servers(servers) => ui.post(move || {
            if shown(app, |shown| is_on(shown)) == Some(true) {
                guarded(app, || {
                    tell(app, Common::Told(Told::ServersFound { servers }));
                });
            }
        }),
    });
    match started {
        Ok(started) => {
            shown(app, |shown| {
                if is_on(shown) {
                    shown.nearby = Some(started);
                }
            });
        }
        Err(error) => log::write(&format!("LAN browse: no thread: {error}")),
    }
}

// ---- What the pages of a session share

/// The page is about to open: what the host said is completed with what the session knows.
pub fn complete(app: u64, attach: &mut Attach) {
    let Some(session) = session_of(app) else {
        return;
    };
    in_session::complete(attach, &session);
    let version = session.memory.look.version();
    shown(app, |shown| {
        shown.colours = attach.look.clone();
        shown.look = version;
    });
}

/// The host has other colours for the page, whose badges and ratings are the session's.
pub fn complete_look(app: u64, look: &mut Look) {
    let Some(session) = session_of(app) else {
        return;
    };
    let version = in_session::complete_look(look, &session);
    shown(app, |shown| {
        shown.colours = look.clone();
        shown.look = version;
    });
}

/// The badges or the ratings of a page's session were read: every page of that session gets them, if they are others.
fn look_was_read(app: u64) {
    let (Some(session), Some(ui)) = (session_of(app), UI.get()) else {
        return;
    };
    ui.post(move || {
        let version = session.memory.look.version();
        let pages = APPS.with_borrow(|apps| -> Vec<_> {
            let is_of_session = |app: &u64| {
                let page = apps.pages.get(app);
                page.is_some_and(|page| page.session.id() == session.id())
            };
            let shown = apps.shown.iter().filter(|shown| shown.look != version);
            let pages = shown.map(|shown| (shown.app, shown.colours.clone()));
            pages.filter(|(app, _)| is_of_session(app)).collect()
        });
        for (app, mut look) in pages {
            complete_look(app, &mut look);
            guarded(app, || tell(app, Common::Told(Told::Look(Box::new(look)))));
        }
    });
}

// ---- Pictures

/// Gets a picture for the drawn page: at once from the disk, else later.
fn picture<V: View>(handle: u64, key: String, address: Option<&Address>) {
    let Some(address) = address else {
        give_picture::<V>(handle, &key, None, false);
        return;
    };
    let Some(ui) = UI.get().cloned() else {
        return;
    };
    abi_pictures::file(
        address,
        Box::new(move |path, cached| {
            if cached {
                give_picture::<V>(handle, &key, path, true);
            } else {
                ui.post(move || give_picture::<V>(handle, &key, path, false));
            }
        }),
    );
}

fn give_picture<V: View>(handle: u64, key: &str, path: Option<PathBuf>, cached: bool) {
    if app_of(handle).is_some() {
        _ = V::with("picture", |view| view.picture(key, path, cached));
    }
}

// ---- Time

/// Tells the page after a while. A timer runs once at a time, and not after the visit.
fn wait(app: u64, timer: u8, ticket: u64, after: Duration) {
    let started = APPS.with_borrow_mut(|apps| -> windows_core::Result<()> {
        let Some(shown) = apps.shown(app) else {
            return Ok(());
        };
        let waiting = match shown.timers.entry(timer) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => {
                let handle = shown.handle;
                entry.insert(Waiting::new(move || time_up(app, handle, timer))?)
            }
        };
        waiting.start(ticket, after)
    });
    if let Err(error) = started {
        log::write(&format!("no timer: {error}"));
    }
}

fn time_up(app: u64, handle: u64, timer: u8) {
    let ticket = APPS.with_borrow_mut(|apps| Some(apps.drawn(handle)?.timers.get(&timer)?.ticket));
    if let Some(ticket) = ticket {
        guarded(app, || tell(app, Common::TimeUp { timer, ticket }));
    }
}

// ---- The layer over the pages, and the host

/// The page on screen, whatever lies over it.
#[cfg(feature = "debug-probes")]
pub fn shown_page() -> Option<u64> {
    first_shown(|shown| shown.place == Place::Page)
}

/// Where the card with focus is on this page, if it is on screen.
pub fn focused_art(app: u64) -> Option<[f32; 4]> {
    handle_of(app)?;
    with(app, |page| page.focused_art()).flatten()
}

/// Asks the layer, in turn with what the page asks of the host.
fn ask_layer(app: u64, handle: u64, asked: Asked) {
    let Some(ui) = UI.get() else {
        return;
    };
    ui.post(move || {
        let is_left = APPS.with_borrow_mut(|apps| Some(apps.drawn(handle)?.is_left));
        let speaks =
            !asked.is_about_a_card() && with(app, Running::speaks_once_left).unwrap_or_default();
        if is_left.is_some_and(|is_left| !is_left || speaks) {
            overlays::guarded(|| overlays::of_page(app, asked));
        }
    });
}

/// Nothing on the page takes the focus. In turn with what the page asks of the host.
fn go_above(app: u64, handle: u64) {
    if let Some(ui) = UI.get() {
        ui.post(move || {
            if handle_of(app) == Some(handle) {
                guarded(app, || above::of_page(app));
            }
        });
    }
}

/// Shows something over the page. In turn with what the page asks of the host.
fn show_over(app: u64, handle: u64, wanted: Wanted) {
    if let Some(ui) = UI.get() {
        ui.post(move || {
            if handle_of(app) == Some(handle) {
                guarded(app, || over_page::show(app, wanted));
            }
        });
    }
}

/// Asks the host, in turn with input: never inside one of its own calls.
fn ask(app: u64, handle: u64, request: Request) {
    let request = Arc::new(request);
    match &*request {
        Request::Focused { .. } | Request::FocusedField { .. } => {
            let is_elsewhere = shown(app, |shown| {
                shown.said = Some(Arc::clone(&request));
                shown.is_focus_elsewhere()
            });
            // Heard once the page has the focus again.
            if is_elsewhere != Some(true) {
                send(app, handle, request);
            }
        }
        Request::FocusPage => {
            send(app, handle, request);
            take_focus_back(app, handle);
        }
        _ => send(app, handle, request),
    }
}

/// The page takes the focus back from its bar or from what is over it.
fn take_focus_back(app: u64, handle: u64) {
    if let Some(ui) = UI.get() {
        ui.post(move || {
            if handle_of(app) != Some(handle) || over_page::holds_focus(app) {
                return;
            }
            let was_elsewhere = [above::leave_back(app), over_page::gives_focus_back(app)];
            if was_elsewhere.contains(&true) {
                guarded(app, || focus_moved(app, true));
            }
        });
    }
}

/// Tells the host something of a page's bar, or of what is over the page.
pub fn say(app: u64, request: Request) {
    if let Some(handle) = shown(app, |shown| shown.handle) {
        send(app, handle, Arc::new(request));
    }
}

/// The same of the page's focus, which it has again.
pub fn repeat_focus(app: u64) {
    if let Some((handle, Some(said))) = shown(app, |shown| (shown.handle, shown.said.clone())) {
        send(app, handle, said);
    }
}

fn send(app: u64, handle: u64, request: Arc<Request>) {
    let (Some(ui), Some(hears)) = (UI.get(), shown(app, |shown| shown.hears)) else {
        return;
    };
    ui.post(move || match hears {
        // What a page wanted as it was left is still to be done, if it is about more than the page.
        Hears::Window => window::asked(app, handle, request),
        Hears::Host(requests) if handle_is_open(handle) => {
            if let Ok(json) = serde_json::to_vec(&*request) {
                requests(json.as_ptr(), json.len());
            }
        }
        Hears::Host(_) => {}
    });
}

fn handle_is_open(handle: u64) -> bool {
    app_of(handle).is_some()
}
