//! What lies over the film without the controls: the parts in the order in which they are drawn, one on another. They are
//! made and sent only when one of them looks different.

use ui::overlay::Piece;

use super::drawing::Layer;
use super::feedback::Shown;
use super::focus::Focus;
use super::pieces::{self, CardLook, PillLook, SkipLook, WaitBar};
use super::request::Request;
use super::start_screen::StartLook;
use super::{Cx, PlayerFace};

/// The skip pill, the buffering pill, the card, the feedback, the wait, the start screen's three, the debug pane.
const PARTS: usize = 9;

#[derive(Clone, Debug, PartialEq)]
struct Look {
    size: (f64, f64),
    skip_pill: Option<SkipLook>,
    quality_pill: Option<PillLook>,
    card: Option<CardLook>,
    feedback: Option<Shown>,
    wait: Option<WaitBar>,
    start: Option<StartLook>,
    /// Counts the debug pane's changes; 0 while it isn't up.
    pane: u32,
}

#[derive(Debug, Default)]
pub struct Overlay {
    /// What is on the layer.
    sent: Option<Look>,
    is_shown: bool,
}

impl Overlay {
    /// The layer is on screen for it.
    pub fn is_shown(&self) -> bool {
        self.is_shown
    }

    /// Nothing of it is on the layer that comes next.
    pub fn forget(&mut self) {
        *self = Self::default();
    }
}

impl PlayerFace {
    /// At the end of every entry into the face.
    pub(super) fn draw_overlay(&mut self, cx: &mut Cx) {
        if !cx.facts.is_open() || !self.has_overlay() {
            return self.hide_overlay(cx);
        }
        let can_draw = !self.layer_has_failed
            && match cx.drawing.open() {
                // It comes with a size.
                Layer::NoRoom => cx.drawing.is_open(),
                layer => self.take_layer(layer, cx),
            };
        if !can_draw {
            return;
        }
        self.overlay.is_shown = true;
        self.show_host(true, cx);
        let size = cx.drawing.size();
        if size.0 < 1.0 || size.1 < 1.0 {
            return;
        }
        let look = self.look(size, cx.facts.animates());
        if self.overlay.sent.as_ref() != Some(&look) {
            let parts = self.parts(&look, cx);
            cx.drawing.set_overlay(parts);
            self.overlay.sent = Some(look);
        }
    }

    fn has_overlay(&self) -> bool {
        self.skip.is_visible
            || self.quality.kind().is_some()
            || self.up_next.is_visible
            || self.feedback.shown.is_some()
            || self.start.waits
            || self.start.is_visible()
            || self.pane_number() != 0
    }

    fn look(&self, size: (f64, f64), animates: bool) -> Look {
        let has_controls = self.controls.is_visible();
        let is_focused = self.focus == Focus::SkipPill;
        Look {
            size,
            skip_pill: self.skip.look(is_focused, has_controls, animates),
            quality_pill: self.quality.look(self.focus),
            card: self.up_next.look(self.focus),
            feedback: self.feedback.shown.clone(),
            wait: self.start.waits.then_some(WaitBar {
                is_on_timeline: has_controls || self.shelf.is_open(),
                animates,
            }),
            start: self.start.look.clone(),
            pane: self.pane_number(),
        }
    }

    #[cfg_attr(not(any(test, feature = "debug-probes")), allow(unused_mut))]
    fn parts(&mut self, look: &Look, cx: &mut Cx) -> Vec<Vec<Piece>> {
        let (size, drawing) = (look.size, &mut *cx.drawing);
        let start = look.start.as_ref();
        let [backdrop, name, lines] = start.map(pieces::start_layers).unwrap_or_default();
        let skip_pill = look.skip_pill.as_ref();
        let quality_pill = look.quality_pill.as_ref();
        let feedback = look.feedback.as_ref();
        let mut parts = vec![
            skip_pill.map_or(Vec::new(), |look| pieces::skip_pill(look, size, drawing)),
            quality_pill.map_or(Vec::new(), |look| pieces::quality_pill(look, drawing)),
            (look.card.as_ref()).map_or(Vec::new(), |look| pieces::card(look, size, drawing)),
            feedback.map_or(Vec::new(), |look| {
                pieces::feedback(look, size, &self.console.clock)
            }),
            look.wait
                .map_or(Vec::new(), |look| pieces::wait_bar(look, size)),
            backdrop,
            name,
            lines,
        ];
        #[cfg(any(test, feature = "debug-probes"))]
        parts.push(self.pane.pieces(drawing));
        parts.resize_with(PARTS, Vec::new);
        parts
    }

    fn hide_overlay(&mut self, cx: &mut Cx) {
        if !self.overlay.is_shown {
            return;
        }
        self.overlay.is_shown = false;
        if self.overlay.sent.take().is_some() && cx.drawing.is_open() {
            cx.drawing.set_overlay(vec![Vec::new(); PARTS]);
        }
        if !self.controls.is_visible() && !self.shelf.is_open() {
            self.show_host(false, cx);
        }
    }

    /// One of the buttons over the film gets the focus.
    pub(super) fn focus_over_film(&mut self, focus: Focus, cx: &mut Cx) {
        if !self.ensure_layer(false, cx) {
            return;
        }
        self.focus = focus;
        cx.drawing.set_active(false);
        self.show_host(true, cx);
        self.let_host_focus(true, cx);
        cx.ask(Request::FocusHost);
        let name = match focus {
            Focus::SkipPill => {
                let pill = self.skip.pill();
                pill.map_or("", |pill| super::skip_pill::label(pill.kind))
            }
            Focus::Primary => {
                let kind = self.quality.kind();
                kind.map_or("", super::buffering_pill::primary_label)
            }
            Focus::Keep => super::buffering_pill::KEEP,
            Focus::PlayNext => super::up_next::PLAY,
            Focus::Hide | Focus::None => super::up_next::HIDE,
        };
        self.announce(name.to_owned(), cx);
    }
}
