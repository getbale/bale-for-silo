//! Runs the pages: gives each its events, and carries out what it says.

use std::any::Any;
use std::cell::RefCell;
use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use bale_app::grid_page::saved::SavedLists;
use bale_app::host::{Attach, Request, Told};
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

use super::super::{Host, Kind, OK, Reply, either, guard, page as drawn_page};
use super::fields::{self, Fields};
use super::follow::Followed;
use super::overlays;
use super::screens::{OverShell, Screen, View};
use super::timers::Waiting;

/// What the host is to do for the page on screen, as JSON.
pub type Requests = extern "C" fn(json: *const u8, length: usize);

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
    shown: Option<Shown>,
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

/// The page on screen, for one visit.
struct Shown {
    app: u64,
    /// The drawn page's, which no other visit has.
    handle: u64,
    requests: Requests,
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
    has_host_focus: bool,
    /// The viewer has left it, though it may still be fading out.
    is_left: bool,
    /// The page's focus is beside what is drawn ([`Page::is_beside`]).
    is_beside: bool,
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
    /// Puts the page's text fields where they are drawn.
    fn placer(&self) -> fn();
    /// Where the card with focus is drawn.
    fn focused_art(&self) -> Option<[f32; 4]>;
    /// [`Page::speaks_once_left`].
    fn speaks_once_left(&self) -> bool;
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

    fn placer(&self) -> fn() {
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

/// The page is drawn, as `handle`.
pub fn on_screen(app: u64, handle: u64, requests: Requests) {
    APPS.with_borrow_mut(|apps| {
        apps.shown = Some(Shown {
            app,
            handle,
            requests,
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
        if let Some(shown) = apps.shown.as_mut().filter(|shown| shown.app == app) {
            shown.is_left = true;
        }
    });
    overlays::page_left(app);
}

/// The drawn page is gone.
pub fn off_screen() {
    let shown = APPS.with_borrow_mut(|apps| apps.shown.take());
    if let Some(app) = shown.map(|shown| shown.app) {
        overlays::page_left(app);
        tell(app, Common::Close);
    }
}

/// The host's focus came to the drawn page or left it. False: it isn't one of these pages.
pub fn host_focus(handle: u64, has_focus: bool) -> bool {
    let Some(app) = app_of(handle) else {
        return false;
    };
    APPS.with_borrow_mut(|apps| {
        if let Some(shown) = &mut apps.shown {
            shown.has_host_focus = has_focus;
        }
    });
    show_focus(handle);
    guard("app page", || {
        tell(app, Common::HostFocus(has_focus));
        OK
    });
    true
}

/// The viewer presses a direction on the drawn page, which gets the key after this.
pub fn direction_pressed(handle: u64) {
    if let Some((app, press)) = of_drawn(handle, Running::presser) {
        guard("app page", || {
            press(app);
            OK
        });
    }
}

/// A press while the page's focus is beside what is drawn, or Back that the page takes first. None: the drawn page gets the
/// key.
pub fn key_beside(handle: u64, key: i32, is_repeat: bool) -> Option<Reply> {
    let action = Action::from_key(key);
    let is_back = action == Some(Action::Back);
    let read = |page: &dyn Running| {
        let is_beside = page.is_beside();
        let takes = is_beside || (is_back && page.takes_back());
        (takes, is_beside, page.beside())
    };
    let (app, (takes, is_beside, press)) = of_drawn(handle, read)?;
    if !takes {
        return None;
    }
    let Some(action) = action else {
        return Some(Reply::NotHandled);
    };
    // A Back that is held is over once the page has gone back.
    if is_repeat && (action == Action::Select || (is_back && !is_beside)) {
        return Some(Reply::Handled);
    }
    Some(taken_or_left(action, || press(app, action)))
}

/// The drawn page has no more use for Up or Back. True: the page had.
pub fn leave(handle: u64, action: Action) -> bool {
    of_drawn(handle, Running::leaver).is_some_and(|(app, leave)| is_taken(|| leave(app, action)))
}

fn is_taken(press: impl FnOnce() -> bool) -> bool {
    let mut is_taken = false;
    guard("app page", || {
        is_taken = press();
        OK
    });
    is_taken
}

fn taken_or_left(action: Action, press: impl FnOnce() -> bool) -> Reply {
    match action {
        _ if is_taken(press) => Reply::Handled,
        Action::Up => Reply::LeaveUp,
        Action::Back => Reply::LeaveBack,
        _ => Reply::NotHandled,
    }
}

/// The drawn page has another size, and its text fields other places.
pub fn resized(handle: u64) {
    if let Some((_, place)) = of_drawn(handle, Running::placer) {
        place();
    }
}

/// The page that is drawn as `handle`.
fn app_of(handle: u64) -> Option<u64> {
    shown(|shown| (shown.handle == handle).then_some(shown.app))
}

/// The same, with what `read` gives of it.
fn of_drawn<T>(handle: u64, read: impl FnOnce(&dyn Running) -> T) -> Option<(u64, T)> {
    let app = app_of(handle)?;
    Some((app, with(app, read)?))
}

/// The drawn page shows its focus while the host's is on the page, and the page's isn't beside it.
fn show_focus(handle: u64) {
    let is_active = shown(|shown| Some(shown.has_host_focus && !shown.is_beside));
    if let Some(is_active) = is_active {
        drawn_page(handle, "focus", |open| {
            either(open, "focus", |view| view.set_active(is_active))
        });
    }
}

fn shown<T>(read: impl FnOnce(&Shown) -> Option<T>) -> Option<T> {
    APPS.with_borrow(|apps| read(apps.shown.as_ref()?))
}

/// The drawn page's handle while `app` is on screen.
fn handle_of(app: u64) -> Option<u64> {
    shown(|shown| (shown.app == app).then_some(shown.handle))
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
    place_fields::<P::View>();
    let is_beside = with(app, Running::is_beside).unwrap_or_default();
    let is_new = APPS.with_borrow_mut(|apps| {
        let shown = apps.shown.as_mut();
        shown.is_some_and(|shown| std::mem::replace(&mut shown.is_beside, is_beside) != is_beside)
    });
    if is_new {
        show_focus(handle);
    }
}

fn place_fields<V: View>() {
    if shown(|shown| Some(shown.fields.is_empty())) != Some(false) {
        return;
    }
    fields::place::<V>(|place| {
        APPS.with_borrow_mut(|apps| {
            if let Some(shown) = &mut apps.shown {
                place(&mut shown.fields);
            }
        });
    });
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
    guard("app page", || {
        step::<P>(app, event);
        OK
    });
}

fn carry_out<P: Screen>(app: u64, step: Step<P::Draw, P::Call>) {
    match (step, handle_of(app)) {
        // `update` makes them.
        (Step::Call(_), _) => {}
        (Step::End(group), Some(_)) => end(group),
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
        (Step::Ask(request), Some(handle)) => match Asked::of(request) {
            Ok(asked) => ask_layer(app, handle, asked),
            Err(request) => ask(handle, &request),
        },
        (_, None) => {}
    }
}

fn change_fields<P: Screen>(app: u64, handle: u64, change: Change) {
    if let Change::Define(list) = &change {
        APPS.with_borrow_mut(|apps| {
            if let Some(shown) = &mut apps.shown {
                shown.fields.set(list.clone());
            }
        });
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
        stop_of(call.group())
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
        if let Err(error) = &answer {
            log::write(&format!("{name}: {}", kind_of(error)));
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
fn stop_of(group: Option<u8>) -> Arc<Stop> {
    APPS.with_borrow_mut(|apps| {
        let Some(shown) = &mut apps.shown else {
            return Arc::default();
        };
        match group {
            Some(group) => Arc::clone(shown.groups.entry(group).or_default()),
            None => Arc::clone(&shown.stop),
        }
    })
}

/// What ends a call with its page.
fn page_stop(app: u64) -> Arc<Stop> {
    APPS.with_borrow(|apps| {
        let page = apps.pages.get(&app);
        page.map(|page| Arc::clone(&page.stop)).unwrap_or_default()
    })
}

/// Ends the calls of a group that are on their way.
fn end(group: u8) {
    let stop = APPS.with_borrow_mut(|apps| apps.shown.as_mut()?.groups.remove(&group));
    if let Some(stop) = stop {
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

fn session_of(app: u64) -> Option<Arc<ApiSession>> {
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
                guard("app page", || {
                    tell(app, Common::Outdated);
                    OK
                });
            }
        });
    });
    APPS.with_borrow_mut(|apps| {
        if let Some(shown) = &mut apps.shown {
            shown.followed = Some(Followed::start(session, profile, outdated));
        }
    });
}

/// The app is being suspended, or it is back: nothing is followed in between.
pub fn app_power(handle: u64, is_on: bool) {
    APPS.with_borrow_mut(|apps| {
        let shown = apps.shown.as_mut().filter(|shown| shown.handle == handle);
        if let Some(followed) = shown.and_then(|shown| shown.followed.as_mut()) {
            followed.set_power(is_on);
        }
    });
}

/// Looks for servers on the network until the visit ends, or the page wants no more of them.
fn find_servers(app: u64, handle: u64, on: bool) {
    let search = APPS.with_borrow_mut(|apps| {
        let shown = apps.shown.as_mut()?;
        shown.nearby = None;
        shown.searches += 1;
        on.then_some(shown.searches)
    });
    let (Some(search), Some(ui)) = (search, UI.get().cloned()) else {
        return;
    };
    let is_on = move |shown: &Shown| shown.handle == handle && shown.searches == search;
    let started = LanSearch::start(move |told| match told {
        Nearby::Note(note) => log::write(&note),
        Nearby::Servers(servers) => ui.post(move || {
            if shown(|shown| Some(is_on(shown))) == Some(true) {
                guard("app page", || {
                    tell(app, Common::Told(Told::ServersFound { servers }));
                    OK
                });
            }
        }),
    });
    match started {
        Ok(started) => APPS.with_borrow_mut(|apps| {
            if let Some(shown) = apps.shown.as_mut().filter(|shown| is_on(shown)) {
                shown.nearby = Some(started);
            }
        }),
        Err(error) => log::write(&format!("LAN browse: no thread: {error}")),
    }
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
    if shown(|shown| Some(shown.handle)) == Some(handle) {
        _ = V::with("picture", |view| view.picture(key, path, cached));
    }
}

// ---- Time

/// Tells the page after a while. A timer runs once at a time, and not after the visit.
fn wait(app: u64, timer: u8, ticket: u64, after: Duration) {
    let started = APPS.with_borrow_mut(|apps| -> windows_core::Result<()> {
        let Some(shown) = &mut apps.shown else {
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
    let ticket = shown(|shown| {
        let waiting = shown.timers.get(&timer);
        Some(waiting.filter(|_| shown.handle == handle)?.ticket)
    });
    if let Some(ticket) = ticket {
        guard("app page", || {
            tell(app, Common::TimeUp { timer, ticket });
            OK
        });
    }
}

// ---- The layer over the pages, and the host

/// The page on screen.
#[cfg(feature = "debug-probes")]
pub fn shown_page() -> Option<u64> {
    shown(|shown| Some(shown.app))
}

/// Where the card with focus is on this page, if it is on screen.
pub fn focused_art(app: u64) -> Option<[f32; 4]> {
    shown(|shown| (shown.app == app).then_some(()))?;
    with(app, |page| page.focused_art()).flatten()
}

/// Asks the layer, in turn with what the page asks of the host.
fn ask_layer(app: u64, handle: u64, asked: Asked) {
    let Some(ui) = UI.get() else {
        return;
    };
    ui.post(move || {
        let is_left = shown(|shown| (shown.handle == handle).then_some(shown.is_left));
        let speaks =
            !asked.is_about_a_card() && with(app, Running::speaks_once_left).unwrap_or_default();
        if is_left.is_some_and(|is_left| !is_left || speaks) {
            overlays::guarded(|| overlays::of_page(app, asked));
        }
    });
}

/// Asks the host, in turn with input: never inside one of its own calls.
fn ask(handle: u64, request: &Request) {
    let (Ok(json), Some(ui)) = (serde_json::to_vec(request), UI.get()) else {
        return;
    };
    ui.post(move || {
        let requests = shown(|shown| (shown.handle == handle).then_some(shown.requests));
        if let Some(requests) = requests {
            requests(json.as_ptr(), json.len());
        }
    });
}
