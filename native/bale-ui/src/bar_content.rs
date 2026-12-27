//! What a bar shows (ui-components.md B.4 Top bar, Back bar): the shell's top bar with its tabs and avatar, and the back bar of
//! the other pages. Both are the same picture at the same place; `win::topbar` draws it. The sizes come from [`Layout`], the
//! widths of the text from who draws it.

use crate::icon::Icon;
use crate::layout::{Layout, Shade, color};
use crate::shell_content;

/// The wordmark, or the line after it, in epx.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wordmark {
    pub rect: [f32; 4],
    pub text: String,
    pub size: f32,
    pub line: f32,
    pub spacing: f32,
    pub color: u32,
}

/// The tabs' shared look, in epx and ARGB.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Style {
    pub center: f32,
    pub top: f32,
    pub height: f32,
    pub gap: f32,
    pub icon: f32,
    pub icon_inset: f32,
    pub label_left: f32,
    /// The label's top in the tab and its line height (every button's label is lifted; ui-components.md B.4).
    pub label_top: f32,
    pub label_line: f32,
    pub label_size: f32,
    pub label_color: u32,
    pub pill_color: u32,
    pub cursor_color: u32,
    pub cursor_width: f32,
    pub mark_color: u32,
    pub mark_height: f32,
    pub fade_ms: f32,
    pub move_ms: f32,
}

/// One tab: what it shows, its widths and marks collapsed and expanded, and its state now.
#[derive(Clone, Debug, PartialEq)]
pub struct Tab {
    pub icon: Icon,
    pub title: String,
    pub widths: [f32; 2],
    /// `[x, y, width]` collapsed and expanded.
    pub marks: [[f32; 3]; 2],
    pub state: TabState,
    /// The tab's fixed right edge (the back bar's Back): it grows toward the centre, outside the centred group.
    pub right: Option<f32>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TabState {
    pub current: bool,
    pub expanded: bool,
    /// The focus outline: the focused tab's; the tab whose menu has focus stays expanded without it (TB-8).
    pub cursor: bool,
    pub pill: f32,
    pub ink: f32,
}

/// The avatar at the bar's right end: a translucent circle, the profile's picture or initial, and a ring that thickens and
/// whitens on focus. In epx and ARGB.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Avatar {
    pub rect: [f32; 4],
    pub initial: String,
    pub size: f32,
    pub initial_color: u32,
    pub fill: u32,
    pub ring: u32,
    pub ring_focused: u32,
    pub focused: bool,
    /// The picture's file; empty for the initial.
    pub picture: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Content {
    pub avatar: Avatar,
    pub wordmark: Wordmark,
    pub style: Style,
    pub tabs: Vec<Tab>,
    /// The shadow under the icons and the avatar's initial, in epx.
    pub shade: Shade,
    pub wordmark_shade: Shade,
    /// The line after the wordmark on the sign-in and profile pages; none when empty.
    pub tagline: Wordmark,
}

impl Content {
    /// The same bar apart from the tabs' states: those animate, anything else draws again.
    pub fn same_shape(&self, other: &Self) -> bool {
        let strip = |content: &Self| {
            let mut content = content.clone();
            for tab in &mut content.tabs {
                tab.state = TabState::default();
            }
            content.avatar = Avatar::default();
            content
        };
        strip(self) == strip(other)
    }
}

/// A back bar: which page it stands on decides both.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Back {
    /// There is somewhere to go back to.
    pub is_shown: bool,
    pub has_focus: bool,
    /// The page has no bar of the shell's to come back to, and says what Bale is.
    pub has_tagline: bool,
}

/// A piece of the bar's text whose width is asked for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Measured<'a> {
    /// In bold, with [`spacing`] after each letter.
    Wordmark,
    /// In the body's regular weight.
    Label(&'a str),
}

pub const WORDMARK: &str = "BALE";
const TAGLINE: &str = "a client for Silo";
/// Back's name, drawn and read out.
pub const BACK: &str = "Back";

/// The line of a text in the body size, as XAML measured Inter's at the console's scale of 2.
pub const LINE: f32 = 15.0;

const INITIAL: u32 = 0xFFED_EDED;
/// The avatar's circle, and its ring without focus.
const AVATAR: u32 = 0x2EFF_FFFF;

/// Pills and icons (TB-7): the current tab's, and the others' while focus is outside and inside the bar.
const PILL_CURRENT: [f32; 2] = [0.45, 0.90];
const PILL: [f32; 2] = [0.35, 0.70];
const INK: [f32; 2] = [0.35, 1.0];

/// TM-13, and TM-1.
const FADE_MS: f32 = 150.0;
const MOVE_MS: f32 = 120.0;

/// Inter's ascent and descent in the units of its em: a label's ink ends that far down.
const ASCENT: f32 = 1984.0;
const DESCENT: f32 = 494.0;
const EM: f32 = 2048.0;

/// The bar's box in the window: left, top, width and height.
pub fn place(l: &Layout) -> [f32; 4] {
    let width = l.content_right - l.content_left;
    [l.content_left, l.safe_top(), width, l.bar_height]
}

/// After each of the wordmark's letters: XAML keeps it in thousandths of the size.
pub fn spacing(l: &Layout) -> f32 {
    let size = l.body.size;
    (1000.0 * (l.gap_s / 2.0) / size).round() / 1000.0 * size
}

/// A bar's room for a toast, from the bar's box to the window's.
pub fn in_window(l: &Layout, (control, limit): ([f32; 4], f32)) -> ([f32; 4], f32) {
    let [left, top, ..] = place(l);
    let [x, y, width, height] = control;
    ([left + x, top + y, width, height], left + limit)
}

/// The shell's bar. `picture`: the avatar's file. `mark`: the colour under the current tab.
pub fn top_bar(
    l: &Layout,
    shown: &shell_content::Bar,
    picture: &str,
    mark: u32,
    width: &dyn Fn(Measured) -> f32,
) -> Content {
    let [_, _, bar_width, bar_height] = place(l);
    let is_active = usize::from(shown.is_active);
    let tab = |tab: &shell_content::Tab| {
        let label = width(Measured::Label(tab.title));
        Tab {
            icon: tab.icon,
            title: tab.title.to_owned(),
            widths: [l.bar_height, expanded_width(l, label)],
            marks: [collapsed_mark(l), expanded_mark(l, label)],
            state: TabState {
                current: tab.is_current,
                expanded: tab.is_expanded,
                cursor: tab.has_focus,
                pill: if tab.is_current { PILL_CURRENT } else { PILL }[is_active],
                ink: if tab.is_current { 1.0 } else { INK[is_active] },
            },
            right: None,
        }
    };
    Content {
        avatar: Avatar {
            rect: [bar_width - bar_height, 0.0, bar_height, bar_height],
            initial: shown.initial.clone(),
            size: l.body.size,
            initial_color: INITIAL,
            fill: AVATAR,
            ring: AVATAR,
            ring_focused: INITIAL,
            focused: shown.avatar_has_focus,
            picture: picture.to_owned(),
        },
        tabs: shown.tabs.iter().map(tab).collect(),
        ..without_tabs(l, mark, width)
    }
}

/// A page's own bar.
pub fn back_bar(l: &Layout, back: Back, width: &dyn Fn(Measured) -> f32) -> Content {
    let bare = without_tabs(l, 0, width);
    let state = usize::from(back.has_focus);
    let label = width(Measured::Label(BACK));
    let tab = Tab {
        icon: Icon::Undo2,
        title: BACK.to_owned(),
        widths: [l.bar_height, expanded_width(l, label)],
        marks: [collapsed_mark(l), expanded_mark(l, label)],
        state: TabState {
            current: false,
            expanded: back.has_focus,
            cursor: back.has_focus,
            pill: PILL[state],
            ink: INK[state],
        },
        right: Some(place(l)[2]),
    };
    let tagline = Wordmark {
        rect: [
            bare.wordmark.rect[2] + l.gap_s,
            (l.bar_height - LINE) / 2.0,
            width(Measured::Label(TAGLINE)),
            LINE,
        ],
        text: TAGLINE.to_owned(),
        size: l.body.size,
        line: LINE,
        spacing: 0.0,
        color: color::QUATERNARY,
    };
    Content {
        tabs: back.is_shown.then_some(tab).into_iter().collect(),
        tagline: if back.has_tagline {
            tagline
        } else {
            Wordmark::default()
        },
        ..bare
    }
}

/// The wordmark at the left end, and what every tab has.
fn without_tabs(l: &Layout, mark: u32, width: &dyn Fn(Measured) -> f32) -> Content {
    let height = l.bar_height;
    Content {
        wordmark: Wordmark {
            rect: [0.0, (height - LINE) / 2.0, width(Measured::Wordmark), LINE],
            text: WORDMARK.to_owned(),
            size: l.body.size,
            line: LINE,
            spacing: spacing(l),
            color: color::PRIMARY,
        },
        style: Style {
            center: place(l)[2] / 2.0,
            top: 0.0,
            height,
            gap: l.gap_s,
            icon: l.top_bar_icon,
            icon_inset: icon_inset(l),
            label_left: label_left(l),
            label_top: (height - LINE) / 2.0 - l.label_lift,
            label_line: LINE,
            label_size: l.body.size,
            label_color: color::PRIMARY,
            pill_color: color::BAR_PILL,
            cursor_color: color::PRIMARY,
            cursor_width: l.top_bar_cursor,
            mark_color: mark,
            mark_height: l.top_bar_mark_height,
            fade_ms: FADE_MS,
            move_ms: MOVE_MS,
        },
        shade: Shade {
            color: color::ARTWORK_SHADOW,
            opacity: color::ARTWORK_SHADOW_ALPHA,
            blur: l.artwork_shadow_blur,
            y: l.artwork_shadow_y,
        },
        wordmark_shade: Shade {
            color: color::ARTWORK_SHADOW,
            opacity: 0.35,
            blur: l.units(1.5),
            y: 0.0,
        },
        ..Content::default()
    }
}

fn icon_inset(l: &Layout) -> f32 {
    (l.bar_height - l.top_bar_icon) / 2.0
}

fn label_left(l: &Layout) -> f32 {
    icon_inset(l) + l.top_bar_icon + l.units(3.0)
}

fn expanded_width(l: &Layout, label: f32) -> f32 {
    label_left(l) + label + l.units(6.0)
}

/// The mark lies halfway between the ink's end and the tab's.
fn mark_top(l: &Layout, ink_bottom: f32) -> f32 {
    (ink_bottom + l.bar_height - l.top_bar_mark_height) / 2.0
}

/// As wide as the icon's ink: Lucide's icons fill 4 to 20 of their 24 units, and end at 22.
fn collapsed_mark(l: &Layout) -> [f32; 3] {
    let unit = l.top_bar_icon / 24.0;
    let left = icon_inset(l) + 4.0 * unit;
    let ink_bottom = icon_inset(l) + 22.0 * unit;
    [left, mark_top(l, ink_bottom), 16.0 * unit]
}

fn expanded_mark(l: &Layout, label: f32) -> [f32; 3] {
    let ink_bottom = (l.bar_height + l.body.size * (ASCENT - DESCENT) / EM) / 2.0;
    [label_left(l), mark_top(l, ink_bottom), label]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::XBOX;

    fn width(text: Measured) -> f32 {
        match text {
            Measured::Wordmark => 44.5,
            Measured::Label(text) => text.len() as f32 * 6.0,
        }
    }

    fn near(a: f32, b: f32) {
        assert!((a - b).abs() < 0.01, "{a} is not {b}");
    }

    fn shown() -> shell_content::Bar {
        let tab = |icon, title, is_current, has_focus| shell_content::Tab {
            icon,
            title,
            is_current,
            is_expanded: has_focus,
            has_focus,
        };
        shell_content::Bar {
            tabs: vec![
                tab(Icon::House, "Home", true, false),
                tab(Icon::Film, "Movies", false, true),
            ],
            is_active: true,
            initial: "V".to_owned(),
            avatar_has_focus: false,
        }
    }

    #[test]
    fn the_bar_lies_between_the_content_edges_at_the_safe_top() {
        assert_eq!(place(&Layout::new(XBOX)), [54.0, 27.0, 852.0, 28.0]);
    }

    #[test]
    fn the_top_bar_has_the_places_that_the_host_sent() {
        let l = Layout::new(XBOX);
        let bar = top_bar(&l, &shown(), "", 0xFFE3_B54B, &width);
        assert_eq!(bar.wordmark.rect, [0.0, 6.5, 44.5, 15.0]);
        assert_eq!((bar.wordmark.size, bar.wordmark.line), (12.0, 15.0));
        near(bar.wordmark.spacing, 3.996);
        let s = &bar.style;
        assert_eq!((s.center, s.top, s.height, s.gap), (426.0, 0.0, 28.0, 8.0));
        assert_eq!((s.icon, s.icon_inset, s.label_left), (16.0, 6.0, 28.0));
        assert_eq!((s.label_top, s.label_line, s.label_size), (6.0, 15.0, 12.0));
        assert_eq!((s.cursor_width, s.mark_height), (2.0, 1.5));
        assert_eq!((s.fade_ms, s.move_ms), (150.0, 120.0));
        assert_eq!((s.pill_color, s.mark_color), (0xFF2A_2C31, 0xFFE3_B54B));
        assert_eq!(bar.tabs[1].widths, [28.0, 76.0]);
        let [collapsed, expanded] = bar.tabs[1].marks;
        near(collapsed[0], 8.667);
        near(collapsed[1], 23.583);
        near(collapsed[2], 10.667);
        near(expanded[0], 28.0);
        near(expanded[1], 22.433);
        near(expanded[2], 36.0);
        assert_eq!(bar.avatar.rect, [824.0, 0.0, 28.0, 28.0]);
        assert_eq!(
            (bar.shade.opacity, bar.shade.blur, bar.shade.y),
            (0.45, 3.0, 1.0)
        );
        let under = bar.wordmark_shade;
        assert_eq!((under.opacity, under.blur, under.y), (0.35, 3.0, 0.0));
        assert!(bar.tagline.text.is_empty());
    }

    /// TB-7.
    #[test]
    fn the_tabs_stand_out_more_while_focus_is_in_the_bar() {
        let l = Layout::new(XBOX);
        let states = |is_active| {
            let shown = shell_content::Bar {
                is_active,
                ..shown()
            };
            let bar = top_bar(&l, &shown, "", 0, &width);
            [0, 1].map(|tab| (bar.tabs[tab].state.pill, bar.tabs[tab].state.ink))
        };
        assert_eq!(states(false), [(0.45, 1.0), (0.35, 0.35)]);
        assert_eq!(states(true), [(0.90, 1.0), (0.70, 1.0)]);
    }

    /// TB-8.
    #[test]
    fn the_tab_of_an_open_menu_keeps_its_title_without_the_outline() {
        let mut shown = shown();
        shown.tabs[1].has_focus = false;
        let bar = top_bar(&Layout::new(XBOX), &shown, "", 0, &width);
        let state = bar.tabs[1].state;
        assert!(state.expanded && !state.cursor);
    }

    #[test]
    fn a_toasts_room_is_told_in_the_window() {
        let l = Layout::new(XBOX);
        let [left, top, ..] = place(&l);
        let (control, limit) = in_window(&l, ([824.0, 0.0, 28.0, 28.0], 500.0));
        assert_eq!(control, [left + 824.0, top, 28.0, 28.0]);
        near(limit, left + 500.0);
    }

    #[test]
    fn focus_and_the_avatar_leave_the_bar_its_shape() {
        let l = Layout::new(XBOX);
        let before = top_bar(&l, &shown(), "", 0, &width);
        let mut other = shown();
        other.tabs[1].has_focus = false;
        other.avatar_has_focus = true;
        assert!(before.same_shape(&top_bar(&l, &other, "picture", 0, &width)));
        other.tabs.pop();
        assert!(!before.same_shape(&top_bar(&l, &other, "", 0, &width)));
    }

    #[test]
    fn a_back_bar_has_back_at_the_content_edge_and_no_mark() {
        let l = Layout::new(XBOX);
        let at_rest = Back {
            is_shown: true,
            ..Back::default()
        };
        let bar = back_bar(&l, at_rest, &width);
        let [tab] = &bar.tabs[..] else {
            panic!("one tab");
        };
        assert_eq!((tab.right, tab.widths), (Some(852.0), [28.0, 64.0]));
        assert_eq!((tab.state.pill, tab.state.ink), (0.35, 0.35));
        assert!(!tab.state.current && !tab.state.expanded && !tab.state.cursor);
        assert_eq!(bar.style.mark_color, 0);
        assert_eq!(bar.avatar, Avatar::default());
        assert!(bar.tagline.text.is_empty());

        let focused = Back {
            has_focus: true,
            ..at_rest
        };
        let state = back_bar(&l, focused, &width).tabs[0].state;
        assert_eq!((state.pill, state.ink), (0.70, 1.0));
        assert!(state.expanded && state.cursor);
    }

    #[test]
    fn a_page_before_the_shell_says_what_bale_is_and_may_have_no_back() {
        let back = Back {
            has_tagline: true,
            ..Back::default()
        };
        let bar = back_bar(&Layout::new(XBOX), back, &width);
        assert!(bar.tabs.is_empty());
        assert_eq!(bar.tagline.text, "a client for Silo");
        assert_eq!(bar.tagline.rect, [52.5, 6.5, 102.0, 15.0]);
        assert_eq!((bar.tagline.size, bar.tagline.color), (12.0, 0xFF8A_8E96));
    }
}
