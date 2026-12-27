//! What a tab and a menu's row do.

use bale_core::grid_calls::PersonalList;
use ui::cascade::ForYouKind;

use super::calls::Call;
use super::library_menu::{self, LibraryMenu, Section};
use super::profile_menu::{self, Row};
use super::root::{Entry, Over, Root};
use super::tabs::{self, Library, LibraryTab, LibraryType, Tab};
use super::{Asks, Menu, Request, Return, Shell};

/// For You's rows (TVTopMenuBar.swift).
pub(super) const FOR_YOU: [(ForYouKind, &str); 3] = [
    (ForYouKind::Watchlist, "Watchlist"),
    (ForYouKind::Favorites, "Favorites"),
    (ForYouKind::Recommendations, "Recommendations"),
];

impl Shell {
    // ---- Tabs

    /// The bar has the tabs of the libraries, as the viewer wants them.
    pub(super) fn show_tabs(&mut self) {
        let Some(libraries) = &self.libraries else {
            return;
        };
        self.tabs = tabs::shown(libraries, self.audiobooks);
        let kinds = self.tabs.iter().map(|tab| tab.kind());
        self.keys.set_tabs(kinds.collect());
    }

    /// The tab's page takes the place of what is under the bar.
    pub(super) fn select(&mut self, tab: Tab) {
        self.close_menu();
        self.selected = Some(tab);
        let root = match tab {
            Tab::Search => Root::Search,
            Tab::Home => Root::Home,
            Tab::ForYou => Root::ForYou,
            Tab::Calendar => Root::Calendar,
            Tab::Library(kind) => {
                let Some(tab) = self.library_tab(kind) else {
                    return;
                };
                let library = &tab.libraries[self.current_library(tab)];
                Root::of_library(tab, library, Section::Recommended)
            }
        };
        self.show_root(root);
    }

    pub(super) fn library_tab(&self, kind: LibraryType) -> Option<&LibraryTab> {
        self.libraries.iter().flatten().find(|tab| tab.kind == kind)
    }

    /// The library that a tab shows, by its place: the chosen one, or the server's first.
    pub(super) fn current_library(&self, tab: &LibraryTab) -> usize {
        let chosen = self.chosen.get(&tab.kind);
        let mut libraries = tab.libraries.iter();
        libraries
            .position(|library| Some(&library.id) == chosen)
            .unwrap_or_default()
    }

    // ---- The page under the bar

    fn show_root(&mut self, root: Root) {
        self.root = Some(root);
        if self.is_on_screen {
            self.ask_for_root();
        } else {
            self.is_root_due = true;
        }
    }

    pub(super) fn ask_for_root(&mut self) {
        if let Some(root) = self.root.clone() {
            self.ask(Request::ShowRoot { root });
        }
    }

    fn enter_root(&mut self, entry: Entry) {
        self.ask(Request::EnterRoot { entry });
    }

    // ---- Rows

    pub(super) fn choose(&mut self, column: usize, row: usize) {
        match self.menu.clone() {
            Some(Menu::Library(menu)) => self.choose_in_library(&menu, column, row),
            Some(Menu::ForYou) if column == 0 => self.choose_for_you(row),
            Some(Menu::Profile) if column == 0 => {
                let rows = profile_menu::rows(self.requests, self.others);
                if let Some(row) = rows.get(row) {
                    self.choose_in_profile(*row);
                }
            }
            _ => {}
        }
        // Focus was on a row that is gone.
        if self.menu.is_none() {
            self.keys.closed();
        }
    }

    fn choose_in_library(&mut self, menu: &LibraryMenu, column: usize, row: usize) {
        match menu.row(column, row, &self.with_collections) {
            Some(library_menu::Row::Library(library)) => {
                self.keep_library(menu.kind(), &library);
                self.select(Tab::Library(menu.kind()));
            }
            Some(library_menu::Row::Section(library, section)) => {
                self.keep_library(menu.kind(), &library);
                self.selected = Some(Tab::Library(menu.kind()));
                self.close_menu();
                let root = Root::of_library(&menu.tab, &library, section);
                // Recommended starts anew, the others stay as they are.
                if section != Section::Recommended && self.root.as_ref() == Some(&root) {
                    self.enter_root(Entry::Restore);
                } else {
                    self.show_root(root);
                }
            }
            None => {}
        }
    }

    fn keep_library(&mut self, tab: LibraryType, library: &Library) {
        self.chosen.insert(tab, library.id.clone());
        self.call(Call::KeepLibrary {
            profile: self.start.profile.clone(),
            tab,
            library: library.id.clone(),
        });
    }

    fn choose_for_you(&mut self, row: usize) {
        let Some((kind, _)) = FOR_YOU.get(row) else {
            return;
        };
        // The tab has the focus until the page's first card can take it (TvMainShell.kt moveFocusToContent).
        self.close_onto_anchor();
        match kind {
            ForYouKind::Recommendations => self.select(Tab::ForYou),
            ForYouKind::Watchlist => self.show_saved_list(PersonalList::Watchlist, false),
            ForYouKind::Favorites => self.show_saved_list(PersonalList::Favorites, false),
        }
    }

    fn show_saved_list(&mut self, list: PersonalList, fallback: bool) {
        self.selected = Some(Tab::ForYou);
        self.close_menu();
        let root = self.root.as_ref();
        if root.is_some_and(|root| root.is_saved_list(list)) {
            self.enter_root(if fallback {
                Entry::AgainAsFallback
            } else {
                Entry::Again
            });
        } else {
            self.show_root(Root::saved_list(list, fallback));
        }
    }

    /// For You has nothing to recommend: the Watchlist takes its place, unless the viewer chose another page meanwhile.
    pub(super) fn show_stand_in(&mut self) {
        if self.selected == Some(Tab::ForYou) && self.root == Some(Root::ForYou) {
            self.show_saved_list(PersonalList::Watchlist, true);
        }
    }

    fn choose_in_profile(&mut self, row: Row) {
        // Whoever is about to be signed out can still switch, and nothing else about accounts.
        if self.is_signing_out && matches!(row, Row::AddProfile | Row::ChangeAccount | Row::SignOut)
        {
            return;
        }
        self.close_menu();
        match row {
            Row::History => self.open_over(Over::History, Return::Avatar),
            Row::Requests => self.open_requests(Root::Requests),
            Row::Settings => self.open_over(Over::Settings, Return::Home),
            Row::SwitchProfile => self.open_profiles(false),
            Row::AddProfile => self.open_profiles(true),
            Row::ChangeAccount => self.open_over(Over::ChangeAccount, Return::Avatar),
            Row::SignOut => {
                self.asks = Some(Asks::SignOut);
                self.ask(Request::SignOut);
            }
        }
    }

    pub(super) fn open_over(&mut self, page: Over, comes_back_to: Return) {
        self.comes_back_to = comes_back_to;
        self.ask(Request::OpenOver { page });
    }

    fn open_profiles(&mut self, adds: bool) {
        self.ask(Request::OpenOver {
            page: Over::Profiles { adds },
        });
    }

    fn open_requests(&mut self, root: Root) {
        self.comes_back_to = Return::Page;
        if self.root.as_ref().is_some_and(Root::is_requests) {
            self.enter_root(Entry::Again);
        } else {
            self.show_root(root);
        }
    }
}

#[cfg(any(test, feature = "debug-probes"))]
impl Shell {
    pub(super) fn open_from_afar(&mut self, page: Over) {
        self.close_menu();
        self.keys.closed();
        match page {
            Over::Settings => self.open_over(page, Return::Home),
            Over::Profiles { adds } => self.open_profiles(adds),
            // Focus was on the page, and comes back to it.
            Over::History | Over::ChangeAccount => self.open_over(page, Return::Page),
        }
    }

    pub(super) fn go_to_tab(&mut self, title: &str) {
        let tab = self.tabs.iter().find(|tab| tab.title() == title);
        if let Some(tab) = tab.copied() {
            self.select(tab);
            self.keys.closed();
        }
    }

    pub(super) fn show_requests_sample(&mut self) {
        if !self.root.as_ref().is_some_and(Root::is_requests) {
            self.close_menu();
            self.keys.closed();
            self.open_requests(Root::RequestsSample);
        }
    }
}
