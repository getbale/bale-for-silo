//! What stands over the page on screen (`bale_app::over_page`): it is drawn over the page and its bar, and has the page's
//! focus and keys while one of its Retry buttons has them. The host's focus stays where it is.

use bale_app::host::{Cover, Request, Told};
use bale_app::over_page::{Focus, OverPage, Taken};
use bale_app::overlays::host::Tell;
use ui::input::Action;
use ui::over_page::RETRY;
use ui::win::over_page;

use super::run::{self, Common, Shown};
use super::{above, overlays};
use crate::Reply;
use crate::drawn_page::Place;

/// What a page asks to have over it.
pub enum Wanted {
    Cover {
        cover: Cover,
        text: Option<String>,
    },
    Warning {
        text: Option<String>,
        can_reach: bool,
    },
    Notice(&'static str),
}

impl Wanted {
    /// None: the request is about something else, and comes back.
    pub fn of(request: Request) -> Result<Self, Box<Request>> {
        Ok(match request {
            Request::Cover { cover, text } => Self::Cover { cover, text },
            Request::Warning { text, can_reach } => Self::Warning { text, can_reach },
            Request::Notice { text } => Self::Notice(text),
            other => return Err(Box::new(other)),
        })
    }
}

/// Does what the page on screen asks.
pub fn show(app: u64, wanted: Wanted) {
    let focus = change(app, |over| match &wanted {
        Wanted::Cover { cover, text } => over.set_cover(*cover, text.clone()),
        Wanted::Warning { text, can_reach } => over.set_warning(text.clone(), *can_reach),
        Wanted::Notice(text) => {
            over.set_notice(text);
            Focus::Stays
        }
    });
    match focus {
        Some(Focus::ToRetry) => enter(app),
        Some(Focus::ToPage) => leave(app),
        Some(Focus::Stays) | None => draw(app),
    }
    if let Wanted::Notice(text) = wanted {
        let text = text.to_owned();
        overlays::tell(&Tell::Announce {
            text,
            is_urgent: true,
        });
    }
}

/// Draws what is over the page now.
pub fn draw(app: u64) {
    let content = run::shown(app, |shown| {
        let is_seen = shown.has_host_focus && !is_on_bar(shown);
        let is_page = shown.place == Place::Page;
        is_page.then(|| shown.over.drawn(shown.colours.accent, is_seen))
    });
    if let Some(content) = content.flatten() {
        over_page::set(content);
    }
}

/// A Retry has the page's focus.
pub fn has_focus(app: u64) -> bool {
    run::shown(app, |shown| shown.over.has_focus()) == Some(true)
}

/// The page can't have the focus: something with a Retry stands in its place.
pub fn holds_focus(app: u64) -> bool {
    run::shown(app, |shown| shown.over.holds_focus()) == Some(true)
}

/// The focus comes back to the page from its bar or from elsewhere. True: a Retry has it there.
pub fn takes_focus(app: u64) -> bool {
    let is_taken = has_focus(app);
    if is_taken {
        draw(app);
        say_retry(app);
    }
    is_taken
}

/// The focus goes elsewhere: from a warning for good. False: no Retry had it.
pub fn loses_focus(app: u64) -> bool {
    let had_focus = has_focus(app);
    if had_focus {
        change(app, OverPage::leave_warning);
        draw(app);
    }
    had_focus
}

/// The page takes the focus back from a warning. False: it wasn't there, or it can't.
pub fn gives_focus_back(app: u64) -> bool {
    change(app, OverPage::leave_warning) == Some(true)
}

/// A key that is for a Retry, or leads to one. None: it isn't.
pub fn key(handle: u64, key: i32, is_down: bool, is_repeat: bool) -> Option<Reply> {
    let app = run::app_of(handle)?;
    let action = Action::from_key(key);
    if !has_focus(app) {
        let leads_there = is_down
            && action
                .is_some_and(|action| change(app, |over| over.enter_warning(action)) == Some(true));
        return leads_there.then(|| {
            run::guarded(app, || enter(app));
            Reply::Handled
        });
    }
    if !is_down {
        // Its press wasn't the page's, or began there and is over with the focus.
        return (action != Some(Action::Back)).then_some(Reply::Handled);
    }
    let Some(action) = action else {
        return Some(Reply::NotHandled);
    };
    let taken = change(app, |over| over.key(action, is_repeat))?;
    if taken == Taken::Pages {
        // A page that isn't drawn has no use for a key.
        return run::is_failed(app).then_some(Reply::LeaveBack);
    }
    run::guarded(app, || follow(app, taken));
    Some(Reply::Handled)
}

fn follow(app: u64, taken: Taken) {
    match taken {
        Taken::Nothing | Taken::Pages => {}
        Taken::ToPage => leave(app),
        Taken::Above => above::of_page(app),
        Taken::RetryRows => {
            leave(app);
            run::tell(app, Common::Told(Told::WarningRetry));
        }
        Taken::Retry => run::tell(app, Common::Told(Told::WarningRetry)),
        Taken::OpenAgain => run::say(app, Request::OpenAgain),
    }
}

/// Retry has the focus now, and the page hasn't any more.
fn enter(app: u64) {
    let was_on_bar = above::leave_back(app);
    if run::has_host_focus(app) {
        if !was_on_bar {
            run::focus_moved(app, false);
        }
    } else {
        run::say(app, Request::FocusPage);
    }
    draw(app);
    say_retry(app);
}

/// The page has the focus again, where it had it.
fn leave(app: u64) {
    draw(app);
    if run::has_host_focus(app) {
        run::focus_moved(app, true);
        run::repeat_focus(app);
    }
}

/// For a screen reader.
fn say_retry(app: u64) {
    let name = RETRY.to_owned();
    run::say(app, Request::Focused { index: None, name });
}

fn change<T>(app: u64, change: impl FnOnce(&mut OverPage) -> T) -> Option<T> {
    run::shown(app, |shown| change(&mut shown.over))
}

fn is_on_bar(shown: &Shown) -> bool {
    shown.bar.is_some_and(|bar| bar.has_focus())
}

/// What is over the page on screen, for the debug server.
#[cfg(feature = "debug-probes")]
pub fn stats() -> serde_json::Value {
    use ui::over_page::Cover;
    let shown = over_page::shown();
    let (cover, error) = match shown.cover {
        Cover::None => ("none", None),
        Cover::Start { .. } => ("start", None),
        Cover::Error(text) => ("error", Some(text)),
    };
    serde_json::json!({
        "cover": cover,
        "error": error,
        "warning": shown.warning,
        "notice": shown.notice,
        "retry_has_focus": shown.retry_has_focus,
    })
}
