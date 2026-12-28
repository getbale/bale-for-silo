//! The drawn layer and the host's element that it is in. A layer that can't be drawn takes nothing from the film: it plays
//! on without controls, and the next key tries again.

use super::drawing::Layer;
use super::focus::Focus;
use super::request::Request;
use super::{Cx, PlayerFace};

impl PlayerFace {
    /// `retries`: the viewer asks for something, so that one which failed is tried again. False: there is no layer.
    pub(super) fn ensure_layer(&mut self, retries: bool, cx: &mut Cx) -> bool {
        if !cx.facts.is_open() || self.layer_has_failed && !retries {
            return false;
        }
        let layer = cx.drawing.open();
        self.take_layer(layer, cx)
    }

    pub(super) fn take_layer(&mut self, layer: Layer, cx: &mut Cx) -> bool {
        match layer {
            Layer::Open => {}
            Layer::New => {
                self.controls.forget_sent();
                self.overlay.forget();
                self.put_shelf_away(cx);
            }
            Layer::NoRoom if cx.drawing.is_open() => {}
            Layer::NoRoom | Layer::Failed => {
                self.fail_layer(cx);
                return false;
            }
        }
        self.layer_has_failed = false;
        true
    }

    pub(super) fn fail_layer(&mut self, cx: &mut Cx) {
        self.layer_has_failed = true;
        self.close_layer(cx);
        cx.log("player: drawing layer could not open");
        cx.ask(Request::Toast("This couldn't open"));
    }

    /// Nothing is drawn, and nothing has the focus.
    pub(super) fn close_layer(&mut self, cx: &mut Cx) {
        self.controls.put_away();
        self.focus = Focus::None;
        self.put_shelf_away(cx);
        cx.drawing.close();
        self.controls.forget_sent();
        self.overlay.forget();
        self.let_host_focus(false, cx);
        self.show_host(false, cx);
        self.update_subtitles(cx);
    }

    pub(super) fn show_host(&mut self, is_shown: bool, cx: &mut Cx) {
        if self.host.is_shown != is_shown {
            self.host.is_shown = is_shown;
            cx.ask(Request::ShowHost(is_shown));
        }
    }

    pub(super) fn let_host_focus(&mut self, takes_focus: bool, cx: &mut Cx) {
        if self.host.takes_focus != takes_focus {
            self.host.takes_focus = takes_focus;
            cx.ask(Request::LetHostFocus(takes_focus));
        }
    }

    pub(super) fn announce(&mut self, name: String, cx: &mut Cx) {
        self.announced.clone_from(&name);
        cx.ask(Request::Announce(name));
    }
}
