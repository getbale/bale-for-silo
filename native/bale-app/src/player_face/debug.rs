//! For the debug server and the debug build's pane of figures.

use std::sync::Arc;

use bale_core::catalog::title::Title;

use super::focus::Focus;
use super::request::Request;
use super::{Cx, Now, PlayerFace};
use crate::player_face::request::Step;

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
