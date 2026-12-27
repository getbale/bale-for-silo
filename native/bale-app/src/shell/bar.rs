//! The bar's focus, keys and menus: what [`keys::ShellModel`] says is carried out here.

use ui::input::Action as Press;

use super::keys::{self, Anchor, Focus, Key, ShellModel};
use super::library_menu::LibraryMenu;
use super::profile_menu;
use super::root::{Entry, Root};
use super::tabs::Tab;
use super::{Bar, DWELL, FOLLOW, FOLLOW_AFTER, Menu, Request, Return, Shell, Step};

/// Between two things that happen: more than any dwell, so that each dwell ends at a time of its own.
const MOMENT: u64 = 1_000;

impl Shell {
    // ---- Whether there is a bar

    /// A bar that couldn't be drawn may try once more.
    pub(super) fn retry_bar(&mut self) {
        if self.bar == Bar::Down {
            self.bar = Bar::Coming;
        }
    }

    /// Without a bar there are no menus and no keys; Back still works. Focus that was on it goes to the page.
    pub(super) fn lose_bar(&mut self) {
        let had_focus = self.is_in_bar();
        self.bar = Bar::Down;
        self.menu = None;
        self.follow = None;
        self.wants_host_focus = false;
        self.keys = ShellModel::default();
        self.show_tabs();
        if had_focus {
            self.ask(Request::EnterRoot { entry: Entry::Down });
        }
    }

    // ---- Focus

    pub(super) fn is_in_bar(&self) -> bool {
        !matches!(self.keys.focus(), None | Some(Focus::Content))
    }

    /// Focus comes to the bar. `quiet`: back to what a closed menu hung from, which is not to open it again. False: there is
    /// no bar.
    pub(super) fn enter(&mut self, to: Anchor, quiet: bool) -> bool {
        if self.bar == Bar::Down || self.tabs.is_empty() {
            return false;
        }
        let now = self.now();
        let actions = self.keys.enter(to, now, quiet);
        self.act(actions);
        true
    }

    /// Up from a page leads to the selected tab, never to one beside it (TvTopMenuBar.kt).
    pub(super) fn enter_selected(&mut self, quiet: bool) -> bool {
        let selected = self.tabs.iter().position(|tab| Some(*tab) == self.selected);
        self.enter(Anchor::Tab(selected.unwrap_or_default()), quiet)
    }

    pub(super) fn return_to_avatar(&mut self) {
        self.close_menu();
        self.keys.closed();
        self.enter(Anchor::Avatar, true);
    }

    /// The viewer goes up from the page under the bar. Requests was opened from the avatar.
    pub(super) fn on_left_up(&mut self) {
        if self.root.as_ref().is_some_and(Root::is_requests) {
            self.return_to_avatar();
        } else {
            self.enter_selected(false);
        }
    }

    /// The shell is back, and focus goes where it was.
    pub(super) fn restore_focus(&mut self) {
        if std::mem::take(&mut self.comes_back_to) == Return::Avatar {
            self.return_to_avatar();
        } else {
            let entry = Entry::Restore;
            self.ask(Request::EnterRoot { entry });
        }
    }

    pub(super) fn on_host_focus(&mut self, has_focus: bool) {
        self.has_host_focus = has_focus;
        self.wants_host_focus = false;
        if !has_focus {
            self.close_menu();
            self.keys.leave();
        } else if !self.is_in_bar() {
            // The system moved it here by itself.
            if self.bar == Bar::Down || self.tabs.is_empty() {
                self.ask(Request::EnterRoot { entry: Entry::Down });
            } else if self.root.as_ref().is_some_and(Root::is_requests) {
                self.enter(Anchor::Avatar, false);
            } else {
                self.enter_selected(false);
            }
        }
    }

    // ---- Keys

    /// False: the shell has no use for it.
    pub(super) fn press(&mut self, key: Press) -> bool {
        let key = match key {
            Press::Left => Key::Left,
            Press::Right => Key::Right,
            Press::Up => Key::Up,
            Press::Down => Key::Down,
            Press::Select => Key::Select,
            Press::Back => {
                let has_menu = self.menu.is_some();
                self.close_onto_anchor();
                return has_menu;
            }
        };
        self.press_in_bar(key);
        true
    }

    pub(super) fn press_in_bar(&mut self, key: Key) {
        // Right can be faster than the sections that follow the focus.
        if key == Key::Right && self.library_row().is_some_and(|row| !self.is_anchor(row)) {
            self.follow_library();
        }
        let now = self.now();
        let actions = self.keys.key(key, now);
        self.act(actions);
    }

    fn now(&mut self) -> u64 {
        self.moment += MOMENT;
        self.moment
    }

    pub(super) fn act(&mut self, actions: Vec<keys::Action>) {
        for action in actions {
            match action {
                keys::Action::Open { menu, anchor, .. } => self.open_menu(menu, anchor),
                keys::Action::Close => self.close_menu(),
                keys::Action::Focused(focus) => self.on_focus(focus),
                keys::Action::Navigate(tab) => {
                    if let Some(tab) = self.tabs.get(tab) {
                        self.select(*tab);
                    }
                }
                keys::Action::Activate { column, row, .. } => self.choose(column, row),
            }
        }
        self.wait_for_dwell();
    }

    fn wait_for_dwell(&mut self) {
        let deadline = self.keys.deadline();
        if self.dwell == deadline {
            return;
        }
        self.dwell = deadline;
        if let Some(ticket) = deadline {
            self.steps.push(Step::Wait {
                timer: DWELL,
                ticket,
                after: std::time::Duration::from_millis(keys::DWELL_MS),
            });
        }
    }

    fn on_focus(&mut self, focus: Focus) {
        if focus == Focus::Content {
            self.close_menu();
            self.ask(Request::EnterRoot { entry: Entry::Down });
            return;
        }
        if !self.has_host_focus && !self.wants_host_focus {
            self.wants_host_focus = true;
            self.ask(Request::FocusPage);
        }
        self.says_focus = true;
        if let Some(row) = self.library_row() {
            self.follow = None;
            if !self.is_anchor(row) {
                let ticket = self.tickets.issue();
                self.follow = Some(ticket);
                self.steps.push(Step::Wait {
                    timer: FOLLOW,
                    ticket,
                    after: FOLLOW_AFTER,
                });
            }
        }
    }

    // ---- Menus

    fn open_menu(&mut self, menu: keys::Menu, anchor: Anchor) {
        self.close_menu();
        self.menu = match (menu, anchor) {
            (keys::Menu::Profile, _) => {
                self.read_requests();
                Some(Menu::Profile)
            }
            (keys::Menu::ForYou, _) => Some(Menu::ForYou),
            (keys::Menu::Library, Anchor::Tab(tab)) => self.library_menu(tab),
            (keys::Menu::Library, Anchor::Avatar) => None,
        };
        self.sync_rows();
    }

    fn library_menu(&self, tab: usize) -> Option<Menu> {
        let Tab::Library(kind) = *self.tabs.get(tab)? else {
            return None;
        };
        let tab = self.library_tab(kind)?;
        let current = self.current_library(tab);
        Some(Menu::Library(LibraryMenu::new(tab.clone(), current)))
    }

    /// The menu is gone, and focus where it is: the caller moves it.
    pub(super) fn close_menu(&mut self) {
        self.menu = None;
        self.follow = None;
    }

    /// The menu closes, and focus is on what it hung from (TvShellFocusState.kt closePanelOntoAnchor).
    pub(super) fn close_onto_anchor(&mut self) {
        let anchor = self.keys.open().map(|(_, anchor)| anchor);
        self.close_menu();
        if let Some(anchor) = anchor {
            self.enter(anchor, true);
        }
    }

    /// The model knows how many rows the open menu has.
    pub(super) fn sync_rows(&mut self) {
        let (counts, entry) = match &self.menu {
            Some(Menu::Library(menu)) => (menu.counts(&self.with_collections), menu.entry()),
            Some(Menu::ForYou) => ([super::choices::FOR_YOU.len(), 0], 0),
            Some(Menu::Profile) => {
                let rows = profile_menu::rows(self.requests, self.others);
                ([rows.len(), 0], 0)
            }
            None => return,
        };
        self.keys.set_rows(counts);
        self.keys.set_entry(entry);
    }

    /// The library with focus, by its row, in a menu with several.
    fn library_row(&self) -> Option<usize> {
        match (&self.menu, self.keys.focus()) {
            (Some(Menu::Library(menu)), Some(Focus::Row { column: 0, row })) => {
                (!menu.is_single()).then_some(row)
            }
            _ => None,
        }
    }

    fn is_anchor(&self, row: usize) -> bool {
        matches!(&self.menu, Some(Menu::Library(menu)) if menu.anchor == row)
    }

    /// The sections beside the libraries are those of the one with focus.
    pub(super) fn follow_library(&mut self) {
        self.follow = None;
        let row = self.library_row();
        if let (Some(row), Some(Menu::Library(menu))) = (row, &mut self.menu) {
            menu.anchor = row.min(menu.tab.libraries.len() - 1);
            self.sync_rows();
        }
    }
}
