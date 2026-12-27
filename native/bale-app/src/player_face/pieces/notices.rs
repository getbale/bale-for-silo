//! The skip pill, the buffering pill, the Up Next card and the feedback of a skip.

use std::path::Path;
use std::sync::Arc;

use bale_core::buffering::PillKind;
use bale_core::calendar_calls::clock::Region;
use bale_core::skip_markers::SkipPillKind;
use ui::overlay::{Fill, Piece};

use super::{
    INTER_LINE, Label, Side, TEXT, TEXT_QUIET, WHITE, bordered, hundredth, picture, plain, rect,
    width_of,
};
use crate::player_face::drawing::Drawing;
use crate::player_face::feedback::Shown;
use crate::player_face::focus::Focus;
use crate::player_face::texts;
use crate::player_face::{buffering_pill, skip_pill as skip};

/// A countdown as the drawing runs it: from this share, for this long. 0 ms: it stands still.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FillRun {
    pub from: f64,
    pub ms: f64,
}

impl FillRun {
    fn piece(self, place: [f64; 4], radius: f64, color: u32, grows: bool) -> Piece {
        Piece::Fill(Fill {
            rect: rect(place),
            radius: hundredth(radius),
            color,
            grow: grows,
            from: ((self.from * 10_000.0).round_ties_even() / 10_000.0) as f32,
            // The skip pill's fills up; the buffering pill's runs down.
            to: if grows { 0.0 } else { 1.0 },
            ms: self.ms.round_ties_even() as f32,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SkipLook {
    pub kind: SkipPillKind,
    /// None: its time ran out, and it is a plain button.
    pub fill: Option<FillRun>,
    pub is_focused: bool,
    /// The controls are up, and it stands above them.
    pub is_lifted: bool,
    pub animates: bool,
}

/// With the controls up it stands 200 above the screen's bottom instead of 56.
const LIFT: f32 = 56.0 - 200.0;

pub fn skip_pill(look: &SkipLook, size: (f64, f64), drawing: &mut dyn Drawing) -> Vec<Piece> {
    let label = skip::label(look.kind);
    let width = width_of(drawing, label, 15.48, 500) + 68.0;
    let (top, end) = (size.1 - 56.0 - 56.0, size.0 - 32.0);
    let place = [end - width, top, width, 56.0];
    let (fill, border, ink) = if look.is_focused {
        (0x66FF_FFFF, WHITE, WHITE)
    } else {
        (0x24FF_FFFF, 0x40FF_FFFF, 0x8CFF_FFFF)
    };
    let mut pieces = vec![Piece::SkipLift {
        y: if look.is_lifted { LIFT } else { 0.0 },
        animate: look.animates,
    }];
    if let Some(caption) = skip::caption(look.kind) {
        let caption = Label {
            side: Side::Right,
            ..Label::new(caption, 500, 12.04, 0xB3FF_FFFF)
        };
        pieces.push(caption.at([0.0, top - 21.0, end - 12.0, 15.0]));
    }
    pieces.push(plain(place, 28.0, 0xA600_0000));
    if let Some(run) = look.fill {
        pieces.push(run.piece(place, 28.0, fill, false));
    }
    pieces.push(bordered(place, 28.0, 0, border, 2.0));
    let label = Label {
        side: Side::Centre,
        ..Label::new(label, 500, 15.48, ink)
    };
    pieces.push(label.at([place[0], top + 18.63, width, 19.0]));
    pieces
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PillLook {
    pub kind: PillKind,
    pub fill: FillRun,
    pub focus: Focus,
}

pub fn quality_pill(look: &PillLook, drawing: &mut dyn Drawing) -> Vec<Piece> {
    let is_prompt = look.kind == PillKind::Prompt;
    let heading = buffering_pill::heading(look.kind);
    let action = buffering_pill::primary_label(look.kind);
    let (size, line, ink) = if is_prompt {
        (15.48, 20.64, WHITE)
    } else {
        (12.04, 12.04 * INTER_LINE, 0xB3FF_FFFF)
    };
    let primary = width_of(drawing, action, 15.48, 600) + 48.0;
    let keep = if is_prompt {
        width_of(drawing, buffering_pill::KEEP, 15.48, 500) + 52.0
    } else {
        0.0
    };
    let actions = primary + if is_prompt { keep + 12.0 } else { 0.0 };
    let width = (40.0 + width_of(drawing, heading, size, 500).max(actions)).min(560.0);
    let place = [32.0, 32.0, width, 84.0 + line];
    let top = 58.0 + line;
    let heading = Label {
        line: Some(line),
        ..Label::new(heading, 500, size, ink)
    };
    let mut pieces = vec![
        plain(place, 16.0, 0xB800_0000),
        look.fill.piece(place, 16.0, 0x1AFF_FFFF, true),
        heading.at([52.0, 46.0, width - 40.0, line]),
    ];
    let mut button = |kind, place, label, target| {
        pieces.extend(action_button(kind, place, label, look.focus == target));
    };
    button(
        Button::Plain,
        [52.0, top, primary, 44.0],
        action,
        Focus::Primary,
    );
    if is_prompt {
        let place = [64.0 + primary, top, keep, 44.0];
        button(Button::Outlined, place, buffering_pill::KEEP, Focus::Keep);
    }
    pieces
}

#[derive(Clone, Copy)]
enum Button {
    Plain,
    Outlined,
    /// On the Up Next card.
    Card,
}

fn action_button(kind: Button, place: [f64; 4], label: &str, is_focused: bool) -> [Piece; 2] {
    let (size, weight) = match kind {
        Button::Card => (13.0, 600),
        Button::Outlined => (15.48, 500),
        Button::Plain => (15.48, 600),
    };
    let (fill, border, border_width, ink) = match kind {
        Button::Card => (0x14FF_FFFF, 0x1FFF_FFFF, 0.5, TEXT),
        Button::Outlined => (0, 0x59FF_FFFF, 2.0, 0xCCFF_FFFF),
        Button::Plain => (0x3DFF_FFFF, 0, 0.0, WHITE),
    };
    let (fill, border, ink) = if is_focused {
        (TEXT, 0, 0xFF00_0000)
    } else {
        (fill, border, ink)
    };
    let [x, y, width, height] = place;
    let line = size * INTER_LINE;
    let label = Label {
        side: Side::Centre,
        ..Label::new(label, weight, size, ink)
    };
    [
        bordered(place, height / 2.0, fill, border, border_width),
        label.at([x, y + (height - line) / 2.0, width, line]),
    ]
}

#[derive(Clone, Debug, PartialEq)]
pub struct CardLook {
    /// "S02E05 · Its name"
    pub title: Arc<str>,
    pub still: Option<Arc<Path>>,
    /// The seconds until it plays by itself.
    pub countdown: Option<i32>,
    pub focus: Focus,
}

const CARD_WIDTH: f64 = 340.0;
const CARD_INNER: f64 = 310.0;

pub fn card(look: &CardLook, size: (f64, f64), drawing: &mut dyn Drawing) -> Vec<Piece> {
    let wraps = Some((CARD_INNER as f32, (14.2 * INTER_LINE) as f32));
    let title_height = drawing
        .measure(&look.title, 14.2, 600, wraps)
        .min(2.0 * 14.2 * INTER_LINE);
    let count_line = 12.04 * INTER_LINE;
    let height = 30.0 + 12.0 + 176.0 + title_height + count_line + 32.0 + 40.0;
    let (x, mut y) = (size.0 - 48.0 - CARD_WIDTH, size.1 - 26.0 - height);
    let card = [x, y, CARD_WIDTH, height];
    let x = x + 15.0;
    y += 15.0;
    let still = [x, y + 22.0, CARD_INNER, 176.0];
    let heading = Label {
        line: Some(12.0),
        spacing: 9.46 * 0.14,
        ..Label::new("UP NEXT", 600, 9.46, TEXT_QUIET)
    };
    let mut pieces = vec![
        bordered(card, 14.0, 0xF313_1417, 0x1AFF_FFFF, 1.0),
        heading.at([x, y, CARD_INNER, 12.0]),
        plain(still, 8.0, 0x14FF_FFFF),
    ];
    if let Some(path) = &look.still {
        pieces.push(picture(still, 8.0, path));
    }
    y += 208.0;
    let title = Label {
        lines: 2,
        ..Label::new(&look.title, 600, 14.2, TEXT)
    };
    pieces.push(title.at([x, y, CARD_INNER, title_height]));
    y += title_height + 10.0;
    if let Some(seconds) = look.countdown {
        let text = format!("Starts in {seconds}");
        let count = Label::new(&text, 400, 12.04, TEXT_QUIET);
        pieces.push(count.at([x, y, CARD_INNER, 15.0]));
    }
    y += count_line + 10.0;
    let mut left = x;
    for (label, target) in [
        (super::super::up_next::PLAY, Focus::PlayNext),
        (super::super::up_next::HIDE, Focus::Hide),
    ] {
        let width = width_of(drawing, label, 13.0, 600) + 37.0;
        let place = [left, y, width, 32.0];
        pieces.extend(action_button(
            Button::Card,
            place,
            label,
            look.focus == target,
        ));
        left += width + 10.0;
    }
    pieces
}

/// Passive: it takes no focus, and Narrator says nothing of it.
pub fn feedback(shown: &Shown, size: (f64, f64), region: &Region) -> Vec<Piece> {
    let (width, height) = size;
    let clock = height - 87.0 - 15.48;
    let bar = clock - 8.0 - 28.0;
    let span = (width - 96.0).max(1.0);
    let elapsed = texts::clock(shown.clocks.elapsed, false);
    let remaining = shown.clocks.remaining(region);
    let time = |text, color, side| {
        let label = Label {
            line: Some(15.48),
            side,
            ..Label::new(text, 600, 12.04, color)
        };
        label.at([48.0, clock, span, 15.48])
    };
    vec![
        Piece::ArtworkText,
        Piece::TransportShade(rect([0.0, height - 270.0, width, 270.0])),
        Piece::SkipChip {
            rect: rect([48.0, bar - 48.0, span, 40.0]),
            change: shown.change(),
            landing: shown.landing(),
        },
        plain([48.0, bar + 12.0, span, 4.0], 2.0, 0x38FF_FFFF),
        plain(
            [48.0, bar + 12.0, span * shown.clocks.fraction, 4.0],
            2.0,
            TEXT,
        ),
        time(&elapsed, TEXT, Side::Left),
        time(&remaining, TEXT_QUIET, Side::Right),
    ]
}
