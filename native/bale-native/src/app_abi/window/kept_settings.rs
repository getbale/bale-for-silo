//! What the pages on screen want kept on this Xbox: [`KeptForPage`] says what it does with each request.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use bale_app::host::{Attach, CaptionStyle, LocalTime, Playback, Request, Told};
use bale_app::in_session::kept::{self, Accents, Keeper};
use bale_app::in_session::kept_for_page::{Around, KeptForPage, Next};
use bale_app::navigation::target::Target;
use bale_app::window::host::Ask;
use bale_core::app_storage::{self, StoreError};

use super::{ask, colours, later, log_refused, session};
use crate::abi::app_abi::tell;
use crate::console::{self, Console};

thread_local! {
    /// By the page's number. One that was closed stays until what it asked for before that has come.
    static PAGES: RefCell<HashMap<u64, OnScreen>> = RefCell::default();
    static VISITS: Cell<u64> = const { Cell::new(0) };
}

/// A page, and which time it is on screen.
#[derive(Clone)]
struct OnScreen {
    visit: u64,
    kept: Rc<KeptForPage>,
}

/// What a page gets of this Xbox as it comes on screen. None: it can't be shown.
pub fn attach(app: u64, target: &Target) -> Option<Box<Attach>> {
    if let Err(error) = colours::refresh() {
        log_refused(error);
        return None;
    }
    ask(&Ask::Attach {
        page: app,
        kind: &target.kind(),
    });
    match attach_with(app, target, console::here()?) {
        Ok(attach) => Some(attach),
        Err(error) => {
            log_refused(error);
            None
        }
    }
}

fn attach_with(app: u64, target: &Target, console: &Console) -> Result<Box<Attach>, StoreError> {
    let session = session::open();
    let page = comes(app, KeptForPage::of(target, session.as_deref()));
    let stores = app_storage::here();
    let today = console.today();
    let mut attach = Box::new(Attach::on(console.date(today)));
    attach.look = colours::look(!target.is_nobodys())?;
    attach.thousands = console.thousands().clone();
    let reader = session.as_deref().filter(|_| target.reads_art());
    attach.artwork = reader.and_then(|session| page.artwork(session, stores));
    match target {
        Target::Calendar => {
            let times = console.times().clone();
            attach.local_time = Some(LocalTime {
                zone: times.zone,
                offsets: times.offsets,
                clock: times.clock,
            });
        }
        Target::Title(_) => attach.tomorrow = Some(console.day_begins(today + 1)),
        _ => {}
    }
    match (target, &session) {
        (Target::Title(_), Some(session)) => {
            let known = session.memory.settings.known();
            attach.playback = Some(Playback::of(known.playback.known_audio_language()));
        }
        (Target::Settings, Some(session)) => {
            let keeper = Keeper::of(session);
            let accents =
                colours::SERVERS.with(|servers| Accents::of(Some(&keeper), stores, servers))?;
            let mut xbox = kept::on_this_xbox(&keeper, accents, stores)?;
            if xbox.uses_xbox_captions {
                xbox.xbox_captions = console.caption_style().map(CaptionStyle::from);
            }
            attach.on_this_xbox = Some(xbox);
        }
        _ => {}
    }
    Ok(attach)
}

fn comes(app: u64, kept: KeptForPage) -> Rc<KeptForPage> {
    let kept = Rc::new(kept);
    let visit = VISITS.get() + 1;
    VISITS.set(visit);
    let page = OnScreen {
        visit,
        kept: Rc::clone(&kept),
    };
    PAGES.with_borrow_mut(|pages| pages.insert(app, page));
    kept
}

/// The page is not on screen any more. What it asked for is before this in the thread's queue.
pub fn page_closes(app: u64) {
    let Some(visit) = PAGES.with_borrow(|pages| Some(pages.get(&app)?.visit)) else {
        return;
    };
    later(true, "a page that was closed", move || {
        PAGES.with_borrow_mut(|pages| {
            // It may be on screen again.
            if pages.get(&app).is_some_and(|page| page.visit == visit) {
                pages.remove(&app);
            }
        });
    });
}

fn page(app: u64) -> Option<Rc<KeptForPage>> {
    PAGES.with_borrow(|pages| Some(Rc::clone(&pages.get(&app)?.kept)))
}

/// Does what a page wants kept, or asks of what is. False: it wants something else.
pub fn does(app: u64, is_current: bool, request: &Request) -> bool {
    let Some(page) = page(app) else {
        return matches!(
            request,
            Request::KeepArtwork { .. }
                | Request::SaveFilter { .. }
                | Request::Preserve { .. }
                | Request::Day { .. }
        );
    };
    let session = session::open();
    let next = colours::SERVERS.with(|servers| {
        page.does(
            request,
            &Around {
                stores: app_storage::here(),
                session: session.as_deref(),
                servers,
                is_current,
                short_day: &|time| console::here()?.short_day(time),
                log: &|line| log(&line),
            },
        )
    });
    match next {
        Ok(Next::NotMine) => return false,
        Ok(Next::Nothing) => {}
        Ok(Next::Tell(told)) => tell(app, told),
        Ok(Next::MatchCaptions { is_on, told }) => {
            if is_on {
                let style = console::here().and_then(Console::caption_style);
                let style = style.map(CaptionStyle::from);
                tell(app, Told::CaptionStyle { style });
            }
            tell(app, told);
        }
        Ok(Next::Recolour(told)) => {
            colours::refresh_or_log();
            tell(app, told);
        }
        Err(error) => log_refused(error),
    }
    true
}

fn log(line: &str) {
    if let Some(console) = console::here() {
        console.log(line);
    }
}
