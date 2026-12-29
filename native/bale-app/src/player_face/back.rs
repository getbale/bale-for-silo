//! Back: what is open over the film closes first, one thing for each press; then it leaves the player.

use super::request::Request;
use super::{Cx, PlayerFace};

impl PlayerFace {
    pub(super) fn go_back(&mut self, cx: &mut Cx) {
        // Without a drawn layer nothing of all that is there to close.
        if self.layer_has_failed {
            self.leave(cx);
        } else if self.up_next.is_advancing {
            // Whatever is open over it: what the viewer waits for comes first.
            self.stop_advance(cx);
        } else if self.up_next.search.is_waiting() {
            self.leave_end_wait(cx);
        } else if !self.close_something(cx) {
            self.leave(cx);
        }
    }

    pub(super) fn leave(&mut self, cx: &mut Cx) {
        cx.ask(Request::Leave);
    }

    fn close_something(&mut self, cx: &mut Cx) -> bool {
        if self.shelf.is_open() {
            self.close_shelf(cx);
            return true;
        }
        // A card at the film's end has nothing left to play behind it.
        if self.up_next.is_visible && !self.up_next.has_film_ended() {
            self.dismiss_card(cx);
            return true;
        }
        if self.controls.is_visible() && self.controls.is_scrubbing() {
            self.cancel_scrub(cx);
            return true;
        }
        if self.dismiss_skip_pill(cx) || self.quality_pill_back(cx) {
            return true;
        }
        let closes = self.controls.is_visible();
        self.hide_controls(cx);
        closes
    }
}
