//! The shell top bar's key and focus model (ui-spec B.4 Top bar, Library and For You menus, Profile menu): which tab,
//! the avatar or which menu row has focus, which menu is open and from where, and the dwell that opens a menu after
//! focus rests on its tab. Platform-neutral and not wired yet (rust-shell retiring the XAML bar, step 1): it is the
//! behaviour ShellPage's XAML has today (ShellPage.xaml.cs OnTabFocus, ShellPage.Library.cs OnLibraryCascadeKeyDown,
//! ShellPage.ForYou.cs OnForYouCascadeKeyDown, ShellPage.Profile.cs, TopMenuPreviewTiming), so that the host can move
//! keys here without a change anyone sees.
//!
//! The host keeps what the rows are, routes and actions: it tells the model the tabs and each menu column's row count,
//! sends keys and the time, and acts on the returned [`Action`]s. Times are milliseconds on any monotonic clock.

/// A menu that opens under the bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Menu {
    /// A library tab's two columns: its libraries (0) and the focused library's sections (1).
    Library,
    ForYou,
    Profile,
}

/// What a tab opens on dwell, if anything.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabKind {
    Plain,
    Library,
    ForYou,
}

/// Where a menu hangs from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Anchor {
    Tab(usize),
    Avatar,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focus {
    /// Below the bar: the page.
    Content,
    Tab(usize),
    Avatar,
    Row {
        column: usize,
        row: usize,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Left,
    Right,
    Up,
    Down,
    Select,
    /// Back or Escape (the profile menu acts on its release, as XAML: the host sends this on key up there).
    Back,
    /// The gamepad Menu or Application key: closes a library or For You menu.
    Menu,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Show `menu` hanging from `anchor`, without focus in it (a preview) or with focus on its first row.
    Open {
        menu: Menu,
        anchor: Anchor,
        entered: bool,
    },
    Close,
    /// Focus moved; the host draws it (and, for a library row, shows that library's sections).
    Focused(Focus),
    /// Select on a tab: go to it.
    Navigate(usize),
    /// Select on a menu row.
    Activate {
        menu: Menu,
        column: usize,
        row: usize,
    },
}

/// TopMenuPreviewTiming: 120 ms from focus to preview; a showing library or For You menu swaps at once; the profile
/// menu always waits.
pub const DWELL_MS: u64 = 120;

#[derive(Clone, Debug, Default)]
pub struct ShellModel {
    tabs: Vec<TabKind>,
    focus: Option<Focus>,
    open: Option<(Menu, Anchor, bool)>,
    /// Each column's rows for the open menu (column 1 empty for For You, the profile menu and a single library).
    rows: [usize; 2],
    /// The library row whose sections column 1 shows, to go back to with Left.
    library_row: usize,
    dwell: Option<(Anchor, u64)>,
    /// The anchor focus was put back on when a menu closed: it must not dwell-open the menu again until focus leaves.
    suppressed: Option<Anchor>,
    /// The row focus enters a menu on (a library menu: the current library's).
    entry: usize,
}

impl ShellModel {
    pub fn new(tabs: Vec<TabKind>) -> Self {
        Self {
            tabs,
            ..Self::default()
        }
    }

    pub fn focus(&self) -> Option<Focus> {
        self.focus
    }

    pub fn open(&self) -> Option<(Menu, Anchor)> {
        self.open.map(|(menu, anchor, _)| (menu, anchor))
    }

    /// The time the pending dwell ends, for the host's timer.
    pub fn deadline(&self) -> Option<u64> {
        self.dwell.map(|(_, at)| at)
    }

    /// The open menu's row counts (the host rebuilt it: a library's sections, Requests appearing). Focus stays in range.
    pub fn set_rows(&mut self, columns: [usize; 2]) {
        self.rows = columns;
        self.library_row = self.library_row.min(columns[0].saturating_sub(1));
        if let Some(Focus::Row { column, row }) = self.focus {
            let count = columns[column];
            if columns == [0, 0] {
                self.back_to_preview();
            } else if count == 0 {
                self.focus = Some(Focus::Row {
                    column: 1 - column,
                    row: if column == 1 { self.library_row } else { 0 },
                });
            } else if row >= count {
                self.focus = Some(Focus::Row {
                    column,
                    row: count - 1,
                });
            }
        }
    }

    /// Focus came to the bar from outside (Up from the page, a restore): `to` is a tab or the avatar. `quiet`: the host
    /// put focus back on the anchor of a menu it closed (Back, a page's return), which must not dwell it open again.
    pub fn enter(&mut self, to: Anchor, now: u64, quiet: bool) -> Vec<Action> {
        let mut out = Vec::new();
        if quiet {
            self.open = None;
            self.suppressed = Some(to);
        }
        self.arrive(to, now, &mut out);
        out
    }

    /// Focus left the bar by the host's doing (a page took it, a menu row's action navigated): no menu, no dwell.
    pub fn leave(&mut self) {
        self.open = None;
        self.dwell = None;
        self.suppressed = None;
        self.focus = Some(Focus::Content);
    }

    /// The host closed the open menu itself; focus is left where it is (a row's focus goes back to its anchor).
    pub fn closed(&mut self) {
        if let Some((_, anchor, _)) = self.open.take()
            && matches!(self.focus, Some(Focus::Row { .. }))
        {
            self.focus = Some(match anchor {
                Anchor::Tab(i) => Focus::Tab(i),
                Anchor::Avatar => Focus::Avatar,
            });
        }
        self.dwell = None;
    }

    /// The bar's tabs changed (an opt-in tab shown or hidden). A focused tab past the end moves to the last.
    pub fn set_tabs(&mut self, tabs: Vec<TabKind>) {
        self.tabs = tabs;
        if let Some(Focus::Tab(i)) = self.focus
            && i >= self.tabs.len()
        {
            self.focus = Some(
                self.tabs
                    .len()
                    .checked_sub(1)
                    .map_or(Focus::Avatar, Focus::Tab),
            );
        }
    }

    /// The row focus enters the open menu on: a library menu enters on the current library (LibraryCascadeEntryTarget).
    pub fn set_entry(&mut self, row: usize) {
        self.entry = row;
        if matches!(self.open, Some((Menu::Library, _, _))) {
            self.library_row = row;
        }
    }

    fn menu_of(&self, anchor: Anchor) -> Option<Menu> {
        match anchor {
            Anchor::Avatar => Some(Menu::Profile),
            Anchor::Tab(i) => match self.tabs.get(i)? {
                TabKind::Plain => None,
                TabKind::Library => Some(Menu::Library),
                TabKind::ForYou => Some(Menu::ForYou),
            },
        }
    }

    /// Focus lands on a tab or the avatar: OnTabFocus / OnAvatarFocus.
    fn arrive(&mut self, to: Anchor, now: u64, out: &mut Vec<Action>) {
        let focus = match to {
            Anchor::Tab(i) => Focus::Tab(i),
            Anchor::Avatar => Focus::Avatar,
        };
        if self.focus != Some(focus) && self.suppressed != Some(to) {
            self.suppressed = None;
        }
        self.focus = Some(focus);
        out.push(Action::Focused(focus));
        self.dwell = None;
        if self.suppressed == Some(to) {
            return;
        }
        match self.menu_of(to) {
            None => {
                // A plain tab: whatever showed closes.
                if self.open.is_some() {
                    self.open = None;
                    out.push(Action::Close);
                }
            }
            Some(menu) => {
                let showing = matches!(self.open, Some((m, _, _)) if m != Menu::Profile);
                if menu != Menu::Profile && showing {
                    self.show(menu, to, false, out);
                } else if self.open.map(|(_, a, _)| a) != Some(to) {
                    // The old menu stays until the dwell ends (TvTopMenuBar.kt).
                    self.dwell = Some((to, now + DWELL_MS));
                }
            }
        }
    }

    fn show(&mut self, menu: Menu, anchor: Anchor, entered: bool, out: &mut Vec<Action>) {
        self.rows = [0, 0];
        self.open = Some((menu, anchor, entered));
        self.dwell = None;
        self.entry = 0;
        self.library_row = 0;
        out.push(Action::Open {
            menu,
            anchor,
            entered,
        });
        if entered {
            self.focus = Some(Focus::Row { column: 0, row: 0 });
            out.push(Action::Focused(Focus::Row { column: 0, row: 0 }));
        }
    }

    /// The dwell's end.
    pub fn tick(&mut self, now: u64) -> Vec<Action> {
        let mut out = Vec::new();
        if let Some((anchor, at)) = self.dwell
            && now >= at
        {
            self.dwell = None;
            let here = match anchor {
                Anchor::Tab(i) => Focus::Tab(i),
                Anchor::Avatar => Focus::Avatar,
            };
            if self.focus == Some(here)
                && let Some(menu) = self.menu_of(anchor)
            {
                self.show(menu, anchor, false, &mut out);
            }
        }
        out
    }

    /// Focus goes back to the menu's anchor and the menu closes; the anchor won't dwell it open again.
    fn dismiss(&mut self, out: &mut Vec<Action>) {
        let Some((_, anchor, _)) = self.open.take() else {
            return;
        };
        self.dwell = None;
        self.suppressed = Some(anchor);
        out.push(Action::Close);
        let focus = match anchor {
            Anchor::Tab(i) => Focus::Tab(i),
            Anchor::Avatar => Focus::Avatar,
        };
        self.focus = Some(focus);
        out.push(Action::Focused(focus));
    }

    /// TB-5 (owner 12-14, decisions #29): Up past a library or For You menu's first row goes back to its tab and
    /// leaves the menu open as a preview at once (no dwell), the flyout as it was.
    fn back_to_preview(&mut self) {
        let Some((menu, anchor, _)) = self.open else {
            return;
        };
        self.open = Some((menu, anchor, false));
        self.dwell = None;
        let focus = match anchor {
            Anchor::Tab(i) => Focus::Tab(i),
            Anchor::Avatar => Focus::Avatar,
        };
        self.focus = Some(focus);
    }

    fn leave_to_page(&mut self, out: &mut Vec<Action>) {
        if self.open.take().is_some() {
            out.push(Action::Close);
        }
        self.dwell = None;
        self.suppressed = None;
        self.focus = Some(Focus::Content);
        out.push(Action::Focused(Focus::Content));
    }

    pub fn key(&mut self, key: Key, now: u64) -> Vec<Action> {
        let mut out = Vec::new();
        match self.focus {
            None | Some(Focus::Content) => {}
            Some(Focus::Tab(i)) => self.bar_key(Anchor::Tab(i), key, now, &mut out),
            Some(Focus::Avatar) => self.bar_key(Anchor::Avatar, key, now, &mut out),
            Some(Focus::Row { column, row }) => self.row_key(column, row, key, &mut out),
        }
        out
    }

    fn bar_key(&mut self, at: Anchor, key: Key, now: u64, out: &mut Vec<Action>) {
        let last = self.tabs.len().checked_sub(1);
        match (key, at) {
            (Key::Left, Anchor::Tab(i)) if i > 0 => self.arrive(Anchor::Tab(i - 1), now, out),
            (Key::Left, Anchor::Avatar) => {
                if let Some(last) = last {
                    self.arrive(Anchor::Tab(last), now, out);
                }
            }
            (Key::Right, Anchor::Tab(i)) if Some(i) == last => {
                self.arrive(Anchor::Avatar, now, out)
            }
            (Key::Right, Anchor::Tab(i)) => self.arrive(Anchor::Tab(i + 1), now, out),
            (Key::Down, _) => match self.open {
                // Into the menu hanging here (XYFocusDown is its first row while it shows).
                Some((menu, anchor, _)) if anchor == at && self.rows[0] > 0 => {
                    let row = self.entry.min(self.rows[0] - 1);
                    self.open = Some((menu, anchor, true));
                    self.library_row = row;
                    self.focus = Some(Focus::Row { column: 0, row });
                    out.push(Action::Focused(Focus::Row { column: 0, row }));
                }
                _ => self.leave_to_page(out),
            },
            (Key::Back, _) if self.open.is_some() => self.dismiss(out),
            (Key::Select, Anchor::Tab(i)) => out.push(Action::Navigate(i)),
            (Key::Select, Anchor::Avatar) => self.show(Menu::Profile, Anchor::Avatar, true, out),
            _ => {}
        }
    }

    fn row_key(&mut self, column: usize, row: usize, key: Key, out: &mut Vec<Action>) {
        let Some((menu, _, _)) = self.open else {
            return;
        };
        let count = self.rows[column];
        let mut go = |model: &mut Self, column: usize, row: usize| {
            if row >= model.rows[column] {
                return;
            }
            model.focus = Some(Focus::Row { column, row });
            out.push(Action::Focused(Focus::Row { column, row }));
        };
        match (menu, key) {
            (_, Key::Select) => {
                if row < count {
                    out.push(Action::Activate { menu, column, row });
                }
            }
            (Menu::Profile, Key::Up) => go(self, 0, row.saturating_sub(1)),
            (Menu::Profile, Key::Down) => go(self, 0, (row + 1).min(count.saturating_sub(1))),
            // The profile menu holds every sideways key.
            (Menu::Profile, Key::Left | Key::Right | Key::Menu) => {}
            (Menu::Profile, Key::Back) => self.dismiss(out),
            (_, Key::Menu | Key::Back) => self.dismiss(out),
            (_, Key::Up) if row == 0 => {
                self.back_to_preview();
                if let Some(focus) = self.focus {
                    out.push(Action::Focused(focus));
                }
            }
            (_, Key::Up) => {
                if column == 0 {
                    self.library_row = row - 1;
                }
                go(self, column, row - 1);
            }
            (_, Key::Down) if row + 1 >= count => self.leave_to_page(out),
            (_, Key::Down) => {
                if column == 0 {
                    self.library_row = row + 1;
                }
                go(self, column, row + 1);
            }
            (Menu::Library, Key::Right) if column == 0 && self.rows[1] > 0 => {
                self.library_row = row;
                go(self, 1, 0);
            }
            (Menu::Library, Key::Left) if column == 1 && self.rows[0] > 0 => {
                let back = self.library_row.min(self.rows[0] - 1);
                go(self, 0, back);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Home, Movies (libraries), Series (libraries), For You, Calendar.
    fn shell() -> ShellModel {
        ShellModel::new(vec![
            TabKind::Plain,
            TabKind::Library,
            TabKind::Library,
            TabKind::ForYou,
            TabKind::Plain,
        ])
    }

    impl ShellModel {
        fn enter_at(&mut self, to: Anchor, now: u64) -> Vec<Action> {
            self.enter(to, now, false)
        }
    }

    #[test]
    fn a_library_menu_enters_on_the_current_library_and_quiet_entry_doesnt_dwell() {
        let mut m = shell();
        m.enter_at(Anchor::Tab(1), 0);
        m.tick(DWELL_MS);
        m.set_rows([4, 2]);
        m.set_entry(2);
        assert_eq!(
            m.key(Key::Down, 200),
            vec![Action::Focused(Focus::Row { column: 0, row: 2 })]
        );
        m.key(Key::Right, 210);
        m.key(Key::Left, 220);
        assert_eq!(m.focus(), Some(Focus::Row { column: 0, row: 2 }));
        m.leave();
        assert_eq!(m.open(), None);
        assert_eq!(
            m.enter(Anchor::Avatar, 300, true),
            vec![Action::Focused(Focus::Avatar)]
        );
        assert_eq!(m.deadline(), None);
        m.set_tabs(vec![TabKind::Plain]);
        m.enter_at(Anchor::Tab(0), 400);
        m.key(Key::Right, 410);
        assert_eq!(m.focus(), Some(Focus::Avatar));
    }

    #[test]
    fn a_menu_the_host_closes_puts_row_focus_back_on_its_anchor() {
        let mut m = shell();
        m.enter_at(Anchor::Tab(3), 0);
        m.tick(DWELL_MS);
        m.set_rows([3, 0]);
        m.key(Key::Down, 200);
        m.closed();
        assert_eq!(m.focus(), Some(Focus::Tab(3)));
        assert_eq!(m.open(), None);
    }

    fn opened(actions: &[Action]) -> Option<(Menu, Anchor, bool)> {
        actions.iter().find_map(|a| match *a {
            Action::Open {
                menu,
                anchor,
                entered,
            } => Some((menu, anchor, entered)),
            _ => None,
        })
    }

    #[test]
    fn a_library_tab_previews_after_the_dwell() {
        let mut m = shell();
        m.enter_at(Anchor::Tab(0), 0);
        let moved = m.key(Key::Right, 1000);
        assert_eq!(moved, vec![Action::Focused(Focus::Tab(1))]);
        assert_eq!(m.deadline(), Some(1000 + DWELL_MS));
        assert!(m.tick(1100).is_empty());
        assert_eq!(
            opened(&m.tick(1120)),
            Some((Menu::Library, Anchor::Tab(1), false))
        );
    }

    #[test]
    fn a_showing_menu_swaps_at_once_and_a_plain_tab_closes_it() {
        let mut m = shell();
        m.enter_at(Anchor::Tab(1), 0);
        m.tick(DWELL_MS);
        let swap = m.key(Key::Right, 200);
        assert_eq!(opened(&swap), Some((Menu::Library, Anchor::Tab(2), false)));
        let swap = m.key(Key::Right, 210);
        assert_eq!(opened(&swap), Some((Menu::ForYou, Anchor::Tab(3), false)));
        let plain = m.key(Key::Right, 220);
        assert!(plain.contains(&Action::Close));
        assert_eq!(m.open(), None);
    }

    #[test]
    fn the_avatar_waits_even_with_a_menu_showing_and_the_old_menu_stays_meanwhile() {
        let mut m = shell();
        m.enter_at(Anchor::Tab(3), 0);
        m.tick(DWELL_MS);
        m.key(Key::Right, 200);
        assert_eq!(m.open(), None, "Calendar is plain");
        m.enter_at(Anchor::Tab(3), 300);
        m.tick(300 + DWELL_MS);
        m.key(Key::Right, 500);
        let at_avatar = m.key(Key::Right, 510);
        assert_eq!(at_avatar, vec![Action::Focused(Focus::Avatar)]);
        assert_eq!(m.deadline(), Some(510 + DWELL_MS));
        assert_eq!(
            opened(&m.tick(630)),
            Some((Menu::Profile, Anchor::Avatar, false))
        );
    }

    #[test]
    fn down_enters_the_menu_hanging_here_or_goes_to_the_page() {
        let mut m = shell();
        m.enter_at(Anchor::Tab(0), 0);
        let down = m.key(Key::Down, 10);
        assert_eq!(down, vec![Action::Focused(Focus::Content)]);
        m.enter_at(Anchor::Tab(1), 100);
        m.tick(100 + DWELL_MS);
        m.set_rows([3, 3]);
        assert_eq!(
            m.key(Key::Down, 300),
            vec![Action::Focused(Focus::Row { column: 0, row: 0 })]
        );
    }

    #[test]
    fn immediate_right_uses_the_new_library_sections() {
        let mut m = shell();
        m.enter_at(Anchor::Tab(1), 0);
        m.tick(DWELL_MS);
        m.set_rows([2, 1]);
        m.key(Key::Down, 200);
        m.key(Key::Down, 210);
        // The host synchronizes the new library before Right, ahead of the follow timer.
        m.set_rows([2, 3]);
        assert_eq!(
            m.key(Key::Right, 220),
            vec![Action::Focused(Focus::Row { column: 1, row: 0 })]
        );
        m.key(Key::Down, 230);
        assert_eq!(m.focus(), Some(Focus::Row { column: 1, row: 1 }));
        m.key(Key::Left, 240);
        assert_eq!(m.focus(), Some(Focus::Row { column: 0, row: 1 }));
    }

    #[test]
    fn library_rows_move_cross_columns_and_leave_at_the_ends() {
        let mut m = shell();
        m.enter_at(Anchor::Tab(1), 0);
        m.tick(DWELL_MS);
        m.set_rows([3, 2]);
        m.key(Key::Down, 200);
        m.key(Key::Down, 210);
        assert_eq!(m.focus(), Some(Focus::Row { column: 0, row: 1 }));
        m.key(Key::Right, 220);
        assert_eq!(m.focus(), Some(Focus::Row { column: 1, row: 0 }));
        m.key(Key::Down, 230);
        m.key(Key::Left, 240);
        assert_eq!(
            m.focus(),
            Some(Focus::Row { column: 0, row: 1 }),
            "Left returns to the library it came from"
        );
        m.key(Key::Up, 250);
        let up = m.key(Key::Up, 260);
        assert_eq!(
            up,
            vec![Action::Focused(Focus::Tab(1))],
            "Up past the first row: back to the tab, the menu stays as a preview"
        );
        assert_eq!(m.open(), Some((Menu::Library, Anchor::Tab(1))));
        assert!(m.tick(1000).is_empty(), "nothing waits to open it again");
        assert_eq!(
            m.key(Key::Down, 1050),
            vec![Action::Focused(Focus::Row { column: 0, row: 0 })],
            "Down enters the preview again"
        );
        let back = m.key(Key::Back, 1060);
        assert_eq!(back, vec![Action::Close, Action::Focused(Focus::Tab(1))]);
        assert!(
            m.tick(2000).is_empty(),
            "the tab focus Back closed it to doesn't reopen it"
        );
        m.key(Key::Right, 1100);
        m.key(Key::Left, 1110);
        assert_eq!(
            m.deadline(),
            Some(1110 + DWELL_MS),
            "leaving and coming back dwells again"
        );
    }

    #[test]
    fn up_from_the_flyouts_first_row_also_leaves_a_preview() {
        let mut m = shell();
        m.enter_at(Anchor::Tab(1), 0);
        m.tick(DWELL_MS);
        m.set_rows([3, 2]);
        m.key(Key::Down, 200);
        m.key(Key::Right, 210);
        assert_eq!(m.key(Key::Up, 220), vec![Action::Focused(Focus::Tab(1))]);
        assert_eq!(m.open(), Some((Menu::Library, Anchor::Tab(1))));
        let moved = m.key(Key::Left, 230);
        assert!(
            moved.contains(&Action::Close),
            "a tab without a menu closes the preview"
        );
    }

    #[test]
    fn down_past_the_last_row_goes_to_the_page_and_select_activates() {
        let mut m = shell();
        m.enter_at(Anchor::Tab(3), 0);
        m.tick(DWELL_MS);
        m.set_rows([3, 0]);
        m.key(Key::Down, 200);
        m.key(Key::Right, 205);
        assert_eq!(
            m.focus(),
            Some(Focus::Row { column: 0, row: 0 }),
            "For You holds sideways keys"
        );
        assert_eq!(
            m.key(Key::Select, 210),
            vec![Action::Activate {
                menu: Menu::ForYou,
                column: 0,
                row: 0
            }]
        );
        m.key(Key::Down, 220);
        m.key(Key::Down, 230);
        assert_eq!(
            m.key(Key::Down, 240),
            vec![Action::Close, Action::Focused(Focus::Content)]
        );
    }

    #[test]
    fn the_profile_menu_clamps_holds_sideways_keys_and_backs_out_to_the_avatar() {
        let mut m = shell();
        m.enter_at(Anchor::Avatar, 0);
        let select = m.key(Key::Select, 10);
        assert_eq!(opened(&select), Some((Menu::Profile, Anchor::Avatar, true)));
        m.set_rows([5, 0]);
        m.key(Key::Up, 20);
        assert_eq!(
            m.focus(),
            Some(Focus::Row { column: 0, row: 0 }),
            "Up at the top stays"
        );
        for t in 0..9 {
            m.key(Key::Down, 30 + t);
        }
        assert_eq!(
            m.focus(),
            Some(Focus::Row { column: 0, row: 4 }),
            "Down at the bottom stays"
        );
        assert!(m.key(Key::Left, 50).is_empty());
        assert!(m.key(Key::Menu, 55).is_empty());
        assert_eq!(
            m.key(Key::Back, 60),
            vec![Action::Close, Action::Focused(Focus::Avatar)]
        );
        assert_eq!(m.deadline(), None, "no dwell on the avatar it went back to");
    }

    #[test]
    fn empty_menu_returns_to_the_anchor_and_never_activates_a_missing_row() {
        let mut m = shell();
        m.enter_at(Anchor::Tab(1), 0);
        m.tick(DWELL_MS);
        m.set_rows([2, 1]);
        m.key(Key::Down, 200);
        m.set_rows([0, 1]);
        assert_eq!(m.focus(), Some(Focus::Row { column: 1, row: 0 }));
        assert!(m.key(Key::Left, 210).is_empty());
        m.set_rows([0, 0]);
        assert_eq!(m.focus(), Some(Focus::Tab(1)));
        assert_eq!(
            m.key(Key::Down, 220),
            vec![Action::Close, Action::Focused(Focus::Content)]
        );
        m.enter_at(Anchor::Avatar, 230);
        m.key(Key::Select, 240);
        assert!(m.key(Key::Select, 250).is_empty());
        m.set_rows([0, 0]);
        assert_eq!(m.focus(), Some(Focus::Avatar));
        assert!(m.key(Key::Back, 260).contains(&Action::Close));
    }

    #[test]
    fn rows_shrinking_keep_focus_in_range() {
        let mut m = shell();
        m.enter_at(Anchor::Tab(1), 0);
        m.tick(DWELL_MS);
        m.set_rows([2, 4]);
        m.key(Key::Down, 200);
        m.key(Key::Right, 210);
        m.key(Key::Down, 220);
        m.key(Key::Down, 230);
        m.set_rows([2, 1]);
        assert_eq!(m.focus(), Some(Focus::Row { column: 1, row: 0 }));
        m.set_rows([2, 0]);
        assert_eq!(m.focus(), Some(Focus::Row { column: 0, row: 0 }));
    }
}
