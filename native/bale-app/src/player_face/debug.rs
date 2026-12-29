//! For the debug server and the debug build's pane of figures.

use std::sync::Arc;

use bale_core::catalog::title::Title;

use super::focus::Focus;
use super::request::Request;
use super::{Cx, Now, PlayerFace};
use crate::player_face::request::Step;
use crate::window::keys::Key;

const VIEW: i32 = 208;
const I: i32 = 73;
const RIGHT_STICK_UP: i32 = 215;
const RIGHT_STICK_DOWN: i32 = 216;
const U: i32 = 85;
const N: i32 = 78;
/// One press of the stick, in pixels.
const SCROLLS: f64 = 60.0;

/// What a key does with the pane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PaneKey {
    PutsUpOrAway,
    Scrolls(f64),
    /// It is the pane's all the same: a control never hears of it.
    Nothing,
}

/// A key that the player had no use for: the controller's View (I on a keyboard) and, while the pane is up, its right stick (U
/// and N). None: it isn't the pane's.
pub fn pane_key(key: Key, is_up: bool) -> Option<PaneKey> {
    match key.key {
        VIEW | I if key.is_down && !key.is_repeat => Some(PaneKey::PutsUpOrAway),
        VIEW | I => Some(PaneKey::Nothing),
        RIGHT_STICK_UP | U if is_up && key.is_down => Some(PaneKey::Scrolls(-SCROLLS)),
        RIGHT_STICK_DOWN | N if is_up && key.is_down => Some(PaneKey::Scrolls(SCROLLS)),
        _ => None,
    }
}

impl PlayerFace {
    /// A film of the debug server's has no title before its file was read.
    pub fn take_debug_title(&mut self, title: Arc<Title>) {
        self.opened.title = title;
    }

    /// The pane comes up or goes. True: it is up; its rows come with [`Self::fill_stats_pane`].
    pub fn toggle_stats_pane(&mut self, now: Now) -> (bool, Vec<Step>) {
        self.enter(now, |face, cx| {
            if face.layer_has_failed || !face.pane.is_up() {
                if !face.ensure_layer(true, cx) {
                    return face.pane.is_up();
                }
                face.pane.put_up(false);
            }
            face.pane.put_up(!face.pane.is_up());
            face.pane.is_up()
        })
    }

    pub fn fill_stats_pane(&mut self, rows: Vec<(String, String)>, now: Now) -> Vec<Step> {
        self.enter(now, |face, _| face.pane.set(rows)).1
    }

    pub fn scroll_stats_pane(&mut self, by: f64, now: Now) -> Vec<Step> {
        self.enter(now, |face, _| face.pane.scroll(by)).1
    }

    pub fn is_stats_pane_up(&self) -> bool {
        self.pane.is_up()
    }

    /// Whether the pane is drawn, and what of it.
    pub fn describe_stats_pane(&self) -> (bool, String) {
        let is_drawn = self.pane.is_up() && self.overlay.is_shown();
        (is_drawn, self.pane.describe())
    }

    /// A version notice, whatever plays.
    pub fn show_sample_version_notice(&mut self, now_ms: i64) {
        self.told.sample_at = Some(now_ms);
    }

    /// The layer goes, as after a failure, so that the next one can be made to fail.
    pub fn reset_layer(&mut self, now: Now) -> Vec<Step> {
        self.enter(now, |face, cx: &mut Cx| {
            face.focus = Focus::None;
            face.close_layer(cx);
            cx.ask(Request::FocusPage);
        })
        .1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pane_has_keys_of_its_own() {
        let key = |key, is_down, is_repeat| Key {
            key,
            original: key,
            is_down,
            is_repeat,
        };
        for view in [VIEW, I] {
            for is_up in [false, true] {
                let said = |is_down, is_repeat| pane_key(key(view, is_down, is_repeat), is_up);
                assert_eq!(said(true, false), Some(PaneKey::PutsUpOrAway));
                assert_eq!(said(true, true), Some(PaneKey::Nothing));
                assert_eq!(said(false, false), Some(PaneKey::Nothing));
            }
        }
        for (stick, by) in [
            (RIGHT_STICK_UP, -60.0),
            (U, -60.0),
            (RIGHT_STICK_DOWN, 60.0),
            (N, 60.0),
        ] {
            for is_repeat in [false, true] {
                let pressed = key(stick, true, is_repeat);
                assert_eq!(pane_key(pressed, true), Some(PaneKey::Scrolls(by)));
                assert_eq!(pane_key(pressed, false), None);
            }
            assert_eq!(pane_key(key(stick, false, false), true), None);
        }
        assert_eq!(pane_key(key(195, true, false), true), None);
    }
}
