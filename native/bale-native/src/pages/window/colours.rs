//! The colours of the viewer who is here: the accent for marks, texts and the gradient behind the pages, and high contrast, whose
//! text colour stands in for the first two.

use bale_app::host::Look;
use bale_app::in_session::kept::{Accents, Keeper, ServerAccents};
use bale_core::app_storage::{self, StoreError};
use bale_core::viewer_accent::{AccentColours, accent_colours};

use super::{ground, guarded, log_refused, session, with};
use crate::console;
use crate::drawn_page::set_highlight;

thread_local! {
    pub static SERVERS: ServerAccents = ServerAccents::default();
}

/// Of the viewer who is here now, or of nobody.
pub fn accent() -> Result<AccentColours, StoreError> {
    let session = session::open();
    let keeper = session.as_deref().map(Keeper::of);
    let stores = app_storage::here();
    let accents = SERVERS.with(|servers| Accents::of(keeper.as_ref(), stores, servers))?;
    Ok(accent_colours(&accents.shown()))
}

fn high_contrast_text() -> Option<u32> {
    console::here()?.high_contrast_text()
}

/// The accent for marks, for what is open over the pages.
pub fn mark() -> Option<u32> {
    let accent = accent().inspect_err(|error| log_refused(*error)).ok()?;
    Some(accent.mark)
}

/// What the focus is drawn with. None: the store refused.
pub fn highlight() -> Option<u32> {
    high_contrast_text().or_else(|| Some(accent().ok()?.mark))
}

/// For a page that comes on screen, or whose server is another one now. `is_somebodys`: it has texts in the accent.
pub fn look(is_somebodys: bool) -> Result<Look, StoreError> {
    let accent = accent()?;
    let text = is_somebodys.then(|| high_contrast_text().unwrap_or(accent.text));
    Ok(Look {
        accent_text: text.unwrap_or_default(),
        accent: accent.mark,
        ..Look::default()
    })
}

/// High contrast is followed as long as the app runs.
pub fn follow() {
    if let Some(console) = console::here() {
        console.follow_high_contrast(|| _ = guarded("high contrast", refresh_or_log));
    }
}

/// The viewer, their accent or high contrast may be another one: also for what is on screen.
pub fn refresh() -> Result<(), StoreError> {
    let accent = accent()?;
    let highlight = high_contrast_text().unwrap_or(accent.mark);
    let is_new = with(|window| {
        window.gradient.backdrop = Some(accent.backdrop);
        window.highlight.replace(highlight) != Some(highlight)
    });
    if is_new == Some(true) {
        set_highlight(highlight);
    }
    ground::show();
    Ok(())
}

pub fn refresh_or_log() {
    if let Err(error) = refresh() {
        log_refused(error);
    }
}
