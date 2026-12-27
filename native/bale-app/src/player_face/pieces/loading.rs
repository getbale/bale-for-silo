//! The start screen, from Play until the first picture, and the bar of a wait after that.

use bale_core::layout_tokens::LayoutTokensTable;
use ui::overlay::Piece;

use super::{Label, WHITE, plain, rect};
use crate::overlays::layout::TOKENS;
use crate::player_face::start_screen::StartLook;

const LINE_TEXT: u32 = 0xFFD6_D6D6;
/// How long the start screen fades out, as the top bar does.
pub const FADE_MS: u16 = 150;
/// In grid units, over the bar of a wait.
const SHADE_RISE: f64 = 30.0;

/// The picture; the logo or name; the lines and the bar. Each is a part of its own, so that one redraws alone.
pub fn start_layers(look: &StartLook) -> [Vec<Piece>; 3] {
    let t = &*TOKENS;
    let bar = t.safe_bottom - t.player_start_bar_height;
    let status = bar - t.gap_large - t.body.line_height;
    let episode = if look.episode.is_empty() {
        status
    } else {
        status - t.body.line_height
    };
    let logo_bottom = episode - t.gap_medium;
    let mut layers = [
        backdrop(look, t),
        name(look, t, logo_bottom),
        vec![
            line(&look.episode, t, episode),
            line(&look.status, t, status),
            Some(Piece::LoadingBar {
                rect: rect([
                    t.content_left,
                    bar,
                    t.content_width,
                    t.player_start_bar_height,
                ]),
                animate: look.animates,
                timeline: false,
            }),
        ]
        .into_iter()
        .flatten()
        .collect(),
    ];
    for text in &mut layers[1..] {
        text.push(Piece::ArtworkText);
    }
    if look.fades {
        for layer in &mut layers {
            layer.push(Piece::Fade(f32::from(FADE_MS)));
        }
    }
    layers
}

fn backdrop(look: &StartLook, t: &LayoutTokensTable) -> Vec<Piece> {
    let screen = [0.0, 0.0, t.platform.width, t.platform.height];
    let mut pieces = vec![plain(screen, 0.0, 0xFF00_0000)];
    if let Some(path) = &look.backdrop {
        pieces.push(Piece::Picture {
            rect: rect(screen),
            radius: 0.0,
            path: path.to_path_buf(),
            blur: t.player_start_blur as f32,
            logo: false,
        });
    }
    pieces.push(Piece::StartShade(rect(screen)));
    pieces
}

fn name(look: &StartLook, t: &LayoutTokensTable, bottom: f64) -> Vec<Piece> {
    let mut pieces = Vec::new();
    if let Some(path) = &look.logo {
        let height = t.player_start_logo_height;
        pieces.push(Piece::Picture {
            rect: rect([t.content_left, bottom - height, t.logo_max_width, height]),
            radius: 0.0,
            path: path.to_path_buf(),
            blur: 0.0,
            logo: true,
        });
    }
    // The drawing keeps it hidden until it knows that the logo can't be read.
    if look.shows_title && !look.title.is_empty() {
        let height = t.page_title.line_height;
        let title = Label {
            line: Some(height),
            ..Label::new(&look.title, 700, t.page_title.size, WHITE)
        };
        pieces.push(title.at([t.content_left, bottom - height, t.logo_max_width, height]));
    }
    pieces
}

fn line(text: &str, t: &LayoutTokensTable, y: f64) -> Option<Piece> {
    let height = t.body.line_height;
    let label = Label {
        line: Some(height),
        ..Label::new(text, 400, t.body.size, LINE_TEXT)
    };
    (!text.is_empty()).then(|| label.at([t.content_left, y, t.content_width, height]))
}

/// A wait while the film is up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WaitBar {
    /// The controls or the shelf are up: it runs in their bar's place.
    pub is_on_timeline: bool,
    pub animates: bool,
}

pub fn wait_bar(look: WaitBar, (width, height): (f64, f64)) -> Vec<Piece> {
    let t = &*TOKENS;
    let bar_height = t.player_start_bar_height;
    let bar = |place, timeline| Piece::LoadingBar {
        rect: rect(place),
        animate: look.animates,
        timeline,
    };
    if look.is_on_timeline {
        // The middle of the 28 epx row above the clocks and the buttons.
        let y = height - 87.0 - 15.48 - 8.0 - 14.0 - bar_height / 2.0;
        return vec![bar([48.0, y, (width - 96.0).max(1.0), bar_height], true)];
    }
    let y = t.safe_bottom - bar_height;
    let top = y - SHADE_RISE * t.unit;
    vec![
        Piece::BufferShade(rect([0.0, top, width, (height - top).max(1.0)])),
        bar([t.content_left, y, t.content_width, bar_height], false),
    ]
}
