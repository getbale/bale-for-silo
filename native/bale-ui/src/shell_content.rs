//! What the shell shows over the page under it (ui-components.md B.4): its bar, the pill of a server that doesn't answer, and
//! the menus that open from the bar. `win::shell` draws them.

use crate::icon::Icon;
use crate::layout::{Layout, color};
use crate::{cascade, profile_menu};

/// What the drawn shell tells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// The bar is there.
    BarOpened,
    /// It can't be drawn: there is none until the next page, or a return, tries again (ui-spec ST-6).
    BarFailed,
    /// The open menu can't be drawn.
    MenuFailed,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bar {
    pub tabs: Vec<Tab>,
    /// Focus is in the bar or in one of its menus: the tabs stand out more (TB-7).
    pub is_active: bool,
    pub initial: String,
    pub avatar_has_focus: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tab {
    pub icon: Icon,
    pub title: &'static str,
    /// Its page is under the bar.
    pub is_current: bool,
    /// It shows its title: it has focus, or its menu is open (TB-8).
    pub is_expanded: bool,
    pub has_focus: bool,
}

/// The Library or For You menu.
#[derive(Clone, Debug, PartialEq)]
pub struct Menu {
    /// The tab that it hangs from, by its place.
    pub tab: usize,
    pub menu: cascade::Menu,
    /// The row with focus, by its column and its place.
    pub focus: Option<(usize, usize)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Profile {
    pub name: String,
    pub server: String,
    pub initial: String,
    pub rows: Vec<profile_menu::Row>,
    pub focus: Option<usize>,
}

/// The top of the Library and For You menus, in the window.
const MENU_TOP: f32 = 66.0;

/// The menus' text as XAML measured it at the console's scale of 2: the rows' line, the headers' and the width of the glyph at a
/// row's end.
pub const METRICS: cascade::Metrics = cascade::Metrics {
    row_line: 15.0,
    header_line: 8.5,
    trailing_width: 10.0,
};

/// The menu as it is laid out. `tab_center`: the middle of its tab, in the window.
pub fn menu_model(menu: &Menu, tab_center: f32, window: f32) -> cascade::Model {
    let place = MenuPlace::of(&menu.menu, tab_center, window);
    cascade::Model {
        menu: menu.menu.clone(),
        left: place.left,
        top: MENU_TOP,
        center_x: place.center_x,
        focus: menu.focus,
        metrics: METRICS,
    }
}

/// Where a menu hangs under its tab, in epx of the window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MenuPlace {
    pub left: f32,
    /// The middle that it grows from, from its left.
    pub center_x: f32,
}

impl MenuPlace {
    const COLUMN: f32 = 230.0;
    /// The sections beside the libraries, and the gap before them.
    const SECOND_COLUMN: f32 = 9.0 + 150.0;
    /// As much of the window's sides stays free.
    const SAFE: f32 = 48.0;

    /// The first column is centred on the tab, as far as the window allows (TVMainTabView.swift).
    pub fn of(menu: &cascade::Menu, tab_center: f32, window: f32) -> Self {
        let left = |width: f32| {
            let most = (window - Self::SAFE - width).max(Self::SAFE);
            (tab_center - Self::COLUMN / 2.0).clamp(Self::SAFE, most)
        };
        // A library menu leaves room for its second column also when it has none.
        let (width, shown) = match menu {
            cascade::Menu::Library { libraries, .. } => {
                let both = Self::COLUMN + Self::SECOND_COLUMN;
                let shown = if libraries.is_empty() {
                    Self::COLUMN
                } else {
                    both
                };
                (both, shown)
            }
            _ => (Self::COLUMN, Self::COLUMN),
        };
        Self {
            left: left(width),
            center_x: (tab_center - left(shown)).clamp(0.0, Self::COLUMN),
        }
    }
}

/// The profile menu as it is laid out. `picture`: the avatar's file.
pub fn profile_model(l: &Layout, shown: &Profile, picture: &str) -> profile_menu::Model {
    profile_menu::Model {
        style: profile_style(l),
        name: shown.name.clone(),
        server: shown.server.clone(),
        initial: shown.initial.clone(),
        picture: picture.to_owned(),
        rows: shown.rows.clone(),
        focus: shown.focus,
    }
}

/// Where the profile menu's box starts, in the window: it ends on the content's edge, under the bar.
pub fn profile_place(l: &Layout) -> [f32; 2] {
    let top = l.safe_top() + l.bar_height + l.gap_s;
    [l.content_right - profile_style(l).width, top]
}

fn profile_style(l: &Layout) -> profile_menu::Style {
    profile_menu::Style {
        width: l.units(128.0),
        padding: l.gap_s,
        radius: l.dialog_radius,
        surface: color::PANEL,
        header_height: l.units(24.0),
        header_side: l.gap_m,
        header_bottom: l.gap_s,
        avatar: l.bar_height,
        avatar_fill: 0x29FF_FFFF,
        initial_color: color::PRIMARY,
        gap: l.units(6.0),
        row_height: l.button_height,
        row_radius: l.button_height / 2.0,
        row_side: l.gap_m,
        icon: l.units(7.0),
        body_size: l.body.size,
        body_line: l.body.line,
        caption_size: l.caption.size,
        caption_line: l.caption.line,
        // As XAML measured Inter's line at the console's scale of 2.
        label_line: 15.0,
        label_bottom: 2.0 * l.label_lift,
        name_color: color::PRIMARY,
        caption_color: color::QUATERNARY,
        text: color::PRIMARY,
        focused_text: color::FILL_FOCUSED_TEXT,
        destructive: color::DESTRUCTIVE,
        destructive_focused: 0xFFD2_2F3F,
        pill: color::FILL_FOCUSED,
        shadow: (color::ARTWORK_SHADOW, 0.5, l.units(20.0), l.units(6.0)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::XBOX;

    /// The numbers that the host sent for the console's window.
    #[test]
    fn a_menu_is_laid_out_with_the_measures_of_the_console() {
        let menu = Menu {
            tab: 2,
            menu: cascade::Menu::ForYou {
                header: String::new(),
                rows: Vec::new(),
            },
            focus: Some((0, 1)),
        };
        let model = menu_model(&menu, 480.0, 960.0);
        assert_eq!(
            (model.left, model.top, model.center_x),
            (365.0, 66.0, 115.0)
        );
        assert_eq!(model.focus, Some((0, 1)));
        assert_eq!(model.metrics.header_line, 8.5);
    }

    #[test]
    fn a_menu_hangs_centred_under_its_tab_within_the_safe_area() {
        let for_you = cascade::Menu::ForYou {
            header: String::new(),
            rows: Vec::new(),
        };
        let place = |menu, center| {
            let place = MenuPlace::of(menu, center, 960.0);
            (place.left, place.center_x)
        };
        assert_eq!(place(&for_you, 480.0), (365.0, 115.0));
        assert_eq!(place(&for_you, 100.0), (48.0, 52.0));
        assert_eq!(place(&for_you, 900.0), (682.0, 218.0));
        let library = |libraries| cascade::Menu::Library {
            header: String::new(),
            libraries,
            anchor: 0,
            current: 0,
            section_header: String::new(),
            sections: Vec::new(),
        };
        // Room for both columns, also when there is only one.
        let one = library(Vec::new());
        assert_eq!(place(&one, 900.0), (523.0, 218.0));
        let two = library(vec![cascade::Library::default(); 2]);
        assert_eq!(place(&two, 900.0), (523.0, 230.0));
    }

    #[test]
    fn the_profile_menu_ends_on_the_content_edge_under_the_bar() {
        let l = Layout::new(XBOX);
        assert_eq!(profile_place(&l), [650.0, 63.0]);
        let shown = Profile {
            name: "Viewer".to_owned(),
            focus: Some(1),
            ..Profile::default()
        };
        let model = profile_model(&l, &shown, "picture");
        let s = &model.style;
        assert_eq!((s.width, s.padding, s.radius), (256.0, 8.0, 16.0));
        assert_eq!(
            (s.header_height, s.header_side, s.avatar),
            (48.0, 16.0, 28.0)
        );
        assert_eq!((s.row_height, s.row_radius, s.icon), (40.0, 20.0, 14.0));
        assert_eq!((s.label_line, s.label_bottom, s.gap), (15.0, 1.0, 12.0));
        assert_eq!(s.shadow, (0xFF00_0000, 0.5, 40.0, 12.0));
        assert_eq!((&*model.picture, model.focus), ("picture", Some(1)));
    }
}
