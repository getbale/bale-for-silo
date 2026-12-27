//! What is on screen of the shell, and what a screen reader finds there.

use ui::shell_content as content;
use ui::{cascade, profile_menu as drawn_menu};

use super::choices::FOR_YOU;
use super::keys::Focus;
use super::library_menu::{LibraryMenu, Section, WithCollections};
use super::profile_menu::{self, Row};
use super::tabs::{Library, LibraryType, Tab};
use super::{Bar, FADE, FADE_AFTER, Menu, Request, Shell, Step};
use crate::host::{BarItem, BarItemKind};

/// A change of the drawn shell.
#[derive(Clone, Debug, PartialEq)]
pub enum Draw {
    Bar(content::Bar),
    /// The Library or For You menu; None: it closes.
    Menu(Option<content::Menu>),
    /// The menu that closed has faded out.
    MenuGone,
    Profile(Option<content::Profile>),
    /// The pill that says so while the server doesn't answer. It never has the focus, also where there is no bar.
    Offline(bool),
}

/// What was drawn last.
#[derive(Debug, Default)]
pub(super) struct Shown {
    bar: Option<content::Bar>,
    pub(super) menu: Option<content::Menu>,
    profile: Option<content::Profile>,
    is_offline: bool,
}

impl Shell {
    /// Draws what is new since the last event.
    pub(super) fn show(&mut self) {
        if self.drawn.is_offline != self.is_offline {
            self.drawn.is_offline = self.is_offline;
            self.steps.push(Step::Draw(Draw::Offline(self.is_offline)));
        }
        if self.bar == Bar::Down {
            // Its menus went with it.
            self.drawn = Shown {
                is_offline: self.is_offline,
                ..Shown::default()
            };
            return;
        }
        if self.tabs.is_empty() {
            return;
        }
        let bar = self.bar_content();
        let is_new = self.drawn.bar.as_ref() != Some(&bar);
        if is_new {
            self.drawn.bar = Some(bar.clone());
            self.steps.push(Step::Draw(Draw::Bar(bar)));
        }
        let menu = self.menu_content();
        // The tabs' widths follow the focus, and an open menu its tab.
        if self.drawn.menu != menu || (is_new && menu.is_some()) {
            if menu.is_none() {
                self.wait_for_the_fade();
            }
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

    /// A menu that closes is still drawn while it fades out.
    fn wait_for_the_fade(&mut self) {
        let ticket = self.tickets.issue();
        self.fade = Some(ticket);
        self.steps.push(Step::Wait {
            timer: FADE,
            ticket,
            after: FADE_AFTER,
        });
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

    fn bar_content(&self) -> content::Bar {
        let focused = match self.keys.focus() {
            Some(Focus::Tab(tab)) => Some(tab),
            _ => None,
        };
        let expanded = focused.or_else(|| self.menu_tab());
        let tabs = self.tabs.iter().enumerate();
        content::Bar {
            tabs: tabs
                .map(|(place, tab)| content::Tab {
                    icon: tab.icon(),
                    title: tab.title(),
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

    fn menu_content(&self) -> Option<content::Menu> {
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
        Some(content::Menu {
            tab: self.menu_tab()?,
            menu,
            focus: self.row_with_focus(),
        })
    }

    fn profile_content(&self) -> Option<content::Profile> {
        if self.menu != Some(Menu::Profile) {
            return None;
        }
        let rows = profile_menu::rows(self.requests, self.others);
        let focus = self.row_with_focus().map(|(_, row)| row);
        Some(content::Profile {
            name: self.start.name.clone(),
            server: self.start.server.clone(),
            initial: self.initial(),
            focus: focus.filter(|row| *row < rows.len()),
            rows: rows.into_iter().map(drawn_row).collect(),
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

    /// Where focus is, on a line of its own that is empty without a bar; then what the shell shows.
    pub(super) fn description(&self) -> String {
        let focus = match self.bar {
            Bar::Open => self.focus_text(),
            Bar::Coming | Bar::Down => String::new(),
        };
        format!(
            "{focus}\ntab={} tabs={} root={}",
            self.selected.map_or("none", Tab::title),
            self.tabs.len(),
            self.root.as_ref().map_or("none", |root| root.kind()),
        )
    }
}

fn drawn_row(row: Row) -> drawn_menu::Row {
    drawn_menu::Row {
        label: row.label().to_owned(),
        icon: row.icon(),
        destructive: row.is_destructive(),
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
