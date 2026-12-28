//! What the pages on screen want kept on this Xbox: [`KeptForPage`] says what it does with each request. The one thing here that
//! the host keeps is whether subtitles look as the console's captions, because its player reads that.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use bale_app::host::{Attach, CaptionStyle, LocalTime, Request, Setting, Told};
use bale_app::in_session::kept::{self, Accents, Keeper};
use bale_app::in_session::kept_for_page::{Around, KeptForPage, Next, on_off};
use bale_app::navigation::target::Target;
use bale_app::window::host::{Ask, KeptByHost, MatchedCaptions, PlayerSettings, Wanted};
use bale_core::app_storage::{self, StoreError};
use bale_core::system_captions::SystemCaptions;

use super::{answer, colours, later, log_refused, session, way};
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

/// What a page gets of this Xbox and of the host as it comes on screen. None: it can't be shown.
pub fn attach(app: u64, target: &Target) -> Option<Box<Attach>> {
    if let Err(error) = colours::refresh() {
        log_refused(error);
        return None;
    }
    let host = answer(&Ask::Attach(Wanted::of(app, target)))?;
    match attach_with(app, target, host, console::here()?) {
        Ok(attach) => Some(attach),
        Err(error) => {
            log_refused(error);
            None
        }
    }
}

fn attach_with(
    app: u64,
    target: &Target,
    host: KeptByHost,
    console: &Console,
) -> Result<Box<Attach>, StoreError> {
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
    attach.playback = host.playback;
    if let (Some(player), Some(session)) = (host.on_this_xbox, &session) {
        let keeper = Keeper::of(session);
        let accents =
            colours::SERVERS.with(|servers| Accents::of(Some(&keeper), stores, servers))?;
        let PlayerSettings {
            uses_xbox_captions,
            buffering_quality_mode,
        } = player;
        let mut xbox = kept::on_this_xbox(accents, stores)?;
        xbox.uses_xbox_captions = uses_xbox_captions;
        xbox.xbox_captions = uses_xbox_captions
            .then(|| console.caption_style())
            .flatten()
            .map(CaptionStyle::from);
        xbox.buffering_quality_mode = buffering_quality_mode;
        attach.on_this_xbox = Some(xbox);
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
    if let Request::SaveSetting {
        setting: Setting::UsesXboxCaptions,
        value,
    } = request
    {
        let is_settings = way(|way| matches!(way.target(app), Some(Target::Settings)));
        if is_settings == Some(true) && is_current && page(app).is_some_and(|it| it.has_viewer()) {
            match_xbox_captions(app, value.as_deref() == Some("true"));
        }
        return true;
    }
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
        Ok(Next::Recolour(told)) => {
            colours::refresh_or_log();
            tell(app, told);
        }
        Err(error) => log_refused(error),
    }
    true
}

/// The console's settings come first, so that the sample changes once.
fn match_xbox_captions(app: u64, is_on: bool) {
    let matched: Option<MatchedCaptions> = answer(&Ask::MatchXboxCaptions { is_on });
    let Some(MatchedCaptions { is_kept, is_on }) = matched else {
        return;
    };
    if is_on {
        let style: Option<SystemCaptions> =
            console::here().and_then(|console| console.caption_style());
        let style = style.map(CaptionStyle::from);
        tell(app, Told::CaptionStyle { style });
    }
    let told = Told::SettingKept {
        setting: Setting::UsesXboxCaptions,
        is_kept,
        value: Some(on_off(is_on)),
    };
    tell(app, told);
}

fn log(line: &str) {
    if let Some(console) = console::here() {
        console.log(line);
    }
}
