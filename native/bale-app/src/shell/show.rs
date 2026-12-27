//! What is on screen of the shell, and what a screen reader finds there.

use ui::cascade;

use super::choices::FOR_YOU;
use super::keys::Focus;
use super::library_menu::{LibraryMenu, Section, WithCollections};
use super::profile_menu::{self, Row};
use super::tabs::{Library, LibraryType, Tab};
use super::{Bar, Menu, Request, Shell, Step};
use crate::host::{BarItem, BarItemKind};

/// A change of the drawn shell.
#[derive(Clone, Debug, PartialEq)]
pub enum Draw {
    Bar(BarContent),
    /// The Library or For You menu; None: it closes.
    Menu(Option<MenuContent>),
    Profile(Option<ProfileContent>),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BarContent {
    pub tabs: Vec<TabContent>,
    /// Focus is in the bar or in one of its menus: the tabs stand out more (TB-7).
    pub is_active: bool,
    pub initial: String,
    pub avatar_has_focus: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TabContent {
    pub tab: Tab,
    /// Its page is under the bar.
    pub is_current: bool,
    /// It shows its title: it has focus, or its menu is open (TB-8).
    pub is_expanded: bool,
    pub has_focus: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MenuContent {
    /// The tab that it hangs from, by its place.
    pub tab: usize,
    pub menu: cascade::Menu,
    /// The row with focus, by its column and its place.
    pub focus: Option<(usize, usize)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProfileContent {
    pub name: String,
    pub server: String,
    pub initial: String,
    pub rows: Vec<Row>,
    pub focus: Option<usize>,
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

/// What was drawn last.
#[derive(Debug, Default)]
pub(super) struct Shown {
    bar: Option<BarContent>,
    menu: Option<MenuContent>,
    profile: Option<ProfileContent>,
}

impl Shell {
    /// Draws what is new since the last event.
    pub(super) fn show(&mut self) {
        if self.bar == Bar::Down {
            // Its menus went with it.
            self.drawn = Shown::default();
            return;
        }
        if self.tabs.is_empty() {
            return;
        }
        let bar = self.bar_content();
        if self.drawn.bar.as_ref() != Some(&bar) {
            self.drawn.bar = Some(bar.clone());
            self.steps.push(Step::Draw(Draw::Bar(bar)));
        }
        let menu = self.menu_content();
        if self.drawn.menu != menu {
            self.drawn.menu.clone_from(&menu);
            self.steps.push(Step::Draw(Draw::Menu(menu)));
        }
        let profile = self.profile_content();
        if self.drawn.profile != profile {
            self.drawn.profile.clone_from(&profile);
            self.steps.push(Step::Draw(Draw::Profile(profile)));
        }
        if std::mem::take(&mut self.says_focus) {
            self.say_focus();
        }
    }

    /// The tab that the open menu hangs from, by its place.
    fn menu_tab(&self) -> Option<usize> {
        let tab = match self.menu.as_ref()? {
            Menu::Library(menu) => Tab::Library(menu.kind()),
            Menu::ForYou => Tab::ForYou,
            Menu::Profile => return None,
        };
        self.tabs.iter().position(|one| *one == tab)
    }

    fn bar_content(&self) -> BarContent {
        let focused = match self.keys.focus() {
            Some(Focus::Tab(tab)) => Some(tab),
            _ => None,
        };
        let expanded = focused.or_else(|| self.menu_tab());
        let tabs = self.tabs.iter().enumerate();
        BarContent {
            tabs: tabs
                .map(|(place, tab)| TabContent {
                    tab: *tab,
                    is_current: Some(*tab) == self.selected,
                    is_expanded: Some(place) == expanded,
                    has_focus: Some(place) == focused,
                })
                .collect(),
            is_active: self.is_in_bar() || self.menu.is_some(),
            initial: self.initial(),
            avatar_has_focus: self.keys.focus() == Some(Focus::Avatar),
        }
    }

    fn initial(&self) -> String {
        let first = self.start.name.chars().next();
        first.map_or_else(String::new, |first| {
            bale_core::dotnet::upper(first.encode_utf8(&mut [0; 4]))
        })
    }

    fn row_with_focus(&self) -> Option<(usize, usize)> {
        match self.keys.focus() {
            Some(Focus::Row { column, row }) => Some((column, row)),
            _ => None,
        }
    }

    fn menu_content(&self) -> Option<MenuContent> {
        let menu = match self.menu.as_ref()? {
            Menu::Library(menu) => library_content(menu, &self.with_collections),
            Menu::ForYou => cascade::Menu::ForYou {
                header: "FOR YOU".to_owned(),
                rows: FOR_YOU
                    .map(|(kind, title)| cascade::ForYouRow {
                        title: title.to_owned(),
                        kind,
                    })
                    .into(),
            },
            Menu::Profile => return None,
        };
        Some(MenuContent {
            tab: self.menu_tab()?,
            menu,
            focus: self.row_with_focus(),
        })
    }

    fn profile_content(&self) -> Option<ProfileContent> {
        if self.menu != Some(Menu::Profile) {
            return None;
        }
        let rows = profile_menu::rows(self.requests, self.others);
        let focus = self.row_with_focus().map(|(_, row)| row);
        Some(ProfileContent {
            name: self.start.name.clone(),
            server: self.start.server.clone(),
            initial: self.initial(),
            focus: focus.filter(|row| *row < rows.len()),
            rows,
        })
    }

    // ---- For a screen reader

    /// The names of the open menu's rows in a column.
    fn row_labels(&self, column: usize) -> Vec<String> {
        match &self.menu {
            Some(Menu::Library(menu)) => menu.labels(column, &self.with_collections),
            Some(Menu::ForYou) if column == 0 => FOR_YOU.map(|(_, title)| title.to_owned()).into(),
            Some(Menu::Profile) if column == 0 => {
                let rows = profile_menu::rows(self.requests, self.others).into_iter();
                rows.map(|row| row.label().to_owned()).collect()
            }
            _ => Vec::new(),
        }
    }

    /// The tabs, the avatar, and the rows beside the one with focus.
    fn say_focus(&mut self) {
        let tabs = self.tabs.iter().map(|tab| BarItem {
            kind: BarItemKind::Tab,
            name: tab.title().to_owned(),
            selected: Some(*tab) == self.selected,
        });
        let mut items: Vec<_> = tabs.collect();
        items.push(BarItem {
            kind: BarItemKind::Avatar,
            name: "Profile".to_owned(),
            selected: false,
        });
        let focused = match self.keys.focus() {
            Some(Focus::Tab(tab)) => Some(tab),
            Some(Focus::Avatar) => Some(self.tabs.len()),
            Some(Focus::Row { column, row }) => {
                let first = items.len();
                let labels = self.row_labels(column).into_iter();
                items.extend(labels.map(|name| BarItem {
                    kind: BarItemKind::Row,
                    name,
                    selected: false,
                }));
                Some(first + row).filter(|place| *place < items.len())
            }
            Some(Focus::Content) | None => None,
        };
        // A page that takes the focus after this is read out after it too.
        let enters = |step: &Step| matches!(step, Step::Ask(Request::EnterRoot { .. }));
        let place = self.steps.iter().position(enters);
        let says = Step::Ask(Request::BarItems { items, focused });
        self.steps.insert(place.unwrap_or(self.steps.len()), says);
    }

    // ---- For the debug server

    /// Where focus is in the bar, in the words that scripts read.
    pub fn focus_text(&self) -> String {
        let focus = match self.keys.focus() {
            None => "none".to_owned(),
            Some(Focus::Content) => "page".to_owned(),
            Some(Focus::Tab(tab)) => format!("tab{tab}"),
            Some(Focus::Avatar) => "avatar".to_owned(),
            Some(Focus::Row { column, row }) => {
                let labels = self.row_labels(column);
                let label = labels.get(row).map(|label| format!(" \"{label}\""));
                format!("row column{column} row{row}{}", label.unwrap_or_default())
            }
        };
        let menu = match &self.menu {
            None => "none",
            Some(Menu::Library(_)) => "library",
            Some(Menu::ForYou) => "for-you",
            Some(Menu::Profile) => "profile",
        };
        format!("rust shell {focus} menu={menu}")
    }

    pub(super) fn description(&self) -> String {
        format!(
            "{} tab={} tabs={} root={}",
            self.focus_text(),
            self.selected.map_or("none", Tab::title),
            self.tabs.len(),
            self.root.as_ref().map_or("none", |root| root.kind()),
        )
    }
}

fn library_content(menu: &LibraryMenu, known: &WithCollections) -> cascade::Menu {
    let sections = menu.sections(known).into_iter();
    let libraries = menu.tab.libraries.iter().enumerate();
    cascade::Menu::Library {
        header: menu.header(),
        libraries: if menu.is_single() {
            Vec::new()
        } else {
            let row = |(place, library): (usize, &Library)| cascade::Library {
                name: library.name.clone().unwrap_or_default(),
                glyph: glyph(menu.kind(), library.is_mixed).to_owned(),
                trailing: if place == menu.current {
                    CHECK
                } else {
                    CHEVRON
                }
                .to_owned(),
            };
            libraries.map(row).collect()
        },
        anchor: if menu.is_single() { 0 } else { menu.anchor },
        current: if menu.is_single() { 0 } else { menu.current },
        section_header: menu.section_header(),
        sections: sections
            .map(|section| cascade::Section {
                title: section.title().to_owned(),
                kind: match section {
                    Section::Recommended => cascade::SectionKind::Recommended,
                    Section::Browse => cascade::SectionKind::Browse,
                    Section::Collections => cascade::SectionKind::Collections,
                },
            })
            .collect(),
    }
}

/// Of the system's icon font: on the library that the tab shows, and on the others.
const CHECK: &str = "\u{E73E}";
const CHEVRON: &str = "\u{E76C}";

/// Of the same font: a stack for a library with films and series.
fn glyph(kind: LibraryType, is_mixed: bool) -> &'static str {
    match kind {
        _ if is_mixed => "\u{E8C8}",
        LibraryType::Movies => "\u{E8B2}",
        LibraryType::Series => "\u{E7F4}",
        LibraryType::Music => "\u{EC4F}",
        LibraryType::Audiobooks => "\u{E736}",
    }
}
