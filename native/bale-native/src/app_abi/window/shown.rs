//! What the window shows, for the debug server.

use super::{way, with};

#[derive(Debug, Default)]
pub struct Shown {
    /// The shell, while its bar is on screen.
    pub shell: Option<u64>,
    /// The page under the bar or in its place.
    pub page: Option<u64>,
    /// What it is drawn as; None while nothing of it is.
    pub handle: Option<u64>,
    /// Which page it is.
    pub kind: Option<String>,
    /// The player or what the debug server has in its place.
    pub has_player: bool,
    pub is_fading: bool,
    /// Physical pixels to an epx.
    pub scale: f32,
    /// The element that has the pages has the window's focus.
    pub has_focus: bool,
}

/// None before there is a window.
pub fn shown() -> Option<Shown> {
    let mut shown = with(|window| {
        let page = window.stage.page();
        Shown {
            shell: window.stage.shell().map(|shell| shell.app),
            page: page.map(|page| page.app),
            handle: page.and_then(|page| page.handle),
            has_player: window.stage.has_player(),
            scale: window.size.scale,
            has_focus: window.focus.has_element(),
            ..Shown::default()
        }
    })?;
    if let Some(page) = shown.page {
        let kind = |target: &bale_app::navigation::target::Target| target.kind().into_owned();
        shown.kind = way(|way| way.target(page).map(kind)).flatten();
    }
    shown.is_fading = way(|way| way.is_fading()).unwrap_or_default();
    Some(shown)
}
