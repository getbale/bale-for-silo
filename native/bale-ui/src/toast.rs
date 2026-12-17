//! The toast (ui-components.md B.3 item 6, decision 37): one passive card for a short message that needs no answer.
//! Plain Rust: its sizes from the layout tokens, its width, lines and place; `win::toast` draws it.
//!
//! Look: a card in surface.panel, corner radius 2u, the floating-surface shadow, a 1u accent-mark stripe down its left
//! edge, padding S × M; an icon one body size tall in accent mark, gap S+1u, one bold body line (white) that always
//! shows whole (wrapping if it must) and an optional caption line (white 70 %) that ends in "…" when it is too long.
//! Place: in the top bar's row, vertically centred on the bar, its right edge gap M left of the bar's rightmost control,
//! as wide as needed up to the space between the last tab and that control; without a top bar its top-right corner on
//! the content edges' top-right corner, up to half the content width.

use crate::layout::{Layout, TextSize};

/// Which icon: `check` for something done, `info` otherwise.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    Done,
    #[default]
    Info,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Done => "done",
            Kind::Info => "info",
        }
    }

    pub fn parse(name: &str) -> Option<Kind> {
        match name {
            "done" => Some(Kind::Done),
            "info" => Some(Kind::Info),
            _ => None,
        }
    }
}

/// TM-17: shown 4 s, fading in and out over 150 ms.
pub const SHOWN_MS: f32 = 4000.0;
pub const FADE_MS: f32 = 150.0;

/// surface.panel (ui-tokens §2.3).
pub const SURFACE: u32 = 0xFF1C_1E23;
pub const TITLE_COLOR: u32 = 0xFFFF_FFFF;
/// White 70 %.
pub const CAPTION_COLOR: u32 = 0xB3FF_FFFF;
/// The floating-surface shadow: black 50 %, 6u down, 20u blur.
pub const SHADOW_OPACITY: f32 = 0.5;

/// The toast's sizes in the host's epx.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metrics {
    pub pad_x: f32,
    pub pad_y: f32,
    pub radius: f32,
    pub stripe: f32,
    pub icon: f32,
    pub icon_gap: f32,
    pub title: TextSize,
    pub caption: TextSize,
    pub gap_m: f32,
    pub shadow_y: f32,
    pub shadow_blur: f32,
    pub content_left: f32,
    pub content_right: f32,
    pub content_top: f32,
}

impl Metrics {
    /// From the tokens, times `k` (the host's epx per layout epx: 1 on a 960 × 540 window).
    pub fn new(layout: &Layout, k: f32) -> Self {
        // 1u: the canvas height / 270 (ui-tokens §2.1).
        let u = layout.platform.height / 270.0;
        Self {
            pad_x: layout.gap_m * k,
            pad_y: layout.gap_s * k,
            radius: 2.0 * u * k,
            stripe: u * k,
            icon: layout.body.size * k,
            icon_gap: (layout.gap_s + u) * k,
            title: TextSize {
                size: layout.body.size * k,
                line: layout.body.line * k,
            },
            caption: TextSize {
                size: layout.caption.size * k,
                line: layout.caption.line * k,
            },
            gap_m: layout.gap_m * k,
            shadow_y: 6.0 * u * k,
            shadow_blur: 20.0 * u * k,
            content_left: layout.content_left * k,
            content_right: layout.content_right * k,
            content_top: layout.safe_top() * k,
        }
    }

    /// Everything across the card but the text: stripe, padding, icon and its gap, padding.
    pub fn chrome(&self) -> f32 {
        self.stripe + self.pad_x + self.icon + self.icon_gap + self.pad_x
    }
}

/// Where the toast goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Anchor {
    /// A page with a top bar: the bar's rightmost control (`[x, y, w, h]`: the avatar, or Back at its widest) and the
    /// leftmost the card may reach (the last tab's right edge at its widest, or the wordmark's).
    Bar { control: [f32; 4], limit: f32 },
    /// A page without a top bar (the player, sign-in and profile pages).
    Corner,
}

impl Anchor {
    pub fn name(&self) -> &'static str {
        match self {
            Anchor::Bar { .. } => "bar",
            Anchor::Corner => "corner",
        }
    }
}

/// What to show, in the host's epx.
#[derive(Clone, Debug, PartialEq)]
pub struct Content {
    /// The host's size (the window), in epx.
    pub window: (f32, f32),
    pub title: String,
    pub detail: Option<String>,
    pub kind: Kind,
    /// accent mark, ARGB.
    pub mark: u32,
    pub anchor: Anchor,
}

/// The toast laid out, in the host's epx.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub rect: [f32; 4],
    pub icon: [f32; 4],
    pub title: [f32; 4],
    pub title_lines: u32,
    pub caption: Option<[f32; 4]>,
    /// The caption is cut and ends in "…".
    pub caption_cut: bool,
}

/// Lays the toast out. `title_width` and `caption_width` are the lines' advances on one line; `title_lines(width)` is
/// how many lines the title takes wrapped at `width` (the text engine's answer; at least 1).
pub fn place(
    m: &Metrics,
    anchor: &Anchor,
    title_width: f32,
    caption_width: Option<f32>,
    title_lines: impl Fn(f32) -> u32,
) -> Place {
    let (right, left_limit) = match *anchor {
        Anchor::Bar { control, limit } => (control[0] - m.gap_m, limit),
        // Without a top bar: up to half the content width (B.3 item 6).
        Anchor::Corner => (
            m.content_right,
            m.content_right - (m.content_right - m.content_left) / 2.0,
        ),
    };
    let room = (right - left_limit - m.chrome()).max(m.title.size);
    let title_w = title_width.ceil();
    let caption_w = caption_width.map(f32::ceil);
    let lines = if title_w <= room {
        1
    } else {
        title_lines(room).max(2)
    };
    let text_w = title_w.max(caption_w.unwrap_or(0.0)).min(room);
    let width = m.chrome() + text_w;
    let height = 2.0 * m.pad_y
        + lines as f32 * m.title.line
        + if caption_w.is_some() {
            m.caption.line
        } else {
            0.0
        };
    let top = match *anchor {
        Anchor::Bar { control, .. } => control[1] + (control[3] - height) / 2.0,
        Anchor::Corner => m.content_top,
    };
    let left = right - width;
    let text_x = left + m.stripe + m.pad_x + m.icon + m.icon_gap;
    let title_h = lines as f32 * m.title.line;
    Place {
        rect: [left, top, width, height],
        icon: [
            left + m.stripe + m.pad_x,
            top + (height - m.icon) / 2.0,
            m.icon,
            m.icon,
        ],
        title: [text_x, top + m.pad_y, text_w, title_h],
        title_lines: lines,
        caption: caption_w.map(|_| [text_x, top + m.pad_y + title_h, text_w, m.caption.line]),
        caption_cut: caption_w.is_some_and(|w| w > text_w),
    }
}

/// The tab group's right edge at its widest: the group is centred on `center`, and one tab at a time expands, so the
/// widest is the one whose label adds the most. `widths` are each tab's `[collapsed, expanded]` widths.
pub fn tabs_right(center: f32, gap: f32, widths: &[[f32; 2]]) -> Option<f32> {
    if widths.is_empty() {
        return None;
    }
    let collapsed: f32 = widths.iter().map(|w| w[0]).sum();
    let grow = widths.iter().map(|w| w[1] - w[0]).fold(0.0, f32::max);
    let total = collapsed + grow + gap * (widths.len() - 1) as f32;
    Some(center + total / 2.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{Layout, XBOX};

    fn metrics() -> Metrics {
        Metrics::new(&Layout::new(XBOX), 1.0)
    }

    /// The avatar at the content edge on the Xbox bar: 28 epx round, bar top 27.
    fn bar() -> Anchor {
        let l = Layout::new(XBOX);
        Anchor::Bar {
            control: [
                l.content_right - l.bar_height,
                l.bar_top,
                l.bar_height,
                l.bar_height,
            ],
            limit: 600.0,
        }
    }

    #[test]
    fn sizes_follow_the_tokens() {
        let m = metrics();
        // S 8, M 16, u 2 on the Xbox canvas.
        assert_eq!(
            (m.pad_y, m.pad_x, m.radius, m.stripe),
            (8.0, 16.0, 4.0, 2.0)
        );
        assert_eq!((m.icon, m.icon_gap), (12.0, 10.0));
        assert_eq!((m.shadow_y, m.shadow_blur), (12.0, 40.0));
        assert_eq!(m.chrome(), 2.0 + 16.0 + 12.0 + 10.0 + 16.0);
    }

    #[test]
    fn one_line_is_as_wide_as_it_needs() {
        let m = metrics();
        let p = place(&m, &bar(), 80.4, None, |_| unreachable!());
        assert_eq!(p.rect[2], m.chrome() + 81.0);
        assert_eq!(p.rect[3], 2.0 * m.pad_y + m.title.line);
        assert_eq!(p.title_lines, 1);
        assert!(p.caption.is_none());
    }

    #[test]
    fn placed_left_of_the_control_and_centred_on_the_bar() {
        let m = metrics();
        let Anchor::Bar { control, .. } = bar() else {
            unreachable!()
        };
        let p = place(&m, &bar(), 100.0, Some(150.0), |_| 1);
        assert_eq!(p.rect[0] + p.rect[2], control[0] - m.gap_m);
        let middle = p.rect[1] + p.rect[3] / 2.0;
        assert_eq!(middle, control[1] + control[3] / 2.0);
        // Taller than the bar: it stands out above and below.
        assert!(p.rect[3] > control[3]);
        // The widest line sets the width.
        assert_eq!(p.rect[2], m.chrome() + 150.0);
        assert_eq!(p.title[0], p.rect[0] + m.chrome() - m.pad_x);
    }

    #[test]
    fn width_stops_at_the_last_tab() {
        let m = metrics();
        let Anchor::Bar { control, limit } = bar() else {
            unreachable!()
        };
        let p = place(&m, &bar(), 40.0, Some(5000.0), |_| 1);
        assert_eq!(p.rect[0], limit);
        assert_eq!(p.rect[0] + p.rect[2], control[0] - m.gap_m);
        assert!(p.caption_cut);
        assert_eq!(p.title_lines, 1);
    }

    #[test]
    fn a_long_first_line_wraps_whole() {
        let m = metrics();
        let p = place(&m, &bar(), 900.0, None, |width| {
            assert!(width < 900.0);
            (900.0 / width).ceil() as u32
        });
        assert!(p.title_lines >= 2);
        assert_eq!(
            p.rect[3],
            2.0 * m.pad_y + p.title_lines as f32 * m.title.line
        );
        assert_eq!(p.title[3], p.title_lines as f32 * m.title.line);
        assert!(!p.caption_cut);
    }

    #[test]
    fn a_wrapped_title_takes_two_lines_at_least() {
        let m = metrics();
        // An engine that claims one line for text wider than the room still gets two.
        let p = place(&m, &bar(), 900.0, None, |_| 1);
        assert_eq!(p.title_lines, 2);
    }

    #[test]
    fn caption_fits_or_ends_in_an_ellipsis() {
        let m = metrics();
        let fits = place(&m, &bar(), 100.0, Some(60.0), |_| 1);
        assert!(!fits.caption_cut);
        let caption = fits.caption.unwrap();
        assert_eq!(caption[1], fits.title[1] + m.title.line);
        assert_eq!(fits.rect[3], 2.0 * m.pad_y + m.title.line + m.caption.line);
        let cut = place(&m, &bar(), 100.0, Some(2000.0), |_| 1);
        assert!(cut.caption_cut);
        assert_eq!(cut.caption.unwrap()[2], cut.title[2]);
    }

    #[test]
    fn without_a_bar_it_sits_on_the_content_corner() {
        let m = metrics();
        let p = place(&m, &Anchor::Corner, 100.0, Some(80.0), |_| 1);
        assert_eq!(p.rect[0] + p.rect[2], m.content_right);
        assert_eq!(p.rect[1], m.content_top);
        let wide = place(&m, &Anchor::Corner, 5000.0, None, |_| 7);
        // Up to half the content width.
        assert_eq!(
            wide.rect[0],
            m.content_right - (m.content_right - m.content_left) / 2.0
        );
        assert_eq!(wide.title_lines, 7);
    }

    #[test]
    fn the_icon_is_centred_on_the_card() {
        let m = metrics();
        let p = place(&m, &bar(), 100.0, Some(80.0), |_| 1);
        assert_eq!(p.icon[1] + p.icon[3] / 2.0, p.rect[1] + p.rect[3] / 2.0);
        assert_eq!(p.icon[0], p.rect[0] + m.stripe + m.pad_x);
    }

    #[test]
    fn scales_with_the_host() {
        let m = Metrics::new(&Layout::new(XBOX), 2.0);
        assert_eq!(
            (m.pad_y, m.pad_x, m.content_right),
            (16.0, 32.0, 2.0 * Layout::new(XBOX).content_right)
        );
    }

    #[test]
    fn tabs_right_counts_the_widest_expansion() {
        assert_eq!(tabs_right(100.0, 10.0, &[]), None);
        // 28 + 28 + 28 collapsed, the second grows by 40, two gaps: 144 wide, centred on 100.
        let right = tabs_right(100.0, 10.0, &[[28.0, 50.0], [28.0, 68.0], [28.0, 28.0]]);
        assert_eq!(right, Some(172.0));
    }

    #[test]
    fn kinds_round_trip() {
        for kind in [Kind::Done, Kind::Info] {
            assert_eq!(Kind::parse(kind.name()), Some(kind));
        }
        assert_eq!(Kind::parse("x"), None);
    }
}
