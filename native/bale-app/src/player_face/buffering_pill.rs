//! The pill that offers a lower quality when playback keeps buffering, or the old one back. bale-core's controller decides
//! when (docs of buffering.rs); the host keeps it going and tells how its pill stands.

use bale_core::buffering::{Notice, PROMPT_MS, Pill, PillKind};

use super::focus::{Focus, Move};
use super::pieces::{FillRun, PillLook};
use super::request::{PillAnswer, Request};
use super::{Cx, PlayerFace};

pub const KEEP: &str = "Keep quality";

pub fn heading(kind: PillKind) -> &'static str {
    match kind {
        PillKind::Prompt => "Playback keeps buffering",
        PillKind::Undo => "Quality lowered to stop buffering",
    }
}

pub fn primary_label(kind: PillKind) -> &'static str {
    match kind {
        PillKind::Prompt => "Lower quality",
        PillKind::Undo => "Restore quality",
    }
}

pub fn notice_text(notice: Notice) -> &'static str {
    match notice {
        Notice::Lowered => "Quality lowered to stop buffering",
        Notice::CantLower => "Can't lower quality for this video",
    }
}

#[derive(Debug, Default)]
pub struct QualityPill {
    pub shown: Option<Pill>,
    /// Its countdown as the drawing runs it, from the moment it was last set or stopped.
    fill: Option<FillRun>,
    /// Waits until nothing covers it.
    notice: Option<Notice>,
}

impl QualityPill {
    pub fn kind(&self) -> Option<PillKind> {
        self.shown.map(|pill| pill.kind)
    }

    pub fn look(&self, focus: Focus) -> Option<PillLook> {
        Some(PillLook {
            kind: self.kind()?,
            fill: self.fill?,
            focus,
        })
    }
}

fn run_of(pill: &Pill, now_ms: i64) -> FillRun {
    let left = match pill.deadline_ms {
        Some(deadline) => (deadline - now_ms).max(0),
        None => pill.remaining_ms,
    };
    FillRun {
        from: (left as f64 / PROMPT_MS as f64).clamp(0.0, 1.0),
        ms: if pill.deadline_ms.is_some() {
            left as f64
        } else {
            0.0
        },
    }
}

impl PlayerFace {
    /// How the controller's pill stands.
    pub(super) fn take_quality_pill(&mut self, pill: Option<Pill>, cx: &mut Cx) {
        self.show_quality_notice(cx);
        let pill = pill.filter(|_| cx.facts.is_open());
        if self.quality.shown != pill {
            self.quality.fill = pill.map(|pill| run_of(&pill, cx.facts.now_ms));
        }
        let had_one = self.quality.shown.is_some();
        self.quality.shown = pill;
        if pill.is_some() || !had_one || !self.focus.is_on_quality_pill() {
            return;
        }
        self.focus = Focus::None;
        if self.controls.is_visible() {
            self.focus_control("play-pause", cx);
        } else {
            cx.ask(Request::FocusPage);
        }
    }

    /// It has just come up, and takes the focus once, unless a scrub has it.
    pub(super) fn quality_pill_appeared(&mut self, pill: Option<Pill>, cx: &mut Cx) {
        let word = match pill.map(|pill| pill.kind) {
            Some(PillKind::Undo) => "undo",
            _ => "prompt",
        };
        cx.log(format!("player: buffering pill {word}"));
        self.take_quality_pill(pill, cx);
        if !self.controls.is_scrubbing() {
            self.focus_quality_pill(cx);
        }
    }

    pub(super) fn quality_notice(&mut self, notice: Notice, cx: &mut Cx) {
        let word = match notice {
            Notice::Lowered => "lowered",
            Notice::CantLower => "cant_lower",
        };
        cx.log(format!("player: buffering notice {word}"));
        self.quality.notice = Some(notice);
    }

    /// For the debug server, which wants to see the toast.
    #[cfg(any(test, feature = "debug-probes"))]
    pub fn show_sample_quality_notice(&mut self) {
        self.quality.notice = Some(Notice::Lowered);
    }

    fn show_quality_notice(&mut self, cx: &mut Cx) {
        let is_covered = cx.facts.shows_version_notice()
            || cx.facts.has_error()
            || self.shelf.is_open()
            || self.up_next.is_visible;
        if !cx.facts.is_open() || is_covered {
            return;
        }
        let Some(notice) = self.quality.notice.take() else {
            return;
        };
        cx.ask(Request::Toast(notice_text(notice)));
    }

    /// False when there is none.
    pub(super) fn focus_quality_pill(&mut self, cx: &mut Cx) -> bool {
        let is_visible = self.quality.shown.is_some();
        if is_visible {
            self.focus_over_film(Focus::Primary, cx);
        }
        is_visible
    }

    /// Back keeps the quality, or only hides the offer of the old one.
    pub(super) fn quality_pill_back(&mut self, cx: &mut Cx) -> bool {
        let is_visible = self.quality.shown.is_some();
        if is_visible {
            cx.ask(Request::AnswerPill(PillAnswer::Back));
        }
        is_visible
    }

    /// Left and Right walk its buttons, and Up stays; Down brings up the controls.
    pub(super) fn quality_pill_key(&mut self, key: Move, cx: &mut Cx) {
        match key {
            Move::Left => self.focus_over_film(Focus::Primary, cx),
            Move::Right if self.quality.kind() == Some(PillKind::Prompt) => {
                self.focus_over_film(Focus::Keep, cx);
            }
            Move::Down => self.show_controls("play-pause", cx),
            _ => {}
        }
    }
}
